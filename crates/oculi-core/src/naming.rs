//! Saved file names.
//!
//! eSearch names a capture `eSearch-YYYY-MM-DD-HH-mm-ss-S` (prefix, time,
//! suffix; `保存名称` in its settings). Oculi keeps the shape with its own
//! prefix.

/// A local time, broken down. The caller reads the clock; this stays pure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub millis: u32,
}

pub const PREFIX: &str = "Oculi-";

/// `Oculi-2026-12-16-16-58-03-4.png`. The last field is tenths of a second,
/// as eSearch's `S` token is.
pub fn capture_file_name(t: Stamp, extension: &str) -> String {
    format!(
        "{PREFIX}{:04}-{:02}-{:02}-{:02}-{:02}-{:02}-{}.{extension}",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        t.millis / 100
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_has_the_esearch_shape() {
        let t = Stamp { year: 2026, month: 12, day: 6, hour: 9, minute: 5, second: 3, millis: 487 };
        assert_eq!(capture_file_name(t, "png"), "Oculi-2026-12-06-09-05-03-4.png");
    }
}
