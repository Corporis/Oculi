//! A stand-in for the app, for tests: one action, one model, no network.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{App, Task};
use image::RgbaImage;
use oculi_plugin::{Action, Model, Output};

use crate::host::{Host, ModelState, PluginAction};

pub static MODEL: Model = Model { id: "m", label: "Better", note: "", files: &[] };
pub static READ: Action = Action {
    id: "ocr",
    label: "Read",
    icon: include_bytes!("../icons/plugins.svg"),
    shortcut: Some("o"),
    model: Some(&MODEL),
};

pub struct Stand {
    pub actions: Vec<PluginAction>,
    pub runs: Cell<usize>,
    /// What a run answers; `None` never answers.
    pub answer: RefCell<Option<Result<Output, String>>>,
    pub model: RefCell<ModelState>,
}

impl Host for Stand {
    fn actions(&self) -> Vec<PluginAction> {
        self.actions.clone()
    }
    fn run(&self, _: PluginAction, _: RgbaImage, cx: &mut App) -> Task<Result<Output, String>> {
        self.runs.set(self.runs.get() + 1);
        match self.answer.borrow().clone() {
            Some(answer) => Task::ready(answer),
            None => cx.spawn(async |_| std::future::pending().await),
        }
    }
    fn preparing(&self) -> bool {
        false
    }
    fn model(&self, _: &'static Model) -> ModelState {
        self.model.borrow().clone()
    }
    fn download(&self, _: &'static Model, _: &mut App) {
        self.model.replace(ModelState::Downloading(0));
    }
    fn cancel(&self, _: &'static Model) {
        self.model.replace(ModelState::Absent);
    }
    fn delete(&self, _: &'static Model) {
        self.model.replace(ModelState::Absent);
    }
}

impl Default for Stand {
    fn default() -> Self {
        Self {
            actions: vec![PluginAction { plugin: "p", action: &READ }],
            runs: Cell::new(0),
            answer: RefCell::new(None),
            model: RefCell::new(ModelState::Absent),
        }
    }
}

pub fn app(answer: Option<Result<Output, String>>) -> Rc<Stand> {
    Rc::new(Stand { answer: RefCell::new(answer), ..Stand::default() })
}
