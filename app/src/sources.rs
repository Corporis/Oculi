//! Where captures come from (SOURCE-001 to -004): one setting, on unless the
//! user turns it off, for the pasteboard as for sending. When the screen
//! freezes, the browsers and readers on screen are asked about their windows,
//! each on a thread of its own; when the capture finishes, an answer counts only
//! if it is about the window the selection is on (`oculi_core::source`).
//!
//! macOS asks the person once for each app. That happens when Oculi starts, or
//! after the first capture of an app that was not running then, never over a
//! capture.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use gpui::{App, Global};
use oculi_capture::{Frame, WindowArea};
use oculi_core::source::{self, Answer, Seen};
use serde::{Deserialize, Serialize};

use crate::platform::{self, Automation};

/// How long one app may take to answer.
const ONE_APP: Duration = Duration::from_millis(1500);
/// How long a finished capture waits for the app it shows, if that has not
/// answered yet. Most answer in a fraction of this, before a selection is made.
const AT_THE_END: Duration = Duration::from_millis(1000);

#[derive(Serialize, Deserialize)]
struct Choice {
    on: bool,
}

/// Whether captures say where they come from.
pub struct Sources {
    on: bool,
    file: PathBuf,
}
impl Global for Sources {}

/// The answers of the capture in progress, app by app, while they come.
pub struct Asking(Receiver<(String, Vec<Answer>)>);

/// On until the person turns it off.
pub fn install(folder: PathBuf, cx: &mut App) {
    let file = folder.join("sources.json");
    let on = std::fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Choice>(&bytes).ok())
        .is_none_or(|choice| choice.on);
    if on {
        ask_permission(source::known_apps().collect());
    }
    cx.set_global(Sources { on, file });
}

impl Sources {
    fn keep(&self) {
        let bytes = serde_json::to_vec(&Choice { on: self.on }).unwrap_or_default();
        let written = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
        if let Err(error) = written.and_then(|()| std::fs::write(&self.file, &bytes)) {
            tracing::error!(%error, "cannot keep the choice");
        }
    }
}

fn permission(app: &str, ask: bool) -> Automation {
    source::bundle(app).map_or(Automation::NotRunning, |bundle| platform::automation(bundle, ask))
}

/// Has macOS ask about those of `apps` that run and that it has not asked about.
fn ask_permission(apps: Vec<&'static str>) {
    std::thread::spawn(move || {
        for app in apps {
            if permission(app, true) == Automation::Denied {
                tracing::warn!(app, "not allowed to ask for addresses");
            }
        }
    });
}

/// For Settings: whether the apps that run may be asked, in words, and whether
/// one may not.
pub fn permissions() -> (String, bool) {
    let states: Vec<_> = source::known_apps().map(|app| (app, permission(app, false))).collect();
    let in_state = |state| {
        let apps: Vec<_> =
            states.iter().filter(|(_, s)| *s == state).map(|(app, _)| *app).collect();
        apps.join(", ")
    };
    let (allowed, denied) = (in_state(Automation::Allowed), in_state(Automation::Denied));
    let said = match (allowed.is_empty(), denied.is_empty()) {
        (_, false) => format!("Not allowed for {denied}"),
        (false, true) => format!("Allowed for {allowed}"),
        (true, true) => "macOS asks when you first capture a browser".to_owned(),
    };
    (said, !denied.is_empty())
}

pub fn is_on(cx: &App) -> bool {
    cx.global::<Sources>().on
}

pub fn toggle(cx: &mut App) {
    let sources = cx.global_mut::<Sources>();
    sources.on = !sources.on;
    sources.keep();
    if sources.on {
        ask_permission(source::known_apps().collect());
    }
}

/// Starts asking, if the user wants sources. Only apps with a window on screen
/// are asked, so none is started.
pub fn ask_on_freeze(frames: &[Frame], cx: &App) -> Option<Asking> {
    if !is_on(cx) {
        return None;
    }
    let mut apps: Vec<String> = Vec::new();
    for window in frames.iter().flat_map(|f| &f.windows) {
        if source::script(&window.app).is_some() && !apps.contains(&window.app) {
            apps.push(window.app.clone());
        }
    }
    let (send, receive) = channel();
    for app in apps {
        let send = send.clone();
        std::thread::spawn(move || {
            let answers = ask(&app);
            let _ = send.send((app, answers));
        });
    }
    Some(Asking(receive))
}

/// What the capture of `window` came from. Nothing without the setting.
pub fn seen(window: Option<&WindowArea>, asking: Option<Asking>, cx: &App) -> Option<Seen> {
    if !is_on(cx) {
        return None;
    }
    let window = window?;
    let answers = asking.map(|asking| asking.about(&window.app)).unwrap_or_default();
    if answers.is_empty() {
        // The next capture of it will know.
        ask_permission(source::known_apps().filter(|app| *app == window.app).collect());
    }
    Some(source::seen(&window.app, &window.title, window.place, &answers))
}

impl Asking {
    /// What `app` said, waiting for it if it was asked and may still answer.
    fn about(self, app: &str) -> Vec<Answer> {
        let until = Instant::now() + AT_THE_END;
        source::bundle(app)
            .and_then(|_| {
                std::iter::from_fn(|| {
                    self.0.recv_timeout(until.saturating_duration_since(Instant::now())).ok()
                })
                .find(|(from, _)| from == app)
            })
            .map(|(_, answers)| answers)
            .unwrap_or_default()
    }
}

/// Asks an app about its windows, if macOS allows it already.
fn ask(app: &str) -> Vec<Answer> {
    if permission(app, false) != Automation::Allowed {
        return Vec::new();
    }
    let printed = source::script(app).and_then(|script| run(&script));
    printed.map(|printed| source::answers(app, &printed)).unwrap_or_default()
}

/// Runs AppleScript through `osascript`, giving up after [`ONE_APP`].
fn run(script: &str) -> Option<String> {
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if started.elapsed() > ONE_APP => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browsers open now, asked as in a capture. It prints no address:
    /// `cargo test -p oculi -- --ignored --nocapture browsers_on_screen`
    #[test]
    #[ignore = "asks the browsers that are open"]
    fn browsers_on_screen_give_their_address() {
        let frames = oculi_capture::freeze_all().unwrap();
        for window in frames.iter().flat_map(|f| &f.windows) {
            if source::script(&window.app).is_none() {
                continue;
            }
            let started = Instant::now();
            let answers = ask(&window.app);
            let took = started.elapsed();
            let seen = source::seen(&window.app, &window.title, window.place, &answers);
            // Another title: only the place can tell.
            let by_place = source::seen(&window.app, "", window.place, &answers);
            println!(
                "{} {:?}, title of {}: {} windows in {took:?}, address {}, by place alone {}",
                window.app,
                window.place,
                window.title.chars().count(),
                answers.len(),
                seen.url.is_some(),
                by_place.url.is_some(),
            );
        }
    }
}
