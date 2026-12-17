//! Oculi's side of its plugins: their actions, their models, their runs.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use gpui::{App, AppContext, Task};
use image::RgbaImage;
use oculi_models::{Error, Progress};
use oculi_plugin::{Model, Models, Output, Plugin};
use oculi_ui::{Host, ModelState, PluginAction};

use crate::{builtins, instance, worker};

pub fn models() -> Models {
    Models::new(models_dir())
}

fn models_dir() -> PathBuf {
    instance::support_dir().join("Models")
}

pub struct Plugins {
    plugins: Vec<Box<dyn Plugin>>,
    models: Models,
    /// By model id; the last download of each since Oculi started.
    downloads: RefCell<HashMap<&'static str, Arc<Download>>>,
    warming: Arc<AtomicBool>,
}

#[derive(Default)]
struct Download {
    progress: Progress,
    /// Set when it ends; an error is for the person.
    ended: OnceLock<Result<(), String>>,
}

impl Plugins {
    pub fn new() -> Self {
        let models = models();
        if let Err(error) = oculi_models::tidy(&models) {
            tracing::warn!(%error, "cannot remove unfinished downloads");
        }
        Self {
            plugins: builtins::plugins(),
            models,
            downloads: RefCell::default(),
            warming: Arc::default(),
        }
    }

    /// Have what the first run needs ready before the person asks.
    pub fn warm(&self, cx: &App) {
        let warming = self.warming.clone();
        warming.store(true, Ordering::Relaxed);
        cx.background_spawn(async move {
            let started = Instant::now();
            let result = worker::start_warming();
            warming.store(false, Ordering::Relaxed);
            match result {
                Ok(()) => tracing::info!(elapsed = ?started.elapsed(), "plugins ready"),
                Err(error) => tracing::warn!(%error, "plugins could not prepare"),
            }
        })
        .detach();
    }
}

impl Host for Plugins {
    fn actions(&self) -> Vec<PluginAction> {
        self.plugins
            .iter()
            .flat_map(|p| p.actions().iter().map(|action| PluginAction { plugin: p.id(), action }))
            .collect()
    }

    fn run(
        &self,
        PluginAction { plugin, action }: PluginAction,
        image: RgbaImage,
        cx: &mut App,
    ) -> Task<Result<Output, String>> {
        let (worker, pipes) = match worker::start(plugin, action.id) {
            Ok(started) => started,
            Err(error) => {
                tracing::error!(%error, plugin, "cannot start a plugin");
                return Task::ready(Err("Could not start reading".into()));
            }
        };
        let started = Instant::now();
        let answer = cx.background_spawn(async move { worker::exchange(pipes, &image) });
        cx.spawn(async move |_| {
            let _worker = worker;
            let answer = answer.await;
            tracing::info!(plugin, action = action.id, ok = answer.is_ok(), elapsed = ?started.elapsed(), "plugin ran");
            answer
        })
    }

    fn preparing(&self) -> bool {
        self.warming.load(Ordering::Relaxed)
    }

    fn model(&self, model: &'static Model) -> ModelState {
        if self.models.installed(model).is_some() {
            return ModelState::Installed;
        }
        match self.downloads.borrow().get(model.id).map(|d| (d.progress.bytes(), d.ended.get())) {
            None | Some((_, Some(Ok(())))) => ModelState::Absent,
            Some((got, None)) => ModelState::Downloading(got),
            Some((_, Some(Err(why)))) => ModelState::Failed(why.clone()),
        }
    }

    fn download(&self, model: &'static Model, cx: &mut App) {
        if matches!(self.model(model), ModelState::Installed | ModelState::Downloading(_)) {
            return;
        }
        let download = Arc::new(Download::default());
        self.downloads.borrow_mut().insert(model.id, download.clone());
        let models = self.models.clone();
        tracing::info!(model = model.id, bytes = model.bytes(), "downloading");
        cx.background_spawn(async move {
            let result = oculi_models::download(&models, model, &download.progress);
            match &result {
                Ok(path) => tracing::info!(path = %path.display(), "model ready"),
                Err(error) => tracing::warn!(%error, model = model.id, "no model"),
            }
            let _ = download.ended.set(result.map(|_| ()).map_err(|e| said(&e).into()));
        })
        .detach();
    }

    fn cancel(&self, model: &'static Model) {
        // Forgotten at once; the download itself ends at its next byte.
        if let Some(download) = self.downloads.borrow_mut().remove(model.id) {
            download.progress.cancel();
        }
    }

    fn delete(&self, model: &'static Model) {
        match oculi_models::delete(&self.models, model) {
            Ok(()) => tracing::info!(model = model.id, "model deleted"),
            Err(error) => tracing::error!(%error, model = model.id, "cannot delete the model"),
        }
    }
}

fn said(error: &Error) -> &'static str {
    match error {
        Error::Cancelled => "Download cancelled",
        Error::Unreachable { .. } => "Download failed. Check the network",
        Error::Damaged(_) => "The downloaded file is damaged",
        Error::Disk(_) => "Could not write to disk",
    }
}
