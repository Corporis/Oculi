//! Sending captures to Cerebri: the menu, what is sent when, and the line
//! that says it worked. Everything slow happens on the queue's own thread.

use std::{path::PathBuf, sync::Arc};

use gpui::{
    App, AppContext, Bounds, Global, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, point, px, size,
};
use image::RgbaImage;
use oculi_capture::WindowArea;
use oculi_send::{Connection, Intent, Outbox, Settings, State, Status, Store};
use oculi_ui::{CanSend, Note};
use tray_icon::menu::{CheckMenuItem, MenuItem, PredefinedMenuItem, Submenu};

use crate::platform;

/// When the screen showed what is sent.
type Time = chrono::DateTime<chrono::Local>;

pub const MENU_PREFIX: &str = "send:";

pub enum Command {
    Connect,
    Disconnect,
    ToggleAutomatic,
    ToggleWindowNames,
    Retry,
    Export,
    Discard,
    /// From the queue's thread.
    Changed,
}

impl Command {
    pub fn chosen(id: &str) -> Option<Self> {
        Some(match id.strip_prefix(MENU_PREFIX)? {
            "connect" => Self::Connect,
            "disconnect" => Self::Disconnect,
            "automatic" => Self::ToggleAutomatic,
            "window-names" => Self::ToggleWindowNames,
            "retry" => Self::Retry,
            "export" => Self::Export,
            "discard" => Self::Discard,
            _ => return None,
        })
    }
}

struct Send {
    store: Arc<Store>,
    /// `None` when its folder cannot be made; nothing is sent then.
    outbox: Option<Outbox>,
    settings: Option<Settings>,
    menu: Submenu,
}
impl Global for Send {}

fn folder() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Library/Application Support/Oculi")
}

pub fn install(commands: async_channel::Sender<crate::Command>, cx: &mut App) {
    let store = Arc::new(Store::new(&folder()));
    let settings = store.settings();
    let for_queue = store.clone();
    let outbox = Outbox::open(
        &folder().join("outbox"),
        move || for_queue.connection(),
        move |_| {
            let _ = commands.try_send(crate::Command::Send(Command::Changed));
        },
    )
    .inspect_err(|error| tracing::error!(%error, "cannot open the queue; nothing is sent"))
    .ok();
    cx.set_global(Send { store, outbox, settings, menu: Submenu::new("Cerebri", true) });
    refresh(cx);
}

pub fn menu(cx: &App) -> &Submenu {
    &cx.global::<Send>().menu
}

fn status(cx: &App) -> Status {
    cx.global::<Send>().outbox.as_ref().map(Outbox::status).unwrap_or_default()
}

fn status_line(status: &Status) -> String {
    let mut line = match (&status.state, status.waiting) {
        (State::Refused, n) => format!("Token no longer works, {n} waiting. Connect again"),
        (State::Offline, n) => format!("Cerebri is not running, {n} waiting"),
        (State::Ready, 0) => "Connected".to_string(),
        (State::Ready, n) => format!("Sending {n}"),
    };
    if status.set_aside > 0 {
        line.push_str(&format!(" ({} not accepted)", status.set_aside));
    }
    line
}

/// Menu and buttons follow the settings and the queue.
fn refresh(cx: &mut App) {
    let status = status(cx);
    let send = cx.global::<Send>();
    let connected = send.settings.is_some() && send.outbox.is_some();
    let menu = &send.menu;
    while menu.remove_at(0).is_some() {}
    let item =
        |id: &str, label: &str| MenuItem::with_id(format!("{MENU_PREFIX}{id}"), label, true, None);
    let check = |id: &str, label: &str, on: bool| {
        CheckMenuItem::with_id(format!("{MENU_PREFIX}{id}"), label, true, on, None)
    };
    let left = status.waiting + status.set_aside;
    let built = (|| -> Result<(), tray_icon::menu::Error> {
        if let Some(settings) = send.settings.as_ref().filter(|_| connected) {
            menu.append_items(&[
                &MenuItem::new(status_line(&status), false, None),
                &PredefinedMenuItem::separator(),
                &check("automatic", "Save Every Capture", settings.automatic),
                &check("window-names", "Include App and Window Names", settings.window_names),
                &PredefinedMenuItem::separator(),
            ])?;
        }
        if left > 0 {
            menu.append_items(&[
                &item("retry", "Try Again Now"),
                &item("export", "Export Waiting Captures…"),
                &item("discard", "Discard Waiting Captures…"),
                &PredefinedMenuItem::separator(),
            ])?;
        }
        menu.append(&item("connect", "Connect from Clipboard"))?;
        if connected {
            menu.append(&item("disconnect", "Disconnect"))?;
        }
        Ok(())
    })();
    if let Err(error) = built {
        tracing::error!(%error, "cannot build the Cerebri menu");
    }
    cx.set_global(CanSend(connected));
}

pub fn act(command: Command, cx: &mut App) {
    match command {
        Command::Changed => refresh(cx),
        Command::Connect => connect(cx),
        Command::Disconnect => {
            let send = cx.global_mut::<Send>();
            send.store.disconnect();
            send.settings = None;
            refresh(cx);
        }
        Command::ToggleAutomatic => change(cx, |s| s.automatic = !s.automatic),
        Command::ToggleWindowNames => change(cx, |s| s.window_names = !s.window_names),
        Command::Retry => {
            if let Some(outbox) = &cx.global::<Send>().outbox {
                outbox.retry();
            }
        }
        Command::Export => export(cx),
        Command::Discard => discard(cx),
    }
}

fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let send = cx.global_mut::<Send>();
    if let Some(settings) = &mut send.settings {
        change(settings);
        if let Err(error) = send.store.keep(settings) {
            tracing::error!(%error, "cannot keep the choice");
        }
    }
    refresh(cx);
}

fn connect(cx: &mut App) {
    let text = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
    let store = cx.global::<Send>().store.clone();
    let done = cx.background_spawn(async move {
        let connected = Connection::parse(&text).and_then(|to| store.connect(&to));
        if let Err(error) = &connected {
            platform::tell("Could not connect to Cerebri", &error.to_string());
        }
        connected
    });
    cx.spawn(async move |cx| {
        if let Ok(settings) = done.await {
            cx.update(|cx| {
                // The token does not stay on the clipboard.
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
                let send = cx.global_mut::<Send>();
                send.settings = Some(settings);
                if let Some(outbox) = &send.outbox {
                    outbox.retry();
                }
                refresh(cx);
                note("Connected. New captures are saved by themselves", cx);
            });
        }
    })
    .detach();
}

fn export(cx: &mut App) {
    let Some(outbox) = cx.global::<Send>().outbox.clone() else { return };
    cx.activate(true);
    let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Export Here".into()),
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(folders))) = chosen.await else { return };
        let Some(folder) = folders.into_iter().next() else { return };
        cx.background_spawn(async move {
            if let Err(error) = outbox.export(&folder) {
                platform::tell("Not everything was exported", &error.to_string());
            }
        })
        .await;
    })
    .detach();
}

fn discard(cx: &mut App) {
    let left = status(cx);
    let Some(outbox) = cx.global::<Send>().outbox.clone() else { return };
    let n = left.waiting + left.set_aside;
    let done = cx.background_spawn(async move {
        if platform::ask(
            &format!("Discard the captures that are waiting ({n})?"),
            "They are not in Cerebri yet. This cannot be undone.",
            "Discard",
        ) {
            outbox.discard();
        }
    });
    cx.spawn(async move |cx| {
        done.await;
        cx.update(refresh);
    })
    .detach();
}

/// A finished capture, if the user left automatic saving on.
pub fn automatic(image: &RgbaImage, at: Time, window: Option<WindowArea>, cx: &mut App) {
    if cx.global::<Send>().settings.as_ref().is_some_and(|s| s.automatic) {
        send(image, Intent::Automatic, at, window, cx);
    }
}

/// ⌘D or the bookmark button.
pub fn explicit(image: &RgbaImage, at: Time, window: Option<WindowArea>, cx: &mut App) {
    if cx.global::<CanSend>().0 {
        send(image, Intent::Explicit, at, window, cx);
    }
}

fn send(image: &RgbaImage, intent: Intent, at: Time, window: Option<WindowArea>, cx: &mut App) {
    let state = cx.global::<Send>();
    let (Some(outbox), Some(settings)) = (state.outbox.clone(), &state.settings) else { return };
    let window = window.filter(|_| settings.window_names).map(|w| (w.app, w.title));
    let at = at.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    let image = image.clone();
    let refused_before = outbox.status().set_aside;
    let queued = cx.background_spawn(async move {
        outbox.add(&crate::png(&image), at, intent, window).map(|()| outbox)
    });
    cx.spawn(async move |cx| {
        let outbox = match queued.await {
            Ok(outbox) => outbox,
            Err(error) => {
                tracing::error!(%error, "cannot queue the capture");
                cx.update(|cx| note("Not saved to Cerebri: could not write to disk", cx));
                return;
            }
        };
        if intent == Intent::Explicit {
            // Long enough for a service on this machine to answer.
            cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
            let text = match outbox.status() {
                Status { state: State::Refused, .. } => "Waiting. Connect Oculi to Cerebri again",
                Status { waiting: 0, set_aside, .. } if set_aside <= refused_before => {
                    "Saved to Cerebri"
                }
                Status { waiting: 0, .. } => "Cerebri did not accept it. Oculi still keeps it",
                _ => "Waiting. Sent once Cerebri is open",
            };
            cx.update(|cx| note(text, cx));
        }
        cx.update(refresh);
    })
    .detach();
}

/// One line at the top of the main display for two seconds.
fn note(text: &'static str, cx: &mut App) {
    let (w, h) = Note::SIZE;
    let Some(display) = cx.primary_display() else { return };
    let screen = display.bounds().size;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point((screen.width - px(w)) / 2.0, px(48.0)),
            size: size(px(w), px(h)),
        })),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let Ok(window) = cx.open_window(options, |_, cx| cx.new(|_| Note(text.into()))) else { return };
    let _ = window.update(cx, |_, window, _| platform::set_passthrough(window, true));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
        let _ = window.update(cx, |_, window, _| window.remove_window());
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_line_says_what_waits_and_why() {
        let line = |state, waiting, set_aside| status_line(&Status { state, waiting, set_aside });
        assert_eq!(line(State::Ready, 0, 0), "Connected");
        assert_eq!(line(State::Offline, 3, 0), "Cerebri is not running, 3 waiting");
        assert_eq!(
            line(State::Refused, 1, 2),
            "Token no longer works, 1 waiting. Connect again (2 not accepted)"
        );
    }
}
