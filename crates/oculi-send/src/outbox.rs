//! The queue: one PNG and one JSON file for each capture that waits.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

use sha2::{Digest, Sha256};

use oculi_core::source::Seen;

use crate::{Connection, Intent, Item, Source, Verdict, wire};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Ready,
    /// Nobody answers. Tried again by itself.
    Offline,
    /// Waits for the user to connect again.
    Refused,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    pub waiting: usize,
    /// Not taken by the destination, kept for the user.
    pub set_aside: usize,
}

#[derive(Default)]
struct Shared {
    status: Status,
    /// Something changed: look at the queue now.
    nudged: bool,
}

type Connect = dyn Fn() -> Option<Connection> + Send + Sync;

#[derive(Clone)]
pub struct Outbox {
    folder: PathBuf,
    shared: Arc<(Mutex<Shared>, Condvar)>,
}

const WAITING: &str = "json";
const SET_ASIDE: &str = "refused";

impl Outbox {
    /// Opens the queue in `folder` and starts sending. `connection` is asked
    /// before each round, `changed` is told when the status changes.
    pub fn open(
        folder: &Path,
        connection: impl Fn() -> Option<Connection> + Send + Sync + 'static,
        changed: impl Fn(Status) + Send + 'static,
    ) -> std::io::Result<Self> {
        fs::create_dir_all(folder)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
        let outbox = Self { folder: folder.to_path_buf(), shared: Arc::default() };
        outbox.count();
        let worker = outbox.clone();
        std::thread::Builder::new()
            .name("send captures".into())
            .spawn(move || worker.work(&connection, &changed))?;
        Ok(outbox)
    }

    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }

    /// Puts a capture in the queue. Once this returns it is on disk.
    pub fn add(
        &self,
        png: &[u8],
        captured_at: String,
        intent: Intent,
        seen: Option<Seen>,
    ) -> std::io::Result<()> {
        let key = format!("oculi-{}", uuid::Uuid::new_v4());
        let mut seen = seen.unwrap_or_default();
        let clip = |s: Option<String>, n: usize| {
            s.map(|s| s.chars().take(n).collect::<String>()).filter(|s| !s.is_empty())
        };
        // Cerebri's limits: a name is cut, an address too long is left out.
        seen.application = clip(seen.application, 200);
        seen.window_title = clip(seen.window_title, 1000);
        let fits = |s: &Option<String>| s.as_ref().is_some_and(|s| s.chars().count() <= 8000);
        if !fits(&seen.url) {
            (seen.url, seen.observed_by.url) = (None, None);
        }
        if !fits(&seen.document) {
            (seen.document, seen.page) = (None, None);
            (seen.observed_by.document, seen.observed_by.page) = (None, None);
        }
        let item = Item {
            schema_version: 1,
            kind: "image".into(),
            source: Source {
                client: "oculi".into(),
                captured_at: captured_at.clone(),
                intent,
                seen,
            },
            sha256: Sha256::digest(png).iter().map(|b| format!("{b:02x}")).collect(),
            idempotency_key: key.clone(),
        };
        // Named by the clock so that the oldest goes first.
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_micros());
        let base = self.folder.join(format!("{now:020}-{key}"));
        write(&base.with_extension("png"), png)?;
        // The queue is read from the JSON files, so this one comes last and whole.
        let part = base.with_extension("part");
        write(&part, &serde_json::to_vec(&item).map_err(std::io::Error::other)?)?;
        fs::rename(&part, base.with_extension(WAITING))?;
        self.count();
        self.nudge();
        Ok(())
    }

    /// Try now, including what was set aside.
    pub fn retry(&self) {
        for file in self.files(SET_ASIDE) {
            let _ = fs::rename(&file, file.with_extension(WAITING));
        }
        self.count();
        self.nudge();
    }

    /// Copies the images that wait into `folder`. The queue keeps them.
    pub fn export(&self, folder: &Path) -> std::io::Result<usize> {
        let files = [self.files(WAITING), self.files(SET_ASIDE)].concat();
        for file in &files {
            let item: Option<Item> =
                fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok());
            let at = item.map_or_else(|| "capture".into(), |i| i.source.captured_at);
            let at: String = at.chars().take(19).collect();
            let name = at.replace('T', " ").replace(':', "-");
            let mut to = folder.join(format!("{name}.png"));
            let mut n = 2;
            while to.exists() {
                to = folder.join(format!("{name} {n}.png"));
                n += 1;
            }
            fs::copy(file.with_extension("png"), to)?;
        }
        Ok(files.len())
    }

    /// Throws away everything that waits. The user asked.
    pub fn discard(&self) {
        for file in [self.files(WAITING), self.files(SET_ASIDE)].concat() {
            remove(&file);
        }
        self.count();
        self.nudge();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn nudge(&self) {
        self.lock().nudged = true;
        self.shared.1.notify_all();
    }

    fn files(&self, extension: &str) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == extension))
            .collect();
        files.sort();
        files
    }

    fn count(&self) {
        let (waiting, set_aside) = (self.files(WAITING).len(), self.files(SET_ASIDE).len());
        let mut shared = self.lock();
        shared.status.waiting = waiting;
        shared.status.set_aside = set_aside;
    }

    fn work(&self, connection: &Connect, changed: &dyn Fn(Status)) {
        let mut told = Status::default();
        let mut failures = 0_u32;
        loop {
            self.lock().nudged = false;
            let state = self.round(connection);
            failures = if state == State::Offline { failures + 1 } else { 0 };
            self.count();
            self.lock().status.state = state.clone();
            let status = self.status();
            if status != told {
                changed(status.clone());
                told = status;
            }
            // 5 s, 10 s, 20 s … five minutes. A new capture tries at once.
            let pause = match state {
                State::Offline => Duration::from_secs((5 << (failures - 1).min(6)).min(300)),
                _ => Duration::from_secs(300),
            };
            let shared = self.lock();
            drop(
                self.shared
                    .1
                    .wait_timeout_while(shared, pause, |s| !s.nudged)
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }

    fn round(&self, connection: &Connect) -> State {
        for file in self.files(WAITING) {
            let Some(to) = connection() else { return State::Ready };
            let verdict = match (fs::read(&file), fs::read(file.with_extension("png"))) {
                (Ok(item), Ok(png)) => wire::send(&to, &item, &png),
                // Discarded in the meantime, or gone.
                (Err(_), _) => continue,
                (_, Err(error)) => Verdict::Never(error.to_string()),
            };
            match verdict {
                Verdict::Saved => {
                    remove(&file);
                    tracing::info!("capture sent");
                }
                Verdict::Later(why) => {
                    tracing::info!(why, "destination not available, the capture waits");
                    return State::Offline;
                }
                Verdict::Refused => return State::Refused,
                Verdict::Never(why) => {
                    tracing::warn!(why, "capture refused, set aside");
                    let _ = fs::rename(&file, file.with_extension(SET_ASIDE));
                }
            }
        }
        State::Ready
    }
}

/// The JSON first: without it the PNG is not in the queue.
fn remove(file: &Path) {
    let _ = fs::remove_file(file);
    let _ = fs::remove_file(file.with_extension("png"));
}

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}
