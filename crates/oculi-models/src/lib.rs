//! The models plugins name ([`oculi_plugin::Model`]): fetched when the
//! person asks, checked against their SHA-256, and deleted when asked.
//!
//! Files arrive in a temporary folder beside the model's; the model's appears
//! only when every file has passed, so a model that is there is whole.

use std::{
    fs, io,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::Duration,
};

use oculi_plugin::{Model, ModelFile, Models};
use sha2::{Digest, Sha256};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Bytes a second; a source slower than this is given up for the next.
const SLOWEST: u64 = 50_000;
/// How an unfinished download's folder starts.
const PART: &str = ".part-";
const CHUNK: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cancelled")]
    Cancelled,
    #[error("{file}: no source could be reached ({last})")]
    Unreachable { file: &'static str, last: String },
    #[error("{0}: the download is not the expected file")]
    Damaged(&'static str),
    #[error("cannot write the model: {0}")]
    Disk(#[from] io::Error),
}

/// How a download is going, and the way to stop it.
#[derive(Debug, Default)]
pub struct Progress {
    got: AtomicU64,
    cancelled: AtomicBool,
}

impl Progress {
    pub fn bytes(&self) -> u64 {
        self.got.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

/// Fetch `model` into `models`. Blocks; run it off the main thread.
pub fn download(models: &Models, model: &Model, progress: &Progress) -> Result<PathBuf, Error> {
    if let Some(dir) = models.installed(model) {
        return Ok(dir);
    }
    fs::create_dir_all(models.root())?;
    // Removed when dropped, unless it is renamed into place first.
    let part = tempfile::Builder::new().prefix(PART).tempdir_in(models.root())?;
    let agent = agent();
    model.files.iter().try_for_each(|file| fetch(&agent, file, part.path(), progress))?;
    let dir = models.root().join(model.id);
    remove_dir(&dir)?;
    fs::rename(part.path(), &dir)?;
    Ok(dir)
}

/// Remove what a crash left of earlier downloads. Only when none is going.
pub fn tidy(models: &Models) -> io::Result<()> {
    let entries = match fs::read_dir(models.root()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(PART) {
            remove_dir(&entry.path())?;
        }
    }
    Ok(())
}

pub fn delete(models: &Models, model: &Model) -> Result<(), Error> {
    Ok(remove_dir(&models.root().join(model.id))?)
}

fn remove_dir(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn agent() -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder().tls_config(tls).timeout_connect(Some(CONNECT_TIMEOUT)).build().into()
}

/// One file, from the first source that serves it whole.
fn fetch(agent: &Agent, file: &ModelFile, part: &Path, progress: &Progress) -> Result<(), Error> {
    let before = progress.bytes();
    let mut last = Error::Unreachable { file: file.name, last: "no source".into() };
    for url in file.urls {
        progress.got.store(before, Ordering::Relaxed);
        match fetch_from(agent, url, file, part, progress) {
            Err(error @ (Error::Unreachable { .. } | Error::Damaged(_))) => {
                tracing::warn!(%error, url, "trying the next source");
                last = error;
            }
            result => return result,
        }
    }
    Err(last)
}

fn fetch_from(
    agent: &Agent,
    url: &str,
    file: &ModelFile,
    part: &Path,
    progress: &Progress,
) -> Result<(), Error> {
    let unreachable = |error: &dyn std::fmt::Display| Error::Unreachable {
        file: file.name,
        last: error.to_string(),
    };
    let patience = CONNECT_TIMEOUT + Duration::from_secs(file.bytes / SLOWEST);
    let request = agent.get(url).config().timeout_global(Some(patience)).build();
    let mut body = request.call().map_err(|e| unreachable(&e))?.into_body();
    // One byte over is enough to know it is another file.
    let mut body = body.as_reader().take(file.bytes + 1);
    let mut out = fs::File::create(part.join(file.name))?;
    let mut hash = Sha256::new();
    let mut length = 0;
    let mut chunk = vec![0; CHUNK];
    loop {
        if progress.cancelled.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = body.read(&mut chunk).map_err(|e| unreachable(&e))?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
        out.write_all(&chunk[..n])?;
        length += n as u64;
        progress.got.fetch_add(n as u64, Ordering::Relaxed);
    }
    out.sync_all()?;
    let sha256: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if length == file.bytes && sha256 == file.sha256 {
        Ok(())
    } else {
        Err(Error::Damaged(file.name))
    }
}

#[cfg(test)]
mod tests {
    use std::{io::BufRead, net::TcpListener};

    use super::*;

    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    /// Serves `body` to every request, and says where.
    fn serve(body: &'static str) -> &'static str {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = io::BufReader::new(stream.try_clone().unwrap()).lines();
                while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                );
            }
        });
        url.leak()
    }

    /// A port nothing listens on.
    fn nowhere() -> &'static str {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/file", listener.local_addr().unwrap()).leak()
    }

    fn model(urls: Vec<&'static str>) -> Model {
        let file = ModelFile { name: "a", bytes: 5, sha256: HELLO, urls: urls.leak() };
        Model { id: "m", label: "M", note: "", files: vec![file].leak() }
    }

    fn empty(models: &Models) -> bool {
        fs::read_dir(models.root()).unwrap().next().is_none()
    }

    #[test]
    fn a_model_arrives_whole_and_can_be_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (models, m) = (Models::new(dir.path()), model(vec![serve("hello")]));
        let progress = Progress::default();
        let home = download(&models, &m, &progress).unwrap();
        assert_eq!(fs::read_to_string(home.join("a")).unwrap(), "hello");
        assert_eq!(progress.bytes(), 5);
        assert_eq!(models.installed(&m), Some(home));
        delete(&models, &m).unwrap();
        assert!(empty(&models));
        delete(&models, &m).unwrap();
    }

    #[test]
    fn the_next_source_is_tried_when_one_is_down_or_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let m = model(vec![nowhere(), serve("jello"), serve("hello")]);
        let progress = Progress::default();
        download(&Models::new(dir.path()), &m, &progress).unwrap();
        assert_eq!(progress.bytes(), 5, "a failed source's bytes are not counted");
    }

    #[test]
    fn a_wrong_file_is_refused_and_leaves_nothing() {
        for body in ["jello", "hell", "hello and more"] {
            let dir = tempfile::tempdir().unwrap();
            let models = Models::new(dir.path());
            let error =
                download(&models, &model(vec![serve(body)]), &Progress::default()).unwrap_err();
            assert!(matches!(error, Error::Damaged("a")), "{body}: {error}");
            assert!(empty(&models));
        }
    }

    #[test]
    fn what_a_crash_left_is_removed_and_models_stay() {
        let dir = tempfile::tempdir().unwrap();
        let models = Models::new(dir.path().join("Models"));
        tidy(&models).unwrap();
        fs::create_dir_all(models.root().join(".part-x")).unwrap();
        fs::create_dir_all(models.root().join("m")).unwrap();
        tidy(&models).unwrap();
        let left: Vec<_> =
            fs::read_dir(models.root()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["m"]);
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let models = Models::new(dir.path());
        let progress = Progress::default();
        progress.cancel();
        let error = download(&models, &model(vec![serve("hello")]), &progress).unwrap_err();
        assert!(matches!(error, Error::Cancelled), "{error}");
        assert!(empty(&models));
    }
}
