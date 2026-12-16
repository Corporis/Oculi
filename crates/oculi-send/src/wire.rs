//! The request and what its answers mean.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::Connection;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    /// A setting sent it.
    Automatic,
    /// The user chose to send this one.
    Explicit,
}

/// `NewItem`, the part Oculi uses.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub schema_version: u32,
    pub kind: String,
    pub source: Source,
    pub sha256: String,
    pub idempotency_key: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub client: String,
    /// RFC 3339 with the offset of the place it was taken.
    pub captured_at: String,
    pub intent: Intent,
    /// This and the next only when the user turned them on.
    pub application: Option<String>,
    pub window_title: Option<String>,
}

/// What to do with a capture after trying to send it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Saved,
    /// Nobody there, or not now. Everything waits.
    Later(String),
    /// The token is wrong or revoked. Everything waits for the user.
    Refused,
    /// This capture will never be taken. The others go on.
    Never(String),
}

pub(crate) fn agent(address: &str) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let mut config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        // A redirect would carry the token and the image somewhere unexpected.
        .max_redirects(0);
    if address.starts_with("http://") {
        // This machine is never behind a proxy.
        config = config.proxy(None);
    }
    config.build().into()
}

#[derive(Deserialize, Default)]
struct Failure {
    #[serde(default)]
    error: Detail,
}

#[derive(Deserialize, Default)]
struct Detail {
    #[serde(default)]
    message: String,
    #[serde(default)]
    retry: bool,
}

pub(crate) fn send(to: &Connection, item: &[u8], png: &[u8]) -> Verdict {
    let boundary = format!("oculi-{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(item.len() + png.len() + 400);
    let part = |body: &mut Vec<u8>, head: &str, data: &[u8]| {
        body.extend_from_slice(format!("--{boundary}\r\n{head}\r\n\r\n").as_bytes());
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    };
    part(
        &mut body,
        "Content-Disposition: form-data; name=\"item\"\r\nContent-Type: application/json",
        item,
    );
    part(
        &mut body,
        "Content-Disposition: form-data; name=\"file\"; filename=\"capture.png\"\r\nContent-Type: image/png",
        png,
    );
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let answer = agent(&to.address)
        .post(format!("{}/api/v1/items", to.address))
        .header("Authorization", format!("Bearer {}", to.token))
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..]);
    let mut answer = match answer {
        Ok(answer) => answer,
        Err(error) => return Verdict::Later(error.to_string()),
    };
    let status = answer.status().as_u16();
    if matches!(status, 200 | 201) {
        return Verdict::Saved;
    }
    let text = answer.body_mut().read_to_string().unwrap_or_default();
    let detail = serde_json::from_str::<Failure>(&text).unwrap_or_default().error;
    let message =
        if detail.message.is_empty() { format!("status {status}") } else { detail.message };
    match status {
        401 | 403 => Verdict::Refused,
        // The server says this very request cannot work.
        400 | 409 | 413 | 415 | 422 if !detail.retry => Verdict::Never(message),
        _ => Verdict::Later(message),
    }
}
