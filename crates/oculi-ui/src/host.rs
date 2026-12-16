//! What the overlay asks the app for about plugins.

use gpui::{App, Task};
use image::RgbaImage;
use oculi_plugin::{Action, Model, Output};

/// An action and the plugin it belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PluginAction {
    pub plugin: &'static str,
    pub action: &'static Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelState {
    Absent,
    /// Bytes so far.
    Downloading(u64),
    /// Why, for the person.
    Failed(String),
    Installed,
}

pub trait Host {
    fn actions(&self) -> Vec<PluginAction>;
    /// Run an action on `image`. Dropping the task stops it. An error is
    /// shown to the person as it is.
    fn run(
        &self,
        action: PluginAction,
        image: RgbaImage,
        cx: &mut App,
    ) -> Task<Result<Output, String>>;

    /// Whether plugins are still getting ready since Oculi started, so a run
    /// may take up to a minute.
    fn preparing(&self) -> bool;

    fn model(&self, model: &'static Model) -> ModelState;
    /// Start fetching; it goes on when the overlay closes.
    fn download(&self, model: &'static Model, cx: &mut App);
    fn cancel(&self, model: &'static Model);
    fn delete(&self, model: &'static Model);
}
