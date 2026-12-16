//! One Oculi at a time. A second launch asks the first to capture and exits,
//! so a launcher binding `oculi --capture` behaves like ⌥C.

use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
};

fn socket() -> PathBuf {
    let dir = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Library/Application Support/Oculi");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("oculi.sock")
}

/// `Some(listener)` when this is the only Oculi; `None` after handing the
/// request to the one already running.
pub fn claim(capture: bool) -> std::io::Result<Option<UnixListener>> {
    let path = socket();
    if let Ok(mut other) = UnixStream::connect(&path) {
        other.write_all(if capture { b"capture" } else { b"hello" })?;
        return Ok(None);
    }
    // Nobody answered: a stale socket from a crash.
    let _ = std::fs::remove_file(&path);
    UnixListener::bind(&path).map(Some)
}

/// Call `capture` for every later launch that asked for one.
pub fn serve(listener: UnixListener, capture: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = String::new();
            let _ = stream.read_to_string(&mut request);
            if request == "capture" {
                capture();
            }
        }
    });
}
