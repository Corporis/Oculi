//! Where a capture comes from: what Oculi saw when it froze the screen, and
//! nothing it guessed. On the pasteboard it travels as [`PASTEBOARD_TYPE`].
//!
//! Browsers and readers are asked about their front window when the screen
//! freezes. Their answer counts only if that window is the one the selection
//! is on: same app, same title. Otherwise only the app and title are kept.

use serde::{Deserialize, Serialize};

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

/// What one app said about its front window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub app: String,
    pub title: String,
    pub url: Option<String>,
    /// A path on disk.
    pub path: Option<String>,
    /// Counted from 1, as the app counts.
    pub page: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dictionary {
    /// Chrome, Edge, Brave, Arc, Vivaldi, Chromium: tabs of windows.
    Chromium,
    Safari,
    Skim,
    Preview,
}

/// Apps Oculi asks, by the name the window list gives them.
const APPS: [(&str, Dictionary); 9] = [
    ("Safari", Dictionary::Safari),
    ("Google Chrome", Dictionary::Chromium),
    ("Microsoft Edge", Dictionary::Chromium),
    ("Brave Browser", Dictionary::Chromium),
    ("Arc", Dictionary::Chromium),
    ("Vivaldi", Dictionary::Chromium),
    ("Chromium", Dictionary::Chromium),
    ("Skim", Dictionary::Skim),
    ("Preview", Dictionary::Preview),
];

/// The apps Oculi knows how to ask.
pub fn known_apps() -> Vec<&'static str> {
    APPS.iter().map(|(name, _)| *name).collect()
}

/// The AppleScript that asks `app` about its front window, if Oculi knows how.
/// It answers lines: title, then address or path, then page. Only ask an app
/// that has a window on screen: telling an app something starts it.
pub fn script(app: &str) -> Option<String> {
    let (name, dictionary) = APPS.iter().find(|(name, _)| *name == app)?;
    let body = match dictionary {
        Dictionary::Chromium => {
            "if (count of windows) is 0 then return \"\"\n\
             set t to title of active tab of front window\n\
             set u to URL of active tab of front window\n\
             return t & linefeed & u"
        }
        Dictionary::Safari => {
            "if (count of documents) is 0 then return \"\"\n\
             set t to name of front document\n\
             set u to URL of front document\n\
             return t & linefeed & u"
        }
        Dictionary::Skim => {
            "if (count of documents) is 0 then return \"\"\n\
             set t to name of front document\n\
             set p to path of front document\n\
             set n to index of current page of front document\n\
             return t & linefeed & p & linefeed & n"
        }
        Dictionary::Preview => {
            "if (count of documents) is 0 then return \"\"\n\
             set t to name of front document\n\
             set p to path of front document\n\
             return t & linefeed & p"
        }
    };
    Some(format!("tell application \"{name}\"\n{body}\nend tell"))
}

/// Reads what [`script`] printed.
pub fn answer(app: &str, printed: &str) -> Option<Answer> {
    let (_, dictionary) = APPS.iter().find(|(name, _)| *name == app)?;
    let mut lines = printed.trim_end_matches(['\n', '\r']).split('\n');
    let title = lines.next()?.trim().to_owned();
    let second = lines.next().map(str::trim).filter(|s| !s.is_empty() && *s != "missing value");
    let third = lines.next().map(str::trim);
    let mut found = Answer { app: app.to_owned(), title, url: None, path: None, page: None };
    match dictionary {
        Dictionary::Chromium | Dictionary::Safari => {
            found.url = second
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .map(str::to_owned);
        }
        Dictionary::Skim | Dictionary::Preview => {
            found.path = second.filter(|p| p.starts_with('/')).map(str::to_owned);
            found.page = third.and_then(|n| n.parse().ok()).filter(|n| *n > 0);
        }
    }
    (!found.title.is_empty() && (found.url.is_some() || found.path.is_some())).then_some(found)
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same window: one title holds the other, as browsers and readers add
/// their own name, a page number or a profile to it.
fn same_window(listed: &str, said: &str) -> bool {
    let (listed, said) = (tidy(listed), tidy(said));
    let long_enough = |t: &str| t.chars().count() >= 3;
    long_enough(&said)
        && (listed == said
            || listed.contains(&said)
            || (long_enough(&listed) && said.contains(&listed)))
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

/// What a capture of the window `app`/`title` came from, given what the apps
/// said when the screen froze.
pub fn seen(app: &str, title: &str, answers: &[Answer]) -> Seen {
    let given = |s: &str| Some(s.to_owned()).filter(|s| !s.trim().is_empty());
    let mut seen = Seen { application: given(app), window_title: given(title), ..Seen::default() };
    seen.observed_by.application = seen.application.as_ref().map(|_| How::WindowList);
    seen.observed_by.window_title = seen.window_title.as_ref().map(|_| How::WindowList);
    let Some(answer) = answers.iter().find(|a| a.app == app && same_window(title, &a.title)) else {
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
        }
    }

    #[test]
    fn only_known_apps_are_asked() {
        let chrome = script("Google Chrome").unwrap();
        assert!(chrome.starts_with("tell application \"Google Chrome\""));
        assert!(chrome.contains("URL of active tab of front window"));
        assert!(script("Skim").unwrap().contains("current page"));
        assert_eq!(script("Terminal"), None);
        assert_eq!(script("Google Chrome\" to quit --"), None);
    }

    #[test]
    fn answers_are_read_and_checked() {
        let chrome = answer(
            "Google Chrome",
            "Attention Is All You Need\nhttps://arxiv.org/abs/1706.03762\n",
        );
        assert_eq!(
            chrome,
            Some(said(
                "Google Chrome",
                "Attention Is All You Need",
                Some("https://arxiv.org/abs/1706.03762"),
                None,
                None
            ))
        );
        let skim = answer("Skim", "paper.pdf\n/Users/a/Papers/paper.pdf\n4\n");
        assert_eq!(
            skim,
            Some(said("Skim", "paper.pdf", None, Some("/Users/a/Papers/paper.pdf"), Some(4)))
        );
        assert_eq!(answer("Preview", "x.pdf\nmissing value\n"), None);
        assert_eq!(answer("Safari", "Settings\nfavorites://\n"), None);
        assert_eq!(answer("Safari", ""), None);
        assert_eq!(answer("Terminal", "a\nhttps://x.org"), None);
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
        let front =
            seen("Google Chrome", "Zwitterionic Polymers | Chem. Rev. - Google Chrome", &answers);
        assert_eq!(front.url.as_deref(), Some("https://pubs.acs.org/doi/10.1021/x"));
        assert_eq!(front.observed_by.url, Some(How::AppScript));
        assert_eq!(front.observed_by.window_title, Some(How::WindowList));

        // Another Chrome window, behind: its address is not this one's.
        let behind = seen("Google Chrome", "Inbox (3)", &answers);
        assert_eq!((behind.url, behind.window_title.as_deref()), (None, Some("Inbox (3)")));
        // Another app with the same title.
        assert_eq!(seen("Safari", "Zwitterionic Polymers | Chem. Rev.", &answers).url, None);
    }

    #[test]
    fn a_reader_gives_its_file_and_page() {
        let answers =
            [said("Skim", "My Paper (2).pdf", None, Some("/Users/a/My Paper (2).pdf"), Some(4))];
        let found = seen("Skim", "My Paper (2).pdf (page 4 of 15)", &answers);
        assert_eq!(found.document.as_deref(), Some("file:///Users/a/My%20Paper%20%282%29.pdf"));
        assert_eq!((found.page, found.observed_by.page), (Some(3), Some(How::AppScript)));
    }

    #[test]
    fn short_titles_do_not_match_by_chance() {
        let answers = [
            said("Safari", "", Some("https://x.org"), None, None),
            said("Preview", "a", None, Some("/a"), None),
        ];
        assert_eq!(seen("Safari", "Anything", &answers).url, None);
        assert_eq!(seen("Preview", "a.pdf", &answers).document, None);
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
        let json = serde_json::to_value(seen("Skim", "p.pdf", &answers)).unwrap();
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
