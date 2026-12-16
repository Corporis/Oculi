//! The command line, a subset of eSearch's: capture without the overlay.
//!
//! `oculi --save --clipboard` puts the whole screen on the clipboard;
//! `oculi --save --path <dir> [--delay <ms>]` writes it as a PNG;
//! `oculi --pin <file>` pins an image.

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "oculi", version, about = "Screen capture with offline OCR and pins")]
pub struct Args {
    /// Capture the whole screen without the overlay.
    #[arg(short = 's', long)]
    pub save: bool,
    /// With --save: put the capture on the clipboard.
    #[arg(short = 'c', long, requires = "save")]
    pub clipboard: bool,
    /// With --save: the folder to write the PNG into.
    #[arg(short = 'p', long, requires = "save")]
    pub path: Option<PathBuf>,
    /// Wait this many milliseconds before capturing.
    #[arg(short = 'd', long, default_value_t = 0)]
    pub delay: u64,
    /// Open the overlay once at launch.
    #[arg(long)]
    pub capture: bool,
    /// Pin an image file (in the running Oculi).
    #[arg(long, value_name = "FILE")]
    pub pin: Option<PathBuf>,
}

impl Args {
    /// Whether this run captures and exits instead of staying in the menu bar.
    pub fn headless(&self) -> bool {
        self.save
    }
}
