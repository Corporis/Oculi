//! Picking recognised text with the pointer, as in a document. No drawing;
//! places are pixels of the image that was read.

use oculi_plugin::{Line, Text};

/// Around a row, still on it.
const REACH: f32 = 4.0;
/// How much further another row counts than another place on the same one.
const ACROSS_ROWS: f32 = 3.0;

/// Before character `at` of row `row`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Caret {
    row: usize,
    at: usize,
}

type Span = (Caret, Caret);

/// What a press picks, and a drag extends by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Character,
    Word,
    Row,
}

pub struct Reading {
    text: Text,
    /// What the press picked; a drag keeps it whole.
    pressed: Span,
    /// Where the pointer is now.
    reached: Span,
    /// While the button is down.
    unit: Option<Unit>,
    /// Every row, whatever column it is in.
    all: bool,
}

impl Reading {
    pub fn new(text: Text) -> Self {
        Self { text, pressed: Span::default(), reached: Span::default(), unit: None, all: false }
    }

    pub fn text(&self) -> &Text {
        &self.text
    }

    pub fn is_dragging(&self) -> bool {
        self.unit.is_some()
    }

    /// Whether a press at `p` would pick text.
    pub fn over(&self, (x, y): (f32, f32)) -> bool {
        self.text.rows.iter().any(|r| {
            x >= r.x - REACH
                && x <= r.right() + REACH
                && y >= r.y - REACH
                && y <= r.y + r.height + REACH
        })
    }

    /// One click places the caret, two pick a word, three the row.
    pub fn down(&mut self, p: (f32, f32), clicks: usize) {
        let unit = match clicks {
            0 | 1 => Unit::Character,
            2 => Unit::Word,
            _ => Unit::Row,
        };
        self.clear();
        self.unit = Some(unit);
        self.pressed = self.at(p, unit);
        self.reached = self.pressed;
    }

    pub fn moved(&mut self, p: (f32, f32)) {
        if let Some(unit) = self.unit {
            self.reached = self.at(p, unit);
        }
    }

    pub fn up(&mut self) {
        self.unit = None;
    }

    pub fn pick_all(&mut self) {
        let last = self.text.rows.len().saturating_sub(1);
        self.pressed = Span::default();
        self.reached = self.row_span(last);
        self.all = true;
    }

    pub fn clear(&mut self) {
        self.pressed = Span::default();
        self.reached = Span::default();
        self.unit = None;
        self.all = false;
    }

    /// The text picked, if any.
    pub fn picked(&self) -> Option<String> {
        let pieces: Vec<String> = self
            .pieces()
            .map(|(row, from, to)| row.text.chars().skip(from).take(to - from).collect())
            .collect();
        (!pieces.is_empty()).then(|| pieces.join("\n"))
    }

    /// The rectangles to light up: `[x, y, width, height]`.
    pub fn lit(&self) -> Vec<[f32; 4]> {
        self.pieces()
            .map(|(row, from, to)| {
                let (x, right) = (row.edge(from), row.edge(to));
                [x, row.y, right - x, row.height]
            })
            .collect()
    }

    /// Each row's picked characters. Between the first row and the last,
    /// rows out of their columns are passed over: dragging down one column
    /// of a page does not pick the next one.
    fn pieces(&self) -> impl Iterator<Item = (&Line, usize, usize)> {
        let from = self.pressed.0.min(self.reached.0);
        let to = self.pressed.1.max(self.reached.1);
        let ends = [from.row, to.row].map(|r| self.text.rows.get(r));
        let left = ends.iter().flatten().map(|r| r.x).fold(f32::MAX, f32::min);
        let right = ends.iter().flatten().map(|r| r.right()).fold(f32::MIN, f32::max);
        self.text
            .rows
            .iter()
            .enumerate()
            .filter(move |(i, row)| {
                self.all
                    || *i == from.row
                    || *i == to.row
                    || (*i > from.row && *i < to.row && row.x < right && row.right() > left)
            })
            .map(move |(i, row)| {
                let start = if i == from.row { from.at } else { 0 };
                let end = if i == to.row { to.at } else { row.len() };
                (row, start, end)
            })
            .filter(|(_, start, end)| start < end)
    }

    /// The `unit` at `p`, on the nearest row.
    fn at(&self, (x, y): (f32, f32), unit: Unit) -> Span {
        let away = |r: &Line| {
            let dx = (r.x - x).max(x - r.right()).max(0.0);
            let dy = (r.y - y).max(y - r.y - r.height).max(0.0) * ACROSS_ROWS;
            dx * dx + dy * dy
        };
        let nearest =
            self.text.rows.iter().enumerate().min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        let Some((row, line)) = nearest else { return Span::default() };
        match unit {
            Unit::Character => {
                let near = |i: &usize| (line.edge(*i) - x).abs();
                let at = (0..=line.len()).min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(0);
                (Caret { row, at }, Caret { row, at })
            }
            Unit::Word => {
                let on = (0..line.len()).rev().find(|i| line.edge(*i) <= x).unwrap_or(0);
                let (from, to) = word(&line.text, on);
                (Caret { row, at: from }, Caret { row, at: to })
            }
            Unit::Row => self.row_span(row),
        }
    }

    fn row_span(&self, row: usize) -> Span {
        let end = self.text.rows.get(row).map_or(0, Line::len);
        (Caret { row, at: 0 }, Caret { row, at: end })
    }
}

#[derive(PartialEq, Eq)]
enum Script {
    /// No spaces between words: the run up to the next mark is the word.
    Cjk,
    Word,
    Space,
    Mark,
}

fn script(c: char) -> Script {
    match c {
        '\u{3005}'..='\u{3007}'
        | '\u{3040}'..='\u{30FF}'
        | '\u{3400}'..='\u{9FFF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}' => Script::Cjk,
        c if c.is_alphanumeric() || c == '_' => Script::Word,
        c if c.is_whitespace() => Script::Space,
        _ => Script::Mark,
    }
}

/// The word around character `on`, as `from..to`. A mark is its own.
fn word(text: &str, on: usize) -> (usize, usize) {
    let scripts: Vec<Script> = text.chars().map(script).collect();
    let Some(here) = scripts.get(on) else { return (on, on) };
    if *here == Script::Mark {
        return (on, on + 1);
    }
    let from = scripts[..on].iter().rposition(|s| s != here).map_or(0, |i| i + 1);
    let to = scripts[on..].iter().position(|s| s != here).map_or(scripts.len(), |i| on + i);
    (from, to)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten pixels a character, twenty a row.
    fn line(text: &str, x: f32, y: f32) -> Line {
        Line::new(text, [x, y, text.chars().count() as f32 * 10.0, 20.0], vec![])
    }

    fn reading(lines: Vec<Line>) -> Reading {
        Reading::new(Text::new("test", lines))
    }

    fn drag(r: &mut Reading, from: (f32, f32), to: (f32, f32), clicks: usize) -> Option<String> {
        r.down(from, clicks);
        r.moved(to);
        r.up();
        r.picked()
    }

    #[test]
    fn a_drag_picks_characters_either_way() {
        let mut r = reading(vec![line("hello world", 0.0, 0.0)]);
        assert_eq!(drag(&mut r, (11.0, 10.0), (49.0, 10.0), 1).as_deref(), Some("ello"));
        assert_eq!(r.lit(), [[10.0, 0.0, 40.0, 20.0]]);
        assert_eq!(drag(&mut r, (49.0, 10.0), (11.0, 10.0), 1).as_deref(), Some("ello"));
    }

    #[test]
    fn a_click_alone_picks_nothing() {
        let mut r = reading(vec![line("hello", 0.0, 0.0)]);
        assert_eq!(drag(&mut r, (20.0, 10.0), (20.0, 10.0), 1), None);
        assert!(r.lit().is_empty());
    }

    #[test]
    fn a_drag_runs_on_over_rows() {
        let rows =
            vec![line("first", 0.0, 0.0), line("second", 0.0, 30.0), line("third", 0.0, 60.0)];
        let mut r = reading(rows);
        let picked = drag(&mut r, (20.0, 10.0), (30.0, 70.0), 1);
        assert_eq!(picked.as_deref(), Some("rst\nsecond\nthi"));
        assert_eq!(
            drag(&mut r, (20.0, 10.0), (900.0, 900.0), 1).as_deref(),
            Some("rst\nsecond\nthird")
        );
    }

    #[test]
    fn a_drag_down_one_column_leaves_the_next_alone() {
        let mut r = reading(vec![
            line("left1", 0.0, 0.0),
            line("right1", 300.0, 0.0),
            line("left2", 0.0, 30.0),
            line("right2", 300.0, 30.0),
        ]);
        assert_eq!(drag(&mut r, (0.0, 10.0), (50.0, 40.0), 1).as_deref(), Some("left1\nleft2"));
        assert_eq!(
            drag(&mut r, (300.0, 10.0), (360.0, 40.0), 1).as_deref(),
            Some("right1\nright2")
        );
    }

    #[test]
    fn two_clicks_pick_a_word_and_three_the_row() {
        let mut r = reading(vec![line("let x_1 = 截屏文字，识别;", 0.0, 0.0)]);
        let mut click = |x: f32, n| drag(&mut r, (x, 10.0), (x, 10.0), n);
        assert_eq!(click(55.0, 2).as_deref(), Some("x_1"));
        assert_eq!(click(115.0, 2).as_deref(), Some("截屏文字"));
        assert_eq!(click(145.0, 2).as_deref(), Some("，"));
        assert_eq!(click(55.0, 3).as_deref(), Some("let x_1 = 截屏文字，识别;"));
    }

    #[test]
    fn a_drag_after_two_clicks_goes_by_words() {
        let mut r = reading(vec![line("one two three", 0.0, 0.0)]);
        assert_eq!(drag(&mut r, (55.0, 10.0), (95.0, 10.0), 2).as_deref(), Some("two three"));
        assert_eq!(drag(&mut r, (55.0, 10.0), (5.0, 10.0), 2).as_deref(), Some("one two"));
    }

    #[test]
    fn all_then_none() {
        let mut r = reading(vec![line("a", 0.0, 0.0), line("b", 300.0, 0.0), line("c", 0.0, 30.0)]);
        r.pick_all();
        // Between `a` and `c`, `b` is in another column; all is still all.
        assert_eq!(r.picked().as_deref(), Some("a\nb\nc"));
        r.clear();
        assert_eq!(r.picked(), None);
        let mut none = reading(vec![]);
        none.pick_all();
        none.down((1.0, 1.0), 2);
        assert_eq!((none.picked(), none.over((1.0, 1.0))), (None, false));
    }
}
