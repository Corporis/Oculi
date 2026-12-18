//! The queue against a small server that answers with the published samples.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use oculi_core::source::{self, How, ObservedBy};
use oculi_send::{ConnectError, Connection, Intent, Item, Outbox, State, Status};

const SAVED: &str = include_str!("fixtures/saved.json");
const AGAIN: &str = include_str!("fixtures/saved-again.json");
const REUSED: &str = include_str!("fixtures/error-key-reused.json");
const TOKEN: &str = include_str!("fixtures/error-token.json");
const HEALTH: &str = include_str!("fixtures/health.json");
const AT: &str = "2026-12-16T21:30:05+08:00";

type Seen = Arc<Mutex<Vec<String>>>;

/// Answers each request with the next of `answers`, then with the last one.
fn serve(listener: TcpListener, answers: Vec<(u16, &'static str)>) -> Seen {
    let seen = Seen::default();
    let log = seen.clone();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().flatten().enumerate() {
            let request = read(&stream);
            log.lock().unwrap().push(request);
            let (status, body) = answers[n.min(answers.len() - 1)];
            let _ = write!(
                &stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    seen
}

fn read(mut stream: &TcpStream) -> String {
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let text = String::from_utf8_lossy(&bytes).to_string();
        if let Some((head, _)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|l| l.to_lowercase().strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0);
            if bytes.len() >= head.len() + 4 + length {
                return text;
            }
        }
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => bytes.extend_from_slice(&chunk[..n]),
            _ => return text,
        }
    }
}

fn to(listener: &TcpListener) -> Connection {
    Connection {
        address: format!("http://{}", listener.local_addr().unwrap()),
        token: "secret".into(),
    }
}

fn until(outbox: &Outbox, expected: Status) {
    let start = Instant::now();
    while outbox.status() != expected {
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", outbox.status());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn status(state: State, waiting: usize, set_aside: usize) -> Status {
    Status { state, waiting, set_aside }
}

fn item(request: &str) -> Item {
    let json = request.split("\r\n\r\n").nth(2).unwrap().split("\r\n--").next().unwrap();
    serde_json::from_str(json).unwrap()
}

#[test]
fn a_capture_waits_for_the_destination_and_arrives_once() {
    let folder = tempfile::tempdir().unwrap();
    // A port nobody listens on.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let (connection, address) = (to(&listener), listener.local_addr().unwrap());
    drop(listener);
    let outbox = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    outbox.add(b"first", AT.into(), Intent::Automatic, None).unwrap();
    outbox.add(b"second", AT.into(), Intent::Explicit, None).unwrap();
    until(&outbox, status(State::Offline, 2, 0));

    let seen = serve(TcpListener::bind(address).unwrap(), vec![(201, SAVED), (200, AGAIN)]);
    outbox.retry();
    until(&outbox, status(State::Ready, 0, 0));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].contains("\r\nfirst\r\n") && seen[1].contains("\r\nsecond\r\n"));
    assert!(seen[0].to_lowercase().contains("authorization: bearer secret"));
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn the_request_has_the_published_shape() {
    let folder = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let connection = to(&listener);
    let seen = serve(listener, vec![(201, SAVED)]);
    let outbox = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    let window = Some(source::Seen {
        application: Some("Safari".to_string()),
        window_title: Some("标题".repeat(800)),
        url: Some("https://example.org/paper".into()),
        document: Some(format!("file:///{}", "a".repeat(8000))),
        page: Some(3),
        observed_by: ObservedBy {
            url: Some(How::AppScript),
            document: Some(How::AppScript),
            page: Some(How::AppScript),
            ..ObservedBy::default()
        },
    });
    outbox.add(b"test", AT.into(), Intent::Explicit, None).unwrap();
    until(&outbox, status(State::Ready, 0, 0));
    outbox.add(b"test", AT.into(), Intent::Explicit, window).unwrap();
    until(&outbox, status(State::Ready, 0, 0));

    let seen = seen.lock().unwrap();
    let sample: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/new-capture.json")).unwrap();
    let sent = serde_json::to_value(item(&seen[0])).unwrap();
    // The sample's image is the same four bytes.
    for key in ["schema_version", "kind", "sha256"] {
        assert_eq!(sent[key], sample[key], "{key}");
    }
    for key in ["client", "captured_at", "intent", "application", "window_title"] {
        assert_eq!(sent["source"][key], sample["source"][key], "{key}");
    }
    assert_ne!(sent["idempotency_key"], sample["idempotency_key"]);
    let named = item(&seen[1]).source.seen;
    assert_eq!(named.application.as_deref(), Some("Safari"));
    assert_eq!(named.window_title.unwrap().chars().count(), 1000);
    assert_eq!(
        (named.url.as_deref(), named.observed_by.url),
        (Some("https://example.org/paper"), Some(How::AppScript))
    );
    // Too long for Cerebri: the file and its page go, the rest stays.
    assert_eq!((named.document, named.page, named.observed_by.page), (None, None, None));
}

#[test]
fn the_queue_survives_a_restart_and_keeps_its_keys() {
    let folder = tempfile::tempdir().unwrap();
    let outbox = Outbox::open(folder.path(), || None, |_| {}).unwrap();
    outbox.add(b"kept", AT.into(), Intent::Automatic, None).unwrap();
    until(&outbox, status(State::Ready, 1, 0));

    // The answer to the first try is lost, so the second must carry the same key.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let connection = to(&listener);
    let seen = serve(listener, vec![(500, ""), (200, AGAIN)]);
    let next = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    until(&next, status(State::Offline, 1, 0));
    next.retry();
    until(&next, status(State::Ready, 0, 0));
    let seen = seen.lock().unwrap();
    assert_eq!(item(&seen[0]).idempotency_key, item(&seen[1]).idempotency_key);
}

#[test]
fn one_refused_capture_does_not_hold_up_the_rest() {
    let folder = tempfile::tempdir().unwrap();
    let before = Outbox::open(folder.path(), || None, |_| {}).unwrap();
    for image in [b"a", b"b"] {
        before.add(image, AT.into(), Intent::Automatic, None).unwrap();
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let connection = to(&listener);
    serve(listener, vec![(409, REUSED), (201, SAVED)]);
    let outbox = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    until(&outbox, status(State::Ready, 0, 1));

    // It can still be taken out.
    let out = tempfile::tempdir().unwrap();
    assert_eq!(outbox.export(out.path()).unwrap(), 1);
    assert_eq!(std::fs::read(out.path().join("2026-12-16 21-30-05.png")).unwrap(), b"a");
    outbox.discard();
    until(&outbox, status(State::Ready, 0, 0));
}

#[test]
fn a_revoked_token_stops_and_loses_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let connection = to(&listener);
    let seen = serve(listener, vec![(401, TOKEN)]);
    let outbox = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    outbox.add(b"a", AT.into(), Intent::Automatic, None).unwrap();
    until(&outbox, status(State::Refused, 1, 0));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(seen.lock().unwrap().len(), 1, "it does not keep knocking");
}

#[test]
fn connecting_checks_the_service_and_the_token() {
    let check = |answers| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let connection = to(&listener);
        serve(listener, answers);
        connection.check()
    };
    assert_eq!(check(vec![(200, HEALTH), (404, "{}")]), Ok(()));
    assert_eq!(check(vec![(200, HEALTH), (401, TOKEN)]), Err(ConnectError::Token));
    assert_eq!(check(vec![(200, "<html>")]), Err(ConnectError::WrongService));
    assert_eq!(check(vec![(200, r#"{"api_versions":[2]}"#)]), Err(ConnectError::WrongService));
}

/// The same against a running Cerebri:
/// OCULI_TEST_CONNECTION='http://127.0.0.1:4690#token=…' cargo test -p oculi-send -- --ignored
#[test]
#[ignore = "needs a running service"]
fn a_real_service_takes_it() {
    let text = std::env::var("OCULI_TEST_CONNECTION").unwrap();
    let png = std::fs::read(std::env::var("OCULI_TEST_PNG").unwrap()).unwrap();
    let connection = Connection::parse(&text).unwrap();
    assert_eq!(connection.check(), Ok(()));
    let wrong = Connection { token: "wrong".into(), ..connection.clone() };
    assert_eq!(wrong.check(), Err(ConnectError::Token));
    let folder = tempfile::tempdir().unwrap();
    let outbox = Outbox::open(folder.path(), move || Some(connection.clone()), |_| {}).unwrap();
    outbox.add(&png, AT.into(), Intent::Automatic, None).unwrap();
    outbox.add(b"not an image", AT.into(), Intent::Automatic, None).unwrap();
    until(&outbox, status(State::Ready, 0, 1));
}
