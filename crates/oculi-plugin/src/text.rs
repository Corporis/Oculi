//! Recognised text: lines with the place of every character, put back into
//! reading order.

use serde::{Deserialize, Serialize};

/// A run of text as an engine found it, in image pixels from the top left.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// The left edge of each `char` of `text`.
    starts: Vec<f32>,
}

impl Line {
    /// `[x, y, width, height]`, and where each `char` starts. An engine that
    /// cannot say for every one passes fewer, and they are spaced evenly.
    pub fn new(text: impl Into<String>, [x, y, width, height]: [f32; 4], starts: Vec<f32>) -> Self {
        let text = text.into();
        let count = text.chars().count();
        let starts = if starts.len() == count {
            // Never backwards, never outside the line.
            starts
                .into_iter()
                .scan(x, |last, s| {
                    *last = s.clamp(*last, (x + width).max(*last));
                    Some(*last)
                })
                .collect()
        } else {
            (0..count).map(|i| x + width * i as f32 / count as f32).collect()
        };
        Self { text, x, y, width, height, starts }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    /// How many characters, so the last place a caret can be.
    pub fn len(&self) -> usize {
        self.starts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// Where the caret before character `i` stands.
    pub fn edge(&self, i: usize) -> f32 {
        self.starts.get(i).copied().unwrap_or(self.right())
    }

    fn middle(&self) -> f32 {
        self.y + self.height / 2.0
    }

    /// On the row `other` starts: its middle is within `other`'s height.
    fn beside(&self, other: &Line) -> bool {
        self.middle() > other.y && self.middle() < other.y + other.height
    }

    /// This and, to its right, `next`, as one line. Latin words get back the
    /// space the engine dropped; Chinese and Japanese have none.
    fn joined(self, next: Line) -> Line {
        let ascii = |c: Option<char>| c.is_some_and(|c| c.is_ascii() && c != ' ');
        let space = ascii(self.text.chars().last()) && ascii(next.text.chars().next());
        let (y, bottom) = (self.y.min(next.y), (self.y + self.height).max(next.y + next.height));
        let right = self.right();
        Line {
            text: [self.text.as_str(), if space { " " } else { "" }, &next.text].concat(),
            x: self.x,
            y,
            width: right.max(next.right()) - self.x,
            height: bottom - y,
            starts: [self.starts, if space { vec![right] } else { vec![] }, next.starts].concat(),
        }
    }
}

/// What an engine read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Text {
    /// The engine, as the person knows it.
    pub engine: String,
    /// In reading order.
    pub rows: Vec<Line>,
}

impl Text {
    /// Put `lines` in reading order. Runs on one row that nearly touch are
    /// one sentence an engine split (at a link, at a change of font) and are
    /// joined; a wider gap is another column, which stays its own row.
    pub fn new(engine: impl Into<String>, lines: Vec<Line>) -> Self {
        let mut lines: Vec<Line> =
            lines.into_iter().filter(|l| !l.text.trim().is_empty()).collect();
        lines.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut rows: Vec<Line> = Vec::new();
        while !lines.is_empty() {
            let first = lines[0].clone();
            let (mut row, rest): (Vec<Line>, Vec<Line>) =
                lines.into_iter().partition(|l| l.beside(&first) || *l == first);
            lines = rest;
            row.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut runs = row.into_iter();
            let mut current = runs.next();
            for next in runs {
                current = match current {
                    Some(line) if next.x - line.right() < next.height => Some(line.joined(next)),
                    other => {
                        rows.extend(other);
                        Some(next)
                    }
                };
            }
            rows.extend(current);
        }
        Self { engine: engine.into(), rows }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn joined(&self) -> String {
        self.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, x: f32, y: f32, width: f32) -> Line {
        Line::new(text, [x, y, width, 20.0], vec![])
    }

    fn rows(lines: Vec<Line>) -> Vec<String> {
        Text::new("test", lines).rows.into_iter().map(|r| r.text).collect()
    }

    #[test]
    fn rows_read_from_the_top() {
        assert_eq!(
            rows(vec![line("two", 0.0, 40.0, 50.0), line("one", 0.0, 0.0, 50.0)]),
            ["one", "two"]
        );
    }

    #[test]
    fn a_split_sentence_is_one_row() {
        assert_eq!(
            rows(vec![line("world", 55.0, 2.0, 50.0), line("hello", 0.0, 0.0, 50.0)]),
            ["hello world"]
        );
        assert_eq!(
            rows(vec![line("目前有", 0.0, 0.0, 60.0), line("两种", 62.0, 1.0, 40.0)]),
            ["目前有两种"]
        );
    }

    #[test]
    fn a_joined_row_keeps_every_character_in_place() {
        let text = Text::new("t", vec![line("ab", 0.0, 0.0, 20.0), line("cd", 30.0, 2.0, 20.0)]);
        let row = &text.rows[0];
        assert_eq!((row.text.as_str(), row.len()), ("ab cd", 5));
        let edges: Vec<_> = (0..=5).map(|i| row.edge(i)).collect();
        assert_eq!(edges, [0.0, 10.0, 20.0, 30.0, 40.0, 50.0]);
        assert_eq!((row.y, row.height), (0.0, 22.0));
    }

    #[test]
    fn columns_stay_apart() {
        assert_eq!(
            rows(vec![line("name", 0.0, 0.0, 50.0), line("size", 300.0, 0.0, 50.0)]),
            ["name", "size"]
        );
    }

    #[test]
    fn blank_runs_are_dropped() {
        assert!(Text::new("test", vec![line("  ", 0.0, 0.0, 50.0)]).is_empty());
    }

    #[test]
    fn places_an_engine_gets_wrong_are_put_right() {
        let l = Line::new("abc", [10.0, 0.0, 30.0, 20.0], vec![5.0, 30.0, 25.0]);
        assert_eq!([l.edge(0), l.edge(1), l.edge(2), l.edge(3)], [10.0, 30.0, 30.0, 40.0]);
    }
}
