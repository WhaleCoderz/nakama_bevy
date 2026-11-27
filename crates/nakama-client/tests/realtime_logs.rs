//! No log record at any level may contain the session token. This binary
//! installs a global subscriber and `LogTracer`, so nothing else may share
//! its process. Run with `cargo xtask itest`.

mod common;

use common::connected_socket;
use nakama_client::Protocol;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::{Layer, Registry};

/// Written through `log` before the test connects. Seeing it captured
/// proves that records from `log`-based dependencies reach the check.
const LOG_BRIDGE_MARKER: &str = "log-bridge-marker-5d1c";

/// Collects as text every event's fields and target, and every span's
/// fields, both when the span opens and when it records more.
struct Capture(Arc<Mutex<Vec<String>>>);

impl Capture {
    fn push(&self, line: String) {
        self.0.lock().unwrap().push(line);
    }
}

struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut line = format!("{} {}", event.metadata().level(), event.metadata().target());
        event.record(&mut Fields(&mut line));
        self.push(line);
    }

    fn on_new_span(&self, attrs: &Attributes<'_>, _id: &Id, _ctx: Context<'_, S>) {
        let meta = attrs.metadata();
        let mut line = format!("span {} {} {}", meta.level(), meta.target(), meta.name());
        attrs.record(&mut Fields(&mut line));
        self.push(line);
    }

    fn on_record(&self, _id: &Id, values: &Record<'_>, _ctx: Context<'_, S>) {
        let mut line = String::from("record");
        values.record(&mut Fields(&mut line));
        self.push(line);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn token_never_logged() {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let subscriber = Registry::default().with(Capture(Arc::clone(&lines))).with(
        tracing_subscriber::filter::LevelFilter::from_level(Level::TRACE),
    );
    tracing::subscriber::set_global_default(subscriber).unwrap();
    tracing_log::LogTracer::init().unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    log::trace!("{LOG_BRIDGE_MARKER}");

    let (_client, session, socket) = connected_socket(Protocol::Protobuf).await;
    socket.ping().await.unwrap();
    let created = socket.create_match("").await.unwrap();
    socket
        .send_match_data(&created.match_id, 1, b"data", &[], true)
        .await
        .unwrap();
    socket.ping().await.unwrap();
    socket.disconnect().await.unwrap();

    let lines = lines.lock().unwrap();
    assert!(!lines.is_empty(), "no log record was captured");
    let bridged = lines.iter().any(|line| line.contains(LOG_BRIDGE_MARKER));
    assert!(bridged, "the log bridge captured nothing");
    let token = session.token();
    let refresh = session.refresh_token();
    for line in lines.iter() {
        assert!(!line.contains(&token), "token logged: {line}");
        assert!(!line.contains(&refresh), "refresh token logged: {line}");
    }
}
