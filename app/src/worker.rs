//! A plugin runs in a process of its own: this same program, started with
//! `--run-plugin`. Models keep hundreds of megabytes that their engine never
//! gives back, and a crash in one must not take Oculi with it.
//!
//! The pixels go in on stdin (width and height as little-endian `u32`, then
//! RGBA); `Result<Output, String>` comes back on stdout as JSON.

use std::{
    io::{Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

use image::RgbaImage;
use oculi_plugin::{Models, Output, Plugin};

const BROKEN: &str = "Reading stopped unexpectedly. Try again";

/// The process, killed when dropped.
pub struct Worker(Child);

impl Drop for Worker {
    fn drop(&mut self) {
        // It has usually ended by itself, and then there is nothing to kill.
        let _ = self.0.kill();
        if let Err(error) = self.0.wait() {
            tracing::warn!(%error, "cannot reap a plugin's process");
        }
    }
}

/// Let the plugins prepare, in a process of their own. Blocks until done.
pub fn start_warming() -> std::io::Result<()> {
    let status = Command::new(std::env::current_exe()?).arg("--warm-plugins").status()?;
    if status.success() { Ok(()) } else { Err(std::io::Error::other(status.to_string())) }
}

/// `--warm-plugins`: the other end.
pub fn warm(plugins: &[Box<dyn Plugin>]) {
    for plugin in plugins {
        if let Err(error) = plugin.warm() {
            tracing::warn!(%error, plugin = plugin.id(), "a plugin could not prepare");
        }
    }
}

pub struct Pipes(ChildStdin, ChildStdout);

pub fn start(plugin: &str, action: &str) -> std::io::Result<(Worker, Pipes)> {
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--run-plugin", plugin, action])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let pipes = child.stdin.take().zip(child.stdout.take());
    let worker = Worker(child);
    let (input, output) = pipes.ok_or_else(|| std::io::Error::other("no pipes"))?;
    Ok((worker, Pipes(input, output)))
}

/// Send the pixels and wait for the answer. Blocks; ends early when the
/// [`Worker`] is dropped.
pub fn exchange(Pipes(mut input, mut output): Pipes, image: &RgbaImage) -> Result<Output, String> {
    let mut answer = Vec::new();
    let sent = send(&mut input, image);
    drop(input);
    let received = output.read_to_end(&mut answer);
    match (sent, received, serde_json::from_slice(&answer)) {
        (Ok(()), Ok(_), Ok(result)) => result,
        (sent, received, parsed) => {
            let parsed = parsed.err();
            tracing::error!(?sent, ?received, ?parsed, "a plugin's process broke off");
            Err(BROKEN.into())
        }
    }
}

/// `--run-plugin`: the other end.
pub fn serve(
    plugins: &[Box<dyn Plugin>],
    models: &Models,
    plugin: &str,
    action: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let image = receive(&mut std::io::stdin().lock())?;
    let result = match plugins.iter().find(|p| p.id() == plugin) {
        Some(p) => p.run(action, &image, models).map_err(|e| e.to_string()),
        None => Err(format!("no such plugin: {plugin}")),
    };
    Ok(serde_json::to_writer(std::io::stdout().lock(), &result)?)
}

fn send(to: &mut impl Write, image: &RgbaImage) -> std::io::Result<()> {
    to.write_all(&image.width().to_le_bytes())?;
    to.write_all(&image.height().to_le_bytes())?;
    to.write_all(image.as_raw())
}

fn receive(from: &mut impl Read) -> std::io::Result<RgbaImage> {
    let mut number = || {
        let mut bytes = [0; 4];
        from.read_exact(&mut bytes).map(|()| u32::from_le_bytes(bytes))
    };
    let (width, height) = (number()?, number()?);
    let mut pixels = Vec::new();
    from.read_to_end(&mut pixels)?;
    let wrong = || std::io::Error::new(std::io::ErrorKind::InvalidData, "not the whole image");
    if pixels.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(wrong());
    }
    RgbaImage::from_raw(width, height, pixels).ok_or_else(wrong)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_survives_the_pipe() {
        let image = RgbaImage::from_fn(7, 3, |x, y| image::Rgba([x as u8, y as u8, 9, 255]));
        let mut pipe = Vec::new();
        send(&mut pipe, &image).unwrap();
        assert_eq!(receive(&mut pipe.as_slice()).unwrap(), image);
        pipe.pop();
        assert!(receive(&mut pipe.as_slice()).is_err());
    }
}
