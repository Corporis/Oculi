//! Oculi: lives in the menu bar; ⌥C freezes every display and opens the
//! capture overlay on each; ⌥V pins the clipboard.

mod builtins;
mod cli;
mod instance;
mod pins;
mod platform;
mod plugins;
mod send;
mod settings;
#[cfg(feature = "snapshot")]
mod snapshot;
mod sources;
mod worker;

use std::{path::PathBuf, rc::Rc, sync::Arc};

use chrono::{Datelike, Timelike};
use clap::Parser;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use gpui::{
    ActivationPolicy, App, AppContext, Bounds, DisplayId, Global, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use image::RgbaImage;
use oculi_capture::Frame;
use oculi_core::naming::{Stamp, capture_file_name};
use oculi_ui::{Assets, Outcome, Overlay};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

/// eSearch's default capture shortcut.
const HOTKEY_TITLE: &str = "⌥C";
const PIN_HOTKEY_TITLE: &str = "⌥V";
const HIDE_PINS_TITLE: &str = "⌥H";
/// For Settings; the menu shows the same keys.
const SHORTCUTS: &[(&str, &str)] = &[
    ("Capture", HOTKEY_TITLE),
    ("Pin from clipboard", PIN_HOTKEY_TITLE),
    ("Hide or show all pins", HIDE_PINS_TITLE),
];

enum Command {
    Capture,
    PinClipboard,
    TogglePins,
    ClosePins,
    ReleasePassthrough,
    ToggleExportStyle,
    ToggleSources,
    Settings,
    PinMenu(String),
    PinFile(PathBuf),
    Send(send::Command),
    Quit,
}

/// Whether copied and saved images get rounded corners and a shadow.
#[derive(Default)]
struct ExportStyle(bool);
impl Global for ExportStyle {}

/// The overlays of the capture in progress, one per display, when the
/// screen was frozen, and what the apps on it are saying about themselves.
#[derive(Default)]
struct Session(
    Vec<WindowHandle<Overlay>>,
    Option<chrono::DateTime<chrono::Local>>,
    Option<sources::Asking>,
);
impl Global for Session {}

/// The plugins and their downloads, for every capture.
struct PluginHost(Rc<plugins::Plugins>);
impl Global for PluginHost {}

/// Kept alive for as long as Oculi runs: dropping either removes it.
struct Shell {
    _tray: TrayIcon,
    _hotkeys: Option<GlobalHotKeyManager>,
}
impl Global for Shell {}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "oculi=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let args = cli::Args::parse();
    if let Some([plugin, action]) = args.run_plugin.as_deref() {
        let served = worker::serve(&builtins::plugins(), &plugins::models(), plugin, action);
        std::process::exit(match served {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("oculi: {error}");
                1
            }
        });
    }
    if args.warm_plugins {
        worker::warm(&builtins::plugins());
        return;
    }
    #[cfg(feature = "snapshot")]
    if let Some(dir) = &args.snapshot {
        std::process::exit(match snapshot::draw(dir) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("oculi: {error}");
                1
            }
        });
    }
    if args.headless() {
        std::process::exit(match headless(&args) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("oculi: {error}");
                1
            }
        });
    }
    let request = match (&args.pin, args.capture) {
        (Some(file), _) => {
            Some(instance::Request::Pin(std::fs::canonicalize(file).unwrap_or(file.clone())))
        }
        (None, true) => Some(instance::Request::Capture),
        (None, false) => None,
    };
    let listener = match instance::claim(request.as_ref()) {
        Ok(Some(listener)) => listener,
        Ok(None) => return,
        Err(error) => {
            eprintln!("oculi: cannot start: {error}");
            std::process::exit(1);
        }
    };
    let (commands, receiver) = async_channel::unbounded();
    {
        let commands = commands.clone();
        instance::serve(listener, move |request| {
            let _ = commands.try_send(match request {
                instance::Request::Capture => Command::Capture,
                instance::Request::Pin(file) => Command::PinFile(file),
            });
        });
    }
    match request {
        Some(instance::Request::Capture) => {
            let _ = commands.try_send(Command::Capture);
        }
        Some(instance::Request::Pin(file)) => {
            let _ = commands.try_send(Command::PinFile(file));
        }
        None => {}
    }
    gpui_platform::application().with_assets(Assets).run(move |cx| {
        cx.set_activation_policy(ActivationPolicy::Accessory);
        cx.set_global(Session::default());
        cx.set_global(ExportStyle::default());
        let host = Rc::new(plugins::Plugins::new());
        host.warm(cx);
        cx.set_global(PluginHost(host));
        pins::install(cx);
        send::install(commands.clone(), cx);
        sources::install(send::folder(), cx);
        let tray = match tray(commands.clone(), cx) {
            Ok(tray) => tray,
            Err(error) => {
                tracing::error!(%error, "cannot add Oculi to the menu bar");
                cx.quit();
                return;
            }
        };
        let hotkeys = hotkey(commands.clone());
        cx.set_global(Shell { _tray: tray, _hotkeys: hotkeys });
        if !platform::can_capture() {
            platform::ask_to_capture();
        }
        cx.spawn(async move |cx| {
            while let Ok(command) = receiver.recv().await {
                cx.update(|cx| match command {
                    Command::Capture => capture(cx),
                    Command::PinClipboard => pins::from_clipboard(cx),
                    Command::TogglePins => pins::toggle_hidden(cx),
                    Command::ClosePins => pins::close_all(cx),
                    Command::ReleasePassthrough => pins::release_passthrough(cx),
                    Command::ToggleExportStyle => {
                        let style = cx.global_mut::<ExportStyle>();
                        style.0 = !style.0;
                    }
                    Command::ToggleSources => sources::toggle(cx),
                    Command::Settings => {
                        let host = cx.global::<PluginHost>().0.clone();
                        settings::show(host, SHORTCUTS, cx);
                    }
                    Command::PinMenu(id) => pins::menu_chosen(&id, cx),
                    Command::PinFile(file) => pins::from_file(&file, cx),
                    Command::Send(command) => send::act(command, cx),
                    Command::Quit => cx.quit(),
                });
            }
        })
        .detach();
    });
}

fn tray(
    commands: async_channel::Sender<Command>,
    cx: &App,
) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let item = |id: &str, label: String| MenuItem::with_id(id, label, true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &item("capture", format!("Capture\t{HOTKEY_TITLE}")),
        &item("pin-clipboard", format!("Pin from Clipboard\t{PIN_HOTKEY_TITLE}")),
        &PredefinedMenuItem::separator(),
        &item("toggle-pins", format!("Hide or Show All Pins\t{HIDE_PINS_TITLE}")),
        &item("release-passthrough", "Stop Click Through on All Pins".into()),
        &item("close-pins", "Close All Pins".into()),
        &PredefinedMenuItem::separator(),
        &CheckMenuItem::with_id(
            "export-style",
            "Copy and Save with Rounded Corners and Shadow",
            true,
            false,
            None,
        ),
        &CheckMenuItem::with_id(
            "sources",
            "Record Where Captures Come From",
            true,
            sources::is_on(cx),
            None,
        ),
        send::menu(cx),
        &PredefinedMenuItem::separator(),
        &item("settings", "Settings…".into()),
        &item("quit", "Quit Oculi".into()),
    ])?;
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let command = match event.id.as_ref() {
            "capture" => Command::Capture,
            "pin-clipboard" => Command::PinClipboard,
            "toggle-pins" => Command::TogglePins,
            "release-passthrough" => Command::ReleasePassthrough,
            "close-pins" => Command::ClosePins,
            "export-style" => Command::ToggleExportStyle,
            "sources" => Command::ToggleSources,
            "settings" => Command::Settings,
            "quit" => Command::Quit,
            id if id.starts_with(send::MENU_PREFIX) => match send::Command::chosen(id) {
                Some(command) => Command::Send(command),
                None => return,
            },
            id if id.starts_with("pin:") => Command::PinMenu(id.to_string()),
            _ => return,
        };
        let _ = commands.try_send(command);
    })));
    Ok(TrayIconBuilder::new()
        .with_icon_templated(tray_icon_image()?)
        .with_tooltip("Oculi")
        .with_menu(Box::new(menu))
        .build()?)
}

/// The menu bar wants a one-colour template: the logo's silhouette, taken
/// from its alpha. The logo itself is unchanged.
fn tray_icon_image() -> Result<Icon, Box<dyn std::error::Error>> {
    let source = image::load_from_memory(include_bytes!("../assets/tray-source.png"))?.to_rgba8();
    let (w, h) = source.dimensions();
    let mut rgba = source.into_raw();
    for p in rgba.as_chunks_mut::<4>().0 {
        p[0] = 0;
        p[1] = 0;
        p[2] = 0;
    }
    Ok(Icon::from_rgba(rgba, w, h)?)
}

fn hotkey(commands: async_channel::Sender<Command>) -> Option<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new()
        .inspect_err(|error| tracing::error!(%error, "no global shortcut"))
        .ok()?;
    let keys = [
        (HotKey::new(Some(Modifiers::ALT), Code::KeyC), HOTKEY_TITLE),
        (HotKey::new(Some(Modifiers::ALT), Code::KeyV), PIN_HOTKEY_TITLE),
        (HotKey::new(Some(Modifiers::ALT), Code::KeyH), HIDE_PINS_TITLE),
    ];
    for (key, title) in keys {
        if let Err(error) = manager.register(key) {
            tracing::error!(%error, "cannot register {title}; the menu still does it");
        }
    }
    let ids = keys.map(|(k, _)| k.id());
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state() != HotKeyState::Pressed {
            return;
        }
        let command = match ids.iter().position(|id| *id == event.id()) {
            Some(0) => Command::Capture,
            Some(1) => Command::PinClipboard,
            Some(2) => Command::TogglePins,
            _ => return,
        };
        let _ = commands.try_send(command);
    }));
    Some(manager)
}

fn capture(cx: &mut App) {
    if !cx.global::<Session>().0.is_empty() {
        return;
    }
    if !platform::can_capture() {
        tracing::warn!("no screen-recording permission; opening System Settings");
        platform::ask_to_capture();
        platform::open_capture_settings();
        return;
    }
    let started = std::time::Instant::now();
    let at = chrono::Local::now();
    let frames = match oculi_capture::freeze_all() {
        Ok(frames) => frames,
        Err(error) => {
            tracing::error!(%error, "capture failed");
            return;
        }
    };
    let asking = sources::ask_on_freeze(&frames, cx);
    let pointer = platform::pointer();
    let host = cx.global::<PluginHost>().0.clone();
    let mut windows = Vec::with_capacity(frames.len());
    let focused = frames.iter().position(|f| contains(f, pointer)).unwrap_or(0);
    for (i, frame) in frames.into_iter().enumerate() {
        let (origin, points) = (frame.origin, frame.points);
        let display = [origin.0 as f32, origin.1 as f32, points.0 as f32, points.1 as f32];
        let frame = Arc::new(frame);
        let host = host.clone();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(0.0), px(0.0)),
                size: size(px(frame.points.0 as f32), px(frame.points.1 as f32)),
            })),
            titlebar: None,
            // On a Mac, shown once it covers the display.
            focus: i == focused && cfg!(not(target_os = "macos")),
            show: cfg!(not(target_os = "macos")),
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: Some(DisplayId::new(frame.display_id as u64)),
            window_background: WindowBackgroundAppearance::Opaque,
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| Overlay::new(frame, host, finish, cx));
            window.focus(&view.read(cx).focus_handle(), cx);
            view
        });
        match opened {
            Ok(handle) => {
                let _ = handle.update(cx, |_, window, _| {
                    platform::show_over_everything(window, display, i == focused);
                });
                windows.push(handle);
            }
            Err(error) => tracing::error!(%error, "cannot open the overlay"),
        }
    }
    tracing::info!(displays = windows.len(), elapsed = ?started.elapsed(), "capture open");
    cx.set_global(Session(windows, Some(at), asking));
}

fn contains(f: &Frame, pointer: Option<(f64, f64)>) -> bool {
    pointer.is_some_and(|(x, y)| {
        let (x0, y0) = (f.origin.0 as f64, f.origin.1 as f64);
        x >= x0 && y >= y0 && x < x0 + f.points.0 as f64 && y < y0 + f.points.1 as f64
    })
}

fn finish(outcome: Outcome, window: Option<oculi_capture::WindowArea>, cx: &mut App) {
    let session = std::mem::take(cx.global_mut::<Session>());
    let at = session.1.unwrap_or_else(chrono::Local::now);
    for handle in session.0 {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
    let seen = match outcome {
        Outcome::Cancel => None,
        _ => sources::seen(window.as_ref(), session.2, cx),
    };
    // First, so that nothing that follows can lose it.
    match &outcome {
        Outcome::Cancel => {}
        Outcome::Send(image) => send::explicit(image, at, seen.clone(), cx),
        Outcome::Copy(image, _) | Outcome::Save(image, _) => {
            send::automatic(image, at, seen.clone(), cx);
        }
        Outcome::Pin { image, shapes, .. } if shapes.is_empty() => {
            send::automatic(image, at, seen.clone(), cx);
        }
        Outcome::Pin { image, shapes, .. } => {
            let flat =
                oculi_render::flatten(image, None, Default::default(), shapes, Default::default());
            send::automatic(&flat, at, seen.clone(), cx);
        }
    }
    // As Cerebri's NewSource, for the pasteboard and the saved file.
    let source = seen.map(|seen| oculi_send::Source {
        client: "oculi".into(),
        captured_at: at.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        intent: oculi_send::Intent::Automatic,
        seen,
    });
    match outcome {
        Outcome::Cancel | Outcome::Send(_) => {}
        Outcome::Copy(image, scale) => copy_with(&styled(image, scale, cx), source.as_ref(), cx),
        Outcome::Save(image, scale) => save_with(styled(image, scale, cx), source.as_ref(), cx),
        Outcome::Pin { image, shapes, at, scale } => {
            pins::open(image, shapes, at, scale, source, cx);
        }
    }
}

/// The exported image, with rounded corners and a shadow when the menu
/// asks for them.
fn styled(image: RgbaImage, scale: f32, cx: &App) -> RgbaImage {
    if !cx.global::<ExportStyle>().0 {
        return image;
    }
    let look =
        oculi_core::pin::Look { radius: 10.0, border: 0.0, shadow: true, ..Default::default() };
    oculi_render::frame(&image, &look, scale)
}

fn png(image: &RgbaImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Err(error) =
        image.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
    {
        tracing::error!(%error, "cannot encode the capture");
    }
    bytes
}

pub(crate) fn copy(image: &RgbaImage, cx: &mut App) {
    copy_with(image, None, cx);
}

/// With where it came from beside it, for Hepatis and Cerebri to keep.
pub(crate) fn copy_with(image: &RgbaImage, source: Option<&oculi_send::Source>, cx: &mut App) {
    let bytes = png(image);
    let json = source.and_then(|s| serde_json::to_vec(s).ok());
    let written = json.is_some_and(|json| {
        platform::copy_png_with(&bytes, oculi_core::source::PASTEBOARD_TYPE, &json)
    });
    if !written {
        let png = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes);
        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&png));
    }
    tracing::info!(width = image.width(), height = image.height(), source = written, "copied");
}

fn file_name() -> String {
    let now = chrono::Local::now();
    capture_file_name(
        Stamp {
            year: now.year(),
            month: now.month(),
            day: now.day(),
            hour: now.hour(),
            minute: now.minute(),
            second: now.second(),
            millis: now.timestamp_subsec_millis(),
        },
        "png",
    )
}

/// eSearch saves to the Pictures folder by default.
fn pictures() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join("Pictures")
}

/// With where it came from inside the PNG (SOURCE-006).
pub(crate) fn save_with(image: RgbaImage, source: Option<&oculi_send::Source>, cx: &mut App) {
    let text = source.and_then(|s| serde_json::to_string(s).ok());
    cx.activate(true);
    let chosen = cx.prompt_for_new_path(&pictures(), Some(&file_name()));
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(path))) = chosen.await {
            let bytes = match &text {
                Some(text) => oculi_core::source::with_text_chunk(&png(&image), text),
                None => png(&image),
            };
            match std::fs::write(&path, bytes) {
                Ok(()) => tracing::info!(path = %path.display(), "saved"),
                Err(error) => tracing::error!(%error, path = %path.display(), "cannot save"),
            }
        }
    })
    .detach();
}

/// `--save`: the display under the pointer, whole, without the overlay.
fn headless(args: &cli::Args) -> Result<(), Box<dyn std::error::Error>> {
    if !platform::can_capture() {
        platform::ask_to_capture();
        return Err(
            "Oculi needs Screen Recording permission (System Settings › Privacy & Security)".into(),
        );
    }
    std::thread::sleep(std::time::Duration::from_millis(args.delay));
    let pointer = platform::pointer();
    let mut frames = oculi_capture::freeze_all()?;
    let i = frames.iter().position(|f| contains(f, pointer)).unwrap_or(0);
    let image = frames.swap_remove(i).image;
    if let Some(dir) = &args.path {
        let path = dir.join(file_name());
        std::fs::write(&path, png(&image))?;
        println!("{}", path.display());
    }
    if args.clipboard {
        gpui_platform::application().run(move |cx| {
            copy(&image, cx);
            cx.quit();
        });
    }
    Ok(())
}
