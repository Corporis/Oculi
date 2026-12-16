//! Arithmetic typed into the size bar: `800/2`, `(1920 - 40) * 0.5`.
//!
//! eSearch accepts digits, `+ - * / .`, spaces and parentheses, and
//! evaluates the rest with `eval`. This is the same language, parsed: no
//! code runs, and anything else is refused.

/// Why a size-bar entry was refused. The bar then shows its old value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprError {
    Empty,
    Unexpected(char),
    UnexpectedEnd,
    DivisionByZero,
    NotFinite,
}

/// Evaluate `input` and round to the nearest whole pixel.
pub fn eval_pixels(input: &str) -> Result<i32, ExprError> {
    let v = eval(input)?;
    if !v.is_finite() || v.abs() > i32::MAX as f64 {
        return Err(ExprError::NotFinite);
    }
    Ok(v.round() as i32)
}

/// Evaluate `input` as a number.
pub fn eval(input: &str) -> Result<f64, ExprError> {
    let chars: Vec<char> = input.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() {
        return Err(ExprError::Empty);
    }
    let mut p = Parser { chars, pos: 0 };
    let v = p.sum()?;
    match p.peek() {
        None => Ok(v),
        Some(c) => Err(ExprError::Unexpected(c)),
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        self.pos += 1;
        c
    }

    fn sum(&mut self) -> Result<f64, ExprError> {
        let mut v = self.product()?;
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.pos += 1;
            let rhs = self.product()?;
            v = if op == '+' { v + rhs } else { v - rhs };
        }
        Ok(v)
    }

    fn product(&mut self) -> Result<f64, ExprError> {
        let mut v = self.unary()?;
        while let Some(op @ ('*' | '/')) = self.peek() {
            self.pos += 1;
            let rhs = self.unary()?;
            v = if op == '*' {
                v * rhs
            } else if rhs == 0.0 {
                return Err(ExprError::DivisionByZero);
            } else {
                v / rhs
            };
        }
        Ok(v)
    }

    fn unary(&mut self) -> Result<f64, ExprError> {
        match self.peek() {
            Some('-') => {
                self.pos += 1;
                Ok(-self.unary()?)
            }
            Some('+') => {
                self.pos += 1;
                self.unary()
            }
            _ => self.atom(),
        }
    }

    fn atom(&mut self) -> Result<f64, ExprError> {
        match self.peek() {
            Some('(') => {
                self.pos += 1;
                let v = self.sum()?;
                match self.bump() {
                    Some(')') => Ok(v),
                    Some(c) => Err(ExprError::Unexpected(c)),
                    None => Err(ExprError::UnexpectedEnd),
                }
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.pos;
                while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '.') {
                    self.pos += 1;
                }
                let text: String = self.chars[start..self.pos].iter().collect();
                text.parse::<f64>().map_err(|_| ExprError::Unexpected('.'))
            }
            Some(c) => Err(ExprError::Unexpected(c)),
            None => Err(ExprError::UnexpectedEnd),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_numbers_and_arithmetic() {
        assert_eq!(eval_pixels("760"), Ok(760));
        assert_eq!(eval_pixels("800/2"), Ok(400));
        assert_eq!(eval_pixels(" (1920 - 40) * 0.5 "), Ok(940));
        assert_eq!(eval_pixels("2+3*4"), Ok(14), "precedence");
        assert_eq!(eval_pixels("-10 + 4"), Ok(-6));
        assert_eq!(eval_pixels("10/3"), Ok(3), "rounded");
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(eval_pixels(""), Err(ExprError::Empty));
        assert_eq!(eval_pixels("alert(1)"), Err(ExprError::Unexpected('a')));
        assert_eq!(eval_pixels("1/0"), Err(ExprError::DivisionByZero));
        assert_eq!(eval_pixels("(1+2"), Err(ExprError::UnexpectedEnd));
        assert!(eval_pixels("1..2").is_err());
        assert!(eval_pixels("1e9999").is_err());
    }
}
