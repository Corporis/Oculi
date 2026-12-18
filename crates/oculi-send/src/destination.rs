//! Where captures go, if anywhere: the address and choices in a file, the
//! token in the Keychain.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::wire::agent;

#[derive(Clone, PartialEq, Eq)]
pub struct Connection {
    /// Without a slash at the end.
    pub address: String,
    pub token: String,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Connection({}, token hidden)", self.address)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub address: String,
    /// Send every finished capture. On once connected.
    #[serde(default = "yes")]
    pub automatic: bool,
    /// The old "Include App and Window Names". Oculi now keeps one choice of
    /// its own for every source; this is read once to carry it over.
    #[serde(default)]
    pub window_names: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConnectError {
    #[error(
        "The clipboard holds no connection. In Cerebri, open Settings and press Copy Connection."
    )]
    NotAConnection,
    #[error(
        "This address is not on this Mac and not encrypted (https), so captures cannot be sent to it."
    )]
    NotSafe,
    #[error("Nothing answers at this address. Check that Cerebri is running.")]
    Unreachable,
    #[error("This address does not support the API version Oculi uses.")]
    WrongService,
    #[error("The token is wrong or revoked. Create a new one in Cerebri.")]
    Token,
    #[error("Could not save the connection: {0}")]
    Keep(String),
}

impl Connection {
    /// Reads `http://127.0.0.1:4690#token=…`, as a destination's settings
    /// give it to copy.
    pub fn parse(text: &str) -> Result<Self, ConnectError> {
        let (address, token) =
            text.trim().split_once("#token=").ok_or(ConnectError::NotAConnection)?;
        let address = address.trim_end_matches('/').to_string();
        let clean = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_whitespace());
        if !clean(&address) || !clean(token) || !token.is_ascii() {
            return Err(ConnectError::NotAConnection);
        }
        let uri: ureq::http::Uri = address.parse().map_err(|_| ConnectError::NotAConnection)?;
        let host = uri.host().ok_or(ConnectError::NotAConnection)?;
        match uri.scheme_str() {
            Some("https") => {}
            Some("http") if matches!(host, "127.0.0.1" | "localhost" | "[::1]") => {}
            Some("http") => return Err(ConnectError::NotSafe),
            _ => return Err(ConnectError::NotAConnection),
        }
        if uri.authority().is_some_and(|a| a.as_str().contains('@')) {
            return Err(ConnectError::NotAConnection);
        }
        Ok(Self { address, token: token.to_string() })
    }

    /// Is the service there, does it speak version 1, does it take the token?
    pub fn check(&self) -> Result<(), ConnectError> {
        #[derive(Deserialize)]
        struct Health {
            api_versions: Vec<u32>,
        }
        let agent = agent(&self.address);
        let mut answer = agent
            .get(format!("{}/api/v1/health", self.address))
            .call()
            .map_err(|_| ConnectError::Unreachable)?;
        let text = answer.body_mut().read_to_string().map_err(|_| ConnectError::Unreachable)?;
        let health: Health = serde_json::from_str(&text).map_err(|_| ConnectError::WrongService)?;
        if !health.api_versions.contains(&1) {
            return Err(ConnectError::WrongService);
        }
        // A token that may only add items can still ask about one. There is
        // none with this name, so a good token gets 404 and a bad one 401.
        let answer = agent
            .get(format!("{}/api/v1/items/oculi-connection-check/status", self.address))
            .header("Authorization", format!("Bearer {}", self.token))
            .call()
            .map_err(|_| ConnectError::Unreachable)?;
        match answer.status().as_u16() {
            401 | 403 => Err(ConnectError::Token),
            _ => Ok(()),
        }
    }
}

/// Keeps the one connection.
pub struct Store {
    file: PathBuf,
}

impl Store {
    pub fn new(folder: &Path) -> Self {
        Self { file: folder.join("destination.json") }
    }

    /// `None` until the user connects something: Oculi then only captures.
    pub fn settings(&self) -> Option<Settings> {
        serde_json::from_slice(&std::fs::read(&self.file).ok()?)
            .inspect_err(|error| tracing::error!(%error, "cannot read the destination"))
            .ok()
    }

    pub fn keep(&self, settings: &Settings) -> Result<(), ConnectError> {
        let failed = |e: std::io::Error| ConnectError::Keep(e.to_string());
        let next = self.file.with_extension("json.new");
        let bytes = serde_json::to_vec_pretty(settings).expect("plain data");
        std::fs::write(&next, bytes).map_err(failed)?;
        std::fs::rename(&next, &self.file).map_err(failed)
    }

    pub fn connect(&self, to: &Connection) -> Result<Settings, ConnectError> {
        to.check()?;
        keychain::keep(&to.token).map_err(ConnectError::Keep)?;
        let before = self.settings();
        let settings = Settings {
            address: to.address.clone(),
            automatic: before.as_ref().is_none_or(|s| s.automatic),
            window_names: before.is_some_and(|s| s.window_names),
        };
        self.keep(&settings)?;
        Ok(settings)
    }

    pub fn connection(&self) -> Option<Connection> {
        Some(Connection { address: self.settings()?.address, token: keychain::read()? })
    }

    pub fn disconnect(&self) {
        let _ = std::fs::remove_file(&self.file);
        keychain::forget();
    }
}

#[cfg(target_os = "macos")]
mod keychain {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    const SERVICE: &str = "dev.corporis.oculi";
    const ACCOUNT: &str = "destination";

    pub fn keep(token: &str) -> Result<(), String> {
        set_generic_password(SERVICE, ACCOUNT, token.as_bytes()).map_err(|e| e.to_string())
    }

    pub fn read() -> Option<String> {
        get_generic_password(SERVICE, ACCOUNT)
            .inspect_err(|error| tracing::warn!(%error, "no token in the Keychain"))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
    }

    pub fn forget() {
        let _ = delete_generic_password(SERVICE, ACCOUNT);
    }
}

#[cfg(not(target_os = "macos"))]
mod keychain {
    pub fn keep(_: &str) -> Result<(), String> {
        Err("there is no place for secrets on this system yet".into())
    }
    pub fn read() -> Option<String> {
        None
    }
    pub fn forget() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_destination_gives_to_copy() {
        let c = Connection::parse(" http://127.0.0.1:4690/#token=cerebri_abc \n").unwrap();
        assert_eq!(
            (c.address.as_str(), c.token.as_str()),
            ("http://127.0.0.1:4690", "cerebri_abc")
        );
        assert!(!format!("{c:?}").contains("abc"));
        assert!(Connection::parse("https://home.example/cerebri#token=x").is_ok());
    }

    #[test]
    fn refuses_addresses_that_would_leak_the_capture() {
        let error = |s: &str| Connection::parse(s).unwrap_err();
        assert_eq!(error("http://example.com#token=x"), ConnectError::NotSafe);
        assert_eq!(error("http://127.0.0.1.example.com#token=x"), ConnectError::NotSafe);
        for s in [
            "",
            "hello",
            "ftp://127.0.0.1#token=x",
            "http://127.0.0.1#token=",
            "https://a@b.example#token=x",
            "http://127.0.0.1#token=a b",
        ] {
            assert_eq!(error(s), ConnectError::NotAConnection, "{s}");
        }
    }
}
