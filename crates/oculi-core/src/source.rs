//! Where a capture comes from: what Oculi saw when it froze the screen, and
//! nothing it guessed. On the pasteboard it travels as [`PASTEBOARD_TYPE`].
//!
//! Browsers are asked about their windows, and readers about the front one, when
//! the screen freezes. An answer counts only if it is about the window the
//! selection is on: same app and same place, or same title. A page is kept as its
//! address, without a title (the owner, 2026-12-25); anything else as its app and
//! title.

use serde::{Deserialize, Serialize};

use crate::Rect;

/// The pasteboard type that carries a source as JSON, beside the image.
pub const PASTEBOARD_TYPE: &str = "dev.corporis.source";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// A setting sent it.
    Automatic,
    /// The user chose to send this one.
    Explicit,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub client: String,
    /// RFC 3339 with the offset of the place it was taken.
    pub captured_at: String,
    pub intent: Intent,
    /// Where it came from, only when the user turned that on.
    #[serde(flatten)]
    pub seen: Seen,
}

/// How a field was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The system's list of windows.
    WindowList,
    /// The app's own scripting.
    AppScript,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedBy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<How>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_title: Option<How>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<How>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<How>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<How>,
}

/// What Oculi saw of the window a capture shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub application: Option<String>,
    pub window_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A `file://` link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<String>,
    /// Of `document`, counted from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(default, skip_serializing_if = "is_empty")]
    pub observed_by: ObservedBy,
}

fn is_empty(observed: &ObservedBy) -> bool {
    *observed == ObservedBy::default()
}

/// What an app said about one of its windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub app: String,
    pub title: String,
    pub url: Option<String>,
    /// A path on disk.
    pub path: Option<String>,
    /// Counted from 1, as the app counts.
    pub page: Option<u32>,
    /// In points among all displays.
    pub place: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dictionary {
    /// Chrome, Edge, Brave, Arc, Vivaldi, Chromium: tabs of windows.
    Chromium,
    Safari,
    Skim,
    Preview,
}

/// Apps Oculi asks: the name the window list gives them, and the bundle.
const APPS: [(&str, &str, Dictionary); 9] = [
    ("Safari", "com.apple.Safari", Dictionary::Safari),
    ("Google Chrome", "com.google.Chrome", Dictionary::Chromium),
    ("Microsoft Edge", "com.microsoft.edgemac", Dictionary::Chromium),
    ("Brave Browser", "com.brave.Browser", Dictionary::Chromium),
    ("Arc", "company.thebrowser.Browser", Dictionary::Chromium),
    ("Vivaldi", "com.vivaldi.Vivaldi", Dictionary::Chromium),
    ("Chromium", "org.chromium.Chromium", Dictionary::Chromium),
    ("Skim", "net.sourceforge.skim-app.skim", Dictionary::Skim),
    ("Preview", "com.apple.Preview", Dictionary::Preview),
];

/// The apps Oculi knows how to ask, by name.
pub fn known_apps() -> impl Iterator<Item = &'static str> {
    APPS.iter().map(|(name, ..)| *name)
}

/// The bundle of an app Oculi knows how to ask.
pub fn bundle(app: &str) -> Option<&'static str> {
    APPS.iter().find(|(name, ..)| *name == app).map(|(_, bundle, _)| *bundle)
}

/// Whether captures of `app` show pages, which are kept by address.
fn is_browser(app: &str) -> bool {
    let found = APPS.iter().find(|(name, ..)| *name == app);
    found.is_some_and(|(.., kind)| matches!(kind, Dictionary::Chromium | Dictionary::Safari))
}

/// Between the fields and after each window in what [`script`] prints: signs
/// no title holds.
const FIELD: char = '\u{1f}';
const WINDOW: char = '\u{1e}';

/// The AppleScript that asks `app` about its windows, if Oculi knows how. For
/// each it prints title, address or path, page, and left, top, right and bottom,
/// as far as the app tells. Only ask an app that has a window on screen: telling
/// an app something starts it.
pub fn script(app: &str) -> Option<String> {
    let (name, _, dictionary) = APPS.iter().find(|(name, ..)| *name == app)?;
    let browser = |tab: &str, title: &str| {
        format!(
            "repeat with w in windows\n\
             try\n\
             set t to {title} of {tab} of w\n\
             set u to URL of {tab} of w\n\
             set spot to f & f & f\n\
             try\n\
             set {{l, p, r, b}} to bounds of w\n\
             set spot to (l as text) & f & (p as text) & f & (r as text) & f & (b as text)\n\
             end try\n\
             set found to found & t & f & u & f & f & spot & e\n\
             end try\n\
             end repeat"
        )
    };
    let body = match dictionary {
        Dictionary::Chromium => browser("active tab", "title"),
        Dictionary::Safari => browser("current tab", "name"),
        Dictionary::Skim => "if (count of documents) is 0 then return \"\"\n\
             set t to name of front document\n\
             set p to path of front document\n\
             set n to index of current page of front document\n\
             set found to t & f & p & f & n & e"
            .to_owned(),
        Dictionary::Preview => "if (count of documents) is 0 then return \"\"\n\
             set t to name of front document\n\
             set p to path of front document\n\
             set found to t & f & p & e"
            .to_owned(),
    };
    Some(format!(
        "set f to character id 31\nset e to character id 30\nset found to \"\"\n\
         tell application \"{name}\"\n{body}\nend tell\nreturn found"
    ))
}

/// Reads what [`script`] printed, the front window first.
pub fn answers(app: &str, printed: &str) -> Vec<Answer> {
    let Some((_, _, dictionary)) = APPS.iter().find(|(name, ..)| *name == app) else {
        return Vec::new();
    };
    printed.split(WINDOW).filter_map(|window| answer(app, *dictionary, window)).collect()
}

fn answer(app: &str, dictionary: Dictionary, window: &str) -> Option<Answer> {
    let fields: Vec<&str> = window.split(FIELD).map(str::trim).collect();
    let field = |n: usize| fields.get(n).copied().unwrap_or_default();
    let edge = |n: usize| field(n).parse::<f32>().ok().map(|v| v.round() as i32);
    let place = || {
        let (left, top, right, bottom) = (edge(3)?, edge(4)?, edge(5)?, edge(6)?);
        (right > left && bottom > top).then(|| Rect::new(left, top, right - left, bottom - top))
    };
    let mut found = Answer {
        app: app.to_owned(),
        title: field(0).to_owned(),
        url: None,
        path: None,
        page: None,
        place: place(),
    };
    let second = field(1);
    match dictionary {
        Dictionary::Chromium | Dictionary::Safari => {
            let web = second.starts_with("http://") || second.starts_with("https://");
            found.url = web.then(|| second.to_owned());
        }
        Dictionary::Skim | Dictionary::Preview => {
            found.path = second.starts_with('/').then(|| second.to_owned());
            found.page = field(2).parse().ok().filter(|n| *n > 0);
        }
    }
    let known = !found.title.is_empty() || found.place.is_some();
    // A window without a web address counts too: it may be the one captured.
    (known && !window.trim().is_empty()).then_some(found)
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same title: one holds the other, as browsers and readers add their own
/// name, a page number or a profile to it. The window list cuts a long one in
/// the middle: "Unraveling the pathway towards …er electrolytes".
fn same_title(listed: &str, said: &str) -> bool {
    let (listed, said) = (tidy(listed), tidy(said));
    let long_enough = |t: &str| t.chars().count() >= 3;
    long_enough(&said)
        && (listed == said
            || listed.contains(&said)
            || (long_enough(&listed) && said.contains(&listed))
            || listed.split_once('…').is_some_and(|(start, end)| {
                long_enough(start) && long_enough(end) && {
                    said.strip_prefix(start.trim_end())
                        .is_some_and(|rest| rest.contains(end.trim()))
                }
            }))
}

/// The same place, give or take what rounding does.
fn same_place(a: Rect, b: Rect) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= 2;
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}

/// The answer about the window `title` at `place`. Windows that cover each other
/// exactly, as full-size ones do, are told apart by title, and if that changed
/// since, it is the front one: that is what was seen. One without a title, such
/// as Chrome's toolbar in full screen, belongs to the window it lies on.
fn about<'a>(app: &str, title: &str, place: Rect, answers: &'a [Answer]) -> Option<&'a Answer> {
    let own = || answers.iter().filter(|a| a.app == app);
    let there: Vec<&Answer> =
        own().filter(|a| a.place.is_some_and(|p| same_place(p, place))).collect();
    if let [only] = there[..] {
        return Some(only);
    }
    let front = there.first().copied();
    there
        .into_iter()
        .find(|a| same_title(title, &a.title))
        .or(front)
        .or_else(|| own().find(|a| same_title(title, &a.title)))
        .or_else(|| {
            let under = |a: &&Answer| a.place.is_some_and(|p| p.intersection(&place).is_some());
            let mut under = own().filter(under);
            under.next().filter(|_| title.trim().is_empty() && under.next().is_none())
        })
}

/// A `file://` link for a path, with what a URL cannot hold escaped.
pub fn file_link(path: &str) -> String {
    let mut out = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// What a capture of the window `app`/`title` at `place` came from, given what
/// the apps said when the screen froze.
pub fn seen(app: &str, title: &str, place: Rect, answers: &[Answer]) -> Seen {
    let given = |s: &str| Some(s.to_owned()).filter(|s| !s.trim().is_empty());
    let window_title = given(title).filter(|_| !is_browser(app));
    let mut seen = Seen { application: given(app), window_title, ..Seen::default() };
    seen.observed_by.application = seen.application.as_ref().map(|_| How::WindowList);
    seen.observed_by.window_title = seen.window_title.as_ref().map(|_| How::WindowList);
    let Some(answer) = about(app, title, place, answers) else {
        return seen;
    };
    if let Some(url) = &answer.url {
        seen.url = Some(url.clone());
        seen.observed_by.url = Some(How::AppScript);
    }
    if let Some(path) = &answer.path {
        seen.document = Some(file_link(path));
        seen.observed_by.document = Some(How::AppScript);
        if let Some(page) = answer.page {
            seen.page = Some(page - 1);
            seen.observed_by.page = Some(How::AppScript);
        }
    }
    seen
}

/// The same PNG with `text` in an iTXt chunk named [`PASTEBOARD_TYPE`], so that
/// a saved capture keeps where it came from. Not a PNG: returned as it is.
pub fn with_text_chunk(png: &[u8], text: &str) -> Vec<u8> {
    const END: usize = 12; // length, "IEND", CRC
    let is_png = png.starts_with(b"\x89PNG\r\n\x1a\n") && png.len() > 8 + END;
    if !is_png || &png[png.len() - 8..png.len() - 4] != b"IEND" {
        return png.to_vec();
    }
    // Keyword, then no compression, no language and no translated keyword.
    let mut body = b"iTXt".to_vec();
    body.extend_from_slice(PASTEBOARD_TYPE.as_bytes());
    body.extend_from_slice(&[0, 0, 0, 0, 0]);
    body.extend_from_slice(text.as_bytes());
    let mut out = png[..png.len() - END].to_vec();
    out.extend_from_slice(&((body.len() - 4) as u32).to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    out.extend_from_slice(&png[png.len() - END..]);
    out
}

/// The text [`with_text_chunk`] put in, if it is there.
pub fn text_chunk(png: &[u8]) -> Option<String> {
    let mut at = 8;
    while at + 12 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().ok()?) as usize;
        let kind = &png[at + 4..at + 8];
        let data = png.get(at + 8..at + 8 + length)?;
        if kind == b"iTXt" && data.starts_with(PASTEBOARD_TYPE.as_bytes()) {
            let rest = data.get(PASTEBOARD_TYPE.len() + 5..)?;
            return String::from_utf8(rest.to_vec()).ok();
        }
        at += 12 + length;
    }
    None
}

/// CRC-32 as PNG uses it (ISO 3309).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { 0xedb8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(
        app: &str,
        title: &str,
        url: Option<&str>,
        path: Option<&str>,
        page: Option<u32>,
    ) -> Answer {
        Answer {
            app: app.into(),
            title: title.into(),
            url: url.map(str::to_owned),
            path: path.map(str::to_owned),
            page,
            place: None,
        }
    }

    /// As [`script`] prints them.
    fn printed(windows: &[&[&str]]) -> String {
        windows.iter().map(|w| w.join("\u{1f}") + "\u{1e}").collect()
    }

    const HERE: Rect = Rect { x: 0, y: 25, width: 1200, height: 800 };

    #[test]
    fn only_known_apps_are_asked() {
        let chrome = script("Google Chrome").unwrap();
        assert!(chrome.contains("tell application \"Google Chrome\""));
        assert!(chrome.contains("URL of active tab of w"));
        assert!(script("Skim").unwrap().contains("current page"));
        assert_eq!(script("Terminal"), None);
        assert_eq!(script("Google Chrome\" to quit --"), None);
    }

    #[test]
    fn answers_are_read_and_checked() {
        let paper = "https://arxiv.org/abs/1706.03762";
        let chrome = printed(&[
            &["Attention Is All You Need", paper, "", "0", "25", "1200", "825"],
            &["New Tab", "chrome://newtab/", "", "", "", "", ""],
        ]);
        let read = answers("Google Chrome", &chrome);
        assert_eq!(read[0].url.as_deref(), Some(paper));
        assert_eq!(read[0].place, Some(HERE));
        assert_eq!((read[1].url.as_deref(), read[1].place), (None, None));

        let skim = answers("Skim", &printed(&[&["paper.pdf", "/Users/a/Papers/paper.pdf", "4"]]));
        let path = Some("/Users/a/Papers/paper.pdf");
        assert_eq!(skim, [said("Skim", "paper.pdf", None, path, Some(4))]);
        let unsaved = answers("Preview", &printed(&[&["x.pdf", "missing value"]]));
        assert_eq!(unsaved[0].path, None);
        assert!(answers("Safari", "\n").is_empty());
        assert!(answers("Terminal", &printed(&[&["a", "https://x.org"]])).is_empty());
    }

    #[test]
    fn a_window_is_known_by_its_place_first() {
        let at = |title: &str, url: &str, place: Rect| Answer {
            place: Some(place),
            ..said("Google Chrome", title, Some(url), None, None)
        };
        let url = |title: &str, place: Rect, answers: &[Answer]| {
            seen("Google Chrome", title, place, answers).url
        };
        let small = Rect::new(300, 200, 640, 480);
        let two = [at("Mail", "https://mail", small), at("Unread (3)", "https://news", HERE)];
        // The title changed since, or was never the same.
        assert_eq!(url("Unread (4)", HERE, &two).as_deref(), Some("https://news"));
        // Two that cover each other: the title decides, else the front one.
        let paper =
            "Unraveling the pathway towards solid-state polymer electrolytes - ScienceDirect";
        let same = [at("Mail", "https://mail", HERE), at(paper, "https://paper", HERE)];
        let cut = "Unraveling the pathway towards …er electrolytes - ScienceDirect";
        assert_eq!(url(cut, HERE, &same).as_deref(), Some("https://paper"));
        assert_eq!(url("Something else", HERE, &same).as_deref(), Some("https://mail"));
        // Chrome's toolbar in full screen, a window of its own.
        let bar = Rect::new(0, 0, 1200, 60);
        assert_eq!(url("", bar, &two[1..]).as_deref(), Some("https://news"));
        assert_eq!(url("", bar, &same), None);
        // A new tab has no address to give, and another window's is not its own.
        let empty = Answer { url: None, ..at("New Tab", "", HERE) };
        assert_eq!(url("New Tab", HERE, &[empty, at("Mail", "https://mail", small)]), None);
    }

    #[test]
    fn a_browser_gives_its_address_only_for_the_window_captured() {
        let answers = [said(
            "Google Chrome",
            "Zwitterionic Polymers | Chem. Rev.",
            Some("https://pubs.acs.org/doi/10.1021/x"),
            None,
            None,
        )];
        let front = seen(
            "Google Chrome",
            "Zwitterionic Polymers | Chem. Rev. - Google Chrome",
            HERE,
            &answers,
        );
        assert_eq!(front.url.as_deref(), Some("https://pubs.acs.org/doi/10.1021/x"));
        assert_eq!(front.observed_by.url, Some(How::AppScript));
        assert_eq!((front.window_title, front.observed_by.window_title), (None, None));

        // Another Chrome window, behind: its address is not this one's.
        let behind = seen("Google Chrome", "Inbox (3)", HERE, &answers);
        assert_eq!((behind.url, behind.window_title), (None, None));
        // Another app with the same title.
        assert_eq!(seen("Safari", "Zwitterionic Polymers | Chem. Rev.", HERE, &answers).url, None);
    }

    #[test]
    fn a_reader_gives_its_file_and_page() {
        let answers =
            [said("Skim", "My Paper (2).pdf", None, Some("/Users/a/My Paper (2).pdf"), Some(4))];
        let found = seen("Skim", "My Paper (2).pdf (page 4 of 15)", HERE, &answers);
        assert_eq!(found.document.as_deref(), Some("file:///Users/a/My%20Paper%20%282%29.pdf"));
        assert_eq!((found.page, found.observed_by.page), (Some(3), Some(How::AppScript)));
    }

    #[test]
    fn short_titles_do_not_match_by_chance() {
        let answers = [
            said("Safari", "", Some("https://x.org"), None, None),
            said("Preview", "a", None, Some("/a"), None),
        ];
        assert_eq!(seen("Safari", "Anything", HERE, &answers).url, None);
        assert_eq!(seen("Preview", "a.pdf", HERE, &answers).document, None);
    }

    #[test]
    fn a_saved_png_keeps_its_source() {
        // The smallest PNG: one transparent pixel.
        let png: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0,
            0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 10, b'I', b'D',
            b'A', b'T', 0x78, 0x9c, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0d, 0x0a, 0x2d, 0xb4, 0, 0, 0, 0,
            b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82,
        ];
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        let text = r#"{"client":"oculi","url":"https://例え.jp/a"}"#;
        let kept = with_text_chunk(png, text);
        assert_eq!(text_chunk(&kept).as_deref(), Some(text));
        assert!(kept.ends_with(&png[png.len() - 12..]));
        assert_eq!(text_chunk(png), None);
        assert_eq!(with_text_chunk(b"not a png", text), b"not a png");
    }

    #[test]
    fn source_has_the_pasteboard_shape() {
        let answers = [said("Skim", "p.pdf", None, Some("/p.pdf"), Some(1))];
        let json = serde_json::to_value(seen("Skim", "p.pdf", HERE, &answers)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "application": "Skim", "window_title": "p.pdf", "document": "file:///p.pdf", "page": 0,
                "observed_by": { "application": "window_list", "window_title": "window_list",
                    "document": "app_script", "page": "app_script" },
            })
        );
    }
}
