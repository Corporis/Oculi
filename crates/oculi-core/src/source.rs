//! Where a capture comes from: what Oculi saw when it froze the screen, and
//! nothing it guessed. The shape is `NewSource` in Cerebri's
//! `spec/api-v1.yaml`; on the pasteboard it travels as [`PASTEBOARD_TYPE`].
//!
//! Browsers and readers are asked about their front window when the screen
//! freezes. Their answer counts only if that window is the one the selection
//! is on: same app, same title. Otherwise only the app and title are kept.

use serde::{Deserialize, Serialize};

/// The pasteboard type that carries a source as JSON, beside the image.
pub const PASTEBOARD_TYPE: &str = "dev.corporis.source";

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
    fn it_travels_as_cerebri_reads_it() {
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
