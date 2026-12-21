//! The contract between Oculi and its plugins.
//!
//! A plugin adds actions to the capture's tool bar. An action is given the
//! selected pixels and returns an [`Output`], which Oculi draws: a plugin
//! links no UI toolkit. Oculi runs each action in a process of its own, so a
//! plugin may load a large model and need not free it.
//!
//! Models are never bundled. A plugin names the files it can use
//! ([`Model`]); Oculi downloads them when the person asks, and says where
//! they are ([`Models`]).

mod text;

use std::path::{Path, PathBuf};

pub use image::{self, RgbaImage};
use serde::{Deserialize, Serialize};
pub use text::{Line, Text};

/// A button on the capture's tool bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    /// Unique across built-in buttons and plugin actions.
    pub id: &'static str,
    pub label: &'static str,
    /// Monochrome SVG for the capture toolbar.
    pub icon: &'static [u8],
    /// Optional capture-only binding, for example "o" or "cmd-shift-j".
    /// Built-in shortcuts and text editing take precedence.
    pub shortcut: Option<&'static str>,
    /// The model that makes this action better, or that it needs.
    pub model: Option<&'static Model>,
}

/// Files a plugin can use once the person has downloaded them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    /// Also the folder it is kept in, so `[a-z0-9.-]` only.
    pub id: &'static str,
    pub label: &'static str,
    /// Why to download it, for the person.
    pub note: &'static str,
    pub files: &'static [ModelFile],
}

impl Model {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    pub name: &'static str,
    pub bytes: u64,
    /// Lower-case hexadecimal.
    pub sha256: &'static str,
    /// Where it is served, tried in order. Any of them may be unreachable.
    pub urls: &'static [&'static str],
}

/// The models on this machine.
#[derive(Clone, Debug)]
pub struct Models {
    root: PathBuf,
}

impl Models {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The model's folder, when every file is there at its full length. The
    /// contents were checked when they were downloaded.
    pub fn installed(&self, model: &Model) -> Option<PathBuf> {
        let dir = self.root.join(model.id);
        model
            .files
            .iter()
            .all(|f| dir.join(f.name).metadata().is_ok_and(|m| m.len() == f.bytes))
            .then_some(dir)
    }
}

/// What an action made of the pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Output {
    Text(Text),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no such action: {0}")]
    UnknownAction(String),
    #[error("{0}")]
    Failed(String),
}

pub trait Plugin: Send + Sync {
    /// Unique among plugins.
    fn id(&self) -> &'static str;
    fn actions(&self) -> &'static [Action];
    /// Runs off the main thread, in a process that ends after it.
    fn run(&self, action: &str, image: &RgbaImage, models: &Models) -> Result<Output, Error>;
    /// Do now, in the background, what the first run would keep the person
    /// waiting for. Called each time Oculi starts; runs as [`Plugin::run`]
    /// does.
    fn warm(&self) -> Result<(), Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: Model = Model {
        id: "m",
        label: "M",
        note: "",
        files: &[
            ModelFile { name: "a", bytes: 2, sha256: "", urls: &[] },
            ModelFile { name: "b", bytes: 3, sha256: "", urls: &[] },
        ],
    };

    #[test]
    fn a_model_is_installed_when_every_file_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let models = Models::new(dir.path());
        assert_eq!(models.installed(&MODEL), None);
        let home = dir.path().join("m");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("a"), "12").unwrap();
        std::fs::write(home.join("b"), "12").unwrap();
        assert_eq!(models.installed(&MODEL), None, "b is short");
        std::fs::write(home.join("b"), "123").unwrap();
        assert_eq!(models.installed(&MODEL), Some(home));
        assert_eq!(MODEL.bytes(), 5);
    }
}
