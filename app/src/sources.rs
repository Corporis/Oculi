//! Where captures come from (SOURCE-001 to -004): one setting, on unless the
//! user turns it off, for the pasteboard as for sending. When the screen
//! freezes, browsers and readers on screen are asked about their front window
//! on a thread of their own; when the capture finishes, the answer counts only
//! if it is about the window the selection is on (`oculi_core::source`).

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use gpui::{App, Global};
use oculi_capture::{Frame, WindowArea};
use oculi_core::source::{self, Answer, Seen};
use serde::{Deserialize, Serialize};

/// How long one app may take to answer. A first question can wait on the
/// user's answer to macOS's Automation prompt; then nothing is known this time.
const ONE_APP: Duration = Duration::from_millis(1500);
/// How long a finished capture waits for answers still coming.
const AT_THE_END: Duration = Duration::from_millis(300);

#[derive(Default, Serialize, Deserialize)]
struct Choice {
    on: bool,
}

/// Whether captures say where they come from.
pub struct Sources {
    on: bool,
    file: PathBuf,
}
impl Global for Sources {}

/// The answers of the capture in progress, while they come.
pub struct Asking(Receiver<Vec<Answer>>);

/// On the first start the choice is on, kept, and the apps running are asked
/// once, so that macOS asks about Automation now and not over a capture.
pub fn install(folder: PathBuf, cx: &mut App) {
    let file = folder.join("sources.json");
    let (on, first) = match std::fs::read(&file) {
        Ok(bytes) => (serde_json::from_slice::<Choice>(&bytes).map_or(true, |c| c.on), false),
        Err(_) => (true, true),
    };
    let sources = Sources { on, file };
    if first {
        sources.keep();
        ask_running();
    }
    cx.set_global(sources);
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

/// Asks the known apps that are running, on a thread of their own.
fn ask_running() {
    std::thread::spawn(|| {
        for app in running(&source::known_apps()) {
            ask(&app);
        }
    });
}

pub fn is_on(cx: &App) -> bool {
    cx.global::<Sources>().on
}

pub fn toggle(cx: &mut App) {
    let sources = cx.global_mut::<Sources>();
    sources.on = !sources.on;
    sources.keep();
    if sources.on {
        ask_running();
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
    std::thread::spawn(move || {
        let answers = apps.iter().filter_map(|app| ask(app)).collect();
        let _ = send.send(answers);
    });
    Some(Asking(receive))
}

/// What the capture of `window` came from. Nothing without the setting.
pub fn seen(window: Option<&WindowArea>, asking: Option<Asking>, cx: &App) -> Option<Seen> {
    if !is_on(cx) {
        return None;
    }
    let window = window?;
    let answers = asking.and_then(|a| a.0.recv_timeout(AT_THE_END).ok()).unwrap_or_default();
    Some(source::seen(&window.app, &window.title, &answers))
}

/// Apps among `names` that are running. Asking whether one runs starts nothing.
fn running(names: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for name in names {
        let script = format!("application \"{name}\" is running");
        if run(&script).is_some_and(|out| out.trim() == "true") {
            found.push((*name).to_owned());
        }
    }
    found
}

fn ask(app: &str) -> Option<Answer> {
    let printed = run(&source::script(app)?)?;
    source::answer(app, &printed)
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
