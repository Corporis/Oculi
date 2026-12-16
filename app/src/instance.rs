//! One Oculi at a time. A second launch asks the first to capture and exits,
//! so a launcher binding `oculi --capture` behaves like ⌥C.

use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
};

/// Where Oculi keeps what is not the person's: its socket, its models.
pub fn support_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Library/Application Support/Oculi")
}

fn socket() -> PathBuf {
    let dir = support_dir();
    let _ = std::fs::create_dir_all(&dir);
    dir.join("oculi.sock")
}

/// `Some(listener)` when this is the only Oculi; `None` after handing the
/// request to the one already running.
pub fn claim(request: Option<&Request>) -> std::io::Result<Option<UnixListener>> {
    let path = socket();
    if let Ok(mut other) = UnixStream::connect(&path) {
        let message = match request {
            Some(Request::Capture) => "capture".to_string(),
            Some(Request::Pin(file)) => format!("pin:{}", file.display()),
            None => "hello".to_string(),
        };
        other.write_all(message.as_bytes())?;
        return Ok(None);
    }
    // Nobody answered: a stale socket from a crash.
    let _ = std::fs::remove_file(&path);
    UnixListener::bind(&path).map(Some)
}

/// What a later launch asks the running Oculi to do.
pub enum Request {
    Capture,
    Pin(PathBuf),
}

/// Hand every later launch's request to `handle`.
pub fn serve(listener: UnixListener, handle: impl Fn(Request) + Send + 'static) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut message = String::new();
            let _ = stream.read_to_string(&mut message);
            if message == "capture" {
                handle(Request::Capture);
            } else if let Some(file) = message.strip_prefix("pin:") {
                handle(Request::Pin(PathBuf::from(file)));
            }
        }
    });
}
