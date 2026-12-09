//! Step 2 signing spike: the container speaks in the first person through its
//! own UI door. Each answer is recorded as a chain event, then signed with the
//! container's Ed25519 perspective key (bound to its WireGuard key), so a page
//! can verify the line and its chain link without trusting the server.
//!
//! Off unless the container holds a perspective key at
//! `/etc/op-dbus/secrets/perspective_key` (64 hex characters). Settings, read
//! like every UI door setting (environment, then `/etc/op-dbus/env/<NAME>`):
//! `OP_PERSPECTIVE_PRINCIPAL`, `OP_PERSPECTIVE_NETWORK` and
//! `OP_PERSPECTIVE_WG_PUBLIC_KEY` (this container's WireGuard public key).
//!
//! The chain here lives in memory and restarts at genesis with the process.
//! Recording speech on the container's persistent chain is step 5.
//!
//!   GET  /api/perspective        binding and every event's canonical bytes
//!   POST /api/perspective/speak  {"text": "..."} -> {envelope, event}

use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use op_identity::perspective::{PerspectiveBinding, PerspectiveKey, text_hash};
use op_state_store::event_chain::{ChainConfig, ChainEvent, Decision, EventChain, OperationType};
use serde_json::{Value, json};
use tokio::sync::Mutex;

const KEY_PATH: &str = "/etc/op-dbus/secrets/perspective_key";
const PLUGIN: &str = "perspective";
const SCHEMA: &str = "1";
/// Longest answer the spike signs, in bytes.
const MAX_TEXT: usize = 16 * 1024;

#[derive(Clone)]
pub(crate) struct Perspective {
    inner: Arc<Inner>,
}

struct Inner {
    key: PerspectiveKey,
    principal: String,
    network: String,
    binding: PerspectiveBinding,
    chain: Mutex<EventChain>,
}

fn required(name: &str) -> Result<String> {
    crate::container_ui::setting(name)?
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .with_context(|| format!("{name} is required when a perspective key is present"))
}

fn parse_secret(text: &str) -> Result<[u8; 32]> {
    let text = text.trim();
    ensure!(
        text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()),
        "the perspective key must be 64 hex characters"
    );
    let mut secret = [0u8; 32];
    for (i, byte) in secret.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)?;
    }
    Ok(secret)
}

impl Perspective {
    /// `None` when this container holds no perspective key.
    pub(crate) fn load() -> Result<Option<Self>> {
        let text = match std::fs::read_to_string(KEY_PATH) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("perspective key unreadable"),
        };
        let key = PerspectiveKey::from_secret_bytes(&parse_secret(&text)?);
        let principal = required("OP_PERSPECTIVE_PRINCIPAL")?;
        let network = required("OP_PERSPECTIVE_NETWORK")?;
        let wg_public_key = required("OP_PERSPECTIVE_WG_PUBLIC_KEY")?;
        Self::new(key, principal, network, &wg_public_key).map(Some)
    }

    pub(crate) fn new(
        key: PerspectiveKey,
        principal: String,
        network: String,
        wg_public_key: &str,
    ) -> Result<Self> {
        let binding = key.bind(&principal, wg_public_key)?;
        let mut chain = EventChain::new(ChainConfig::default());
        let (bound_key, bound_wg, bound_sig) = (
            binding.perspective_key.clone(),
            binding.wg_public_key.clone(),
            binding.sig.clone(),
        );
        chain.record(
            principal.clone(),
            PLUGIN.to_owned(),
            SCHEMA.to_owned(),
            OperationType::Custom("bind".to_owned()),
            network.clone(),
            vec![],
            Decision::Allow,
            &simd_json::json!({
                "perspective_key": bound_key,
                "wg_public_key": bound_wg,
                "sig": bound_sig,
            }),
        );
        Ok(Self {
            inner: Arc::new(Inner {
                key,
                principal,
                network,
                binding,
                chain: Mutex::new(chain),
            }),
        })
    }

    /// The binding and every event, each with the exact bytes its hash covers.
    pub(crate) async fn describe(&self) -> Result<Value> {
        let chain = self.inner.chain.lock().await;
        let events = chain.events().iter().map(event_json).collect::<Result<Vec<_>>>()?;
        Ok(json!({
            "principal": self.inner.principal,
            "network": self.inner.network,
            "binding": self.inner.binding,
            "events": events,
        }))
    }

    /// Record the answer on the chain, then sign it as that event.
    pub(crate) async fn speak(&self, text: &str) -> Result<Value> {
        ensure!(text.len() <= MAX_TEXT, "the answer is longer than {MAX_TEXT} bytes");
        let inner = &self.inner;
        let mut chain = inner.chain.lock().await;
        let (public_key, hashed) = (inner.key.public_b64url(), text_hash(text));
        let event = chain
            .record(
                inner.principal.clone(),
                PLUGIN.to_owned(),
                SCHEMA.to_owned(),
                OperationType::Custom("speak".to_owned()),
                inner.network.clone(),
                vec![],
                Decision::Allow,
                &simd_json::json!({
                    "network": inner.network.as_str(),
                    "perspective_key": public_key,
                    "text_hash": hashed,
                }),
            )
            .clone();
        let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let envelope = inner.key.speak(
            &inner.principal,
            &inner.network,
            event.event_id,
            &event.prev_hash,
            text,
            &at,
        )?;
        Ok(json!({ "envelope": envelope, "event": event_json(&event)? }))
    }
}

fn event_json(event: &ChainEvent) -> Result<Value> {
    let Some(canonical) = event.canonical_bytes() else {
        bail!("event {} has no canonical bytes", event.event_id);
    };
    Ok(json!({
        "event_id": event.event_id,
        "prev_hash": event.prev_hash,
        "event_hash": event.event_hash,
        "canonical": canonical,
    }))
}

fn failure(code: StatusCode, message: impl std::fmt::Display) -> Response {
    (code, axum::Json(json!({ "error": message.to_string() }))).into_response()
}

pub(crate) async fn http_describe(
    perspective: Perspective,
    headers: axum::http::HeaderMap,
) -> Response {
    if headers.keys().any(|name| crate::container_ui_door::identity_header(name.as_str())) {
        return failure(StatusCode::UNAUTHORIZED, "the container is the identity; identity metadata is refused");
    }
    match perspective.describe().await {
        Ok(value) => axum::Json(value).into_response(),
        Err(error) => failure(StatusCode::SERVICE_UNAVAILABLE, error),
    }
}

pub(crate) async fn http_speak(
    perspective: Perspective,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> Response {
    if headers.keys().any(|name| crate::container_ui_door::identity_header(name.as_str())) {
        return failure(StatusCode::UNAUTHORIZED, "the container is the identity; identity metadata is refused");
    }
    let Some(text) = body.get("text").and_then(Value::as_str) else {
        return failure(StatusCode::BAD_REQUEST, "text is required");
    };
    match perspective.speak(text).await {
        Ok(value) => axum::Json(value).into_response(),
        Err(error) => failure(StatusCode::BAD_REQUEST, error),
    }
}

/// Mount the two routes when this container holds a perspective key.
pub(crate) fn mount(app: axum::Router) -> Result<axum::Router> {
    let Some(perspective) = Perspective::load()? else { return Ok(app) };
    tracing::info!(
        principal = %perspective.inner.principal,
        key = %perspective.inner.key.public_b64url(),
        "perspective routes on the UI door (in-memory chain, step 2 spike)"
    );
    Ok(with_routes(app, perspective))
}

pub(crate) fn with_routes(app: axum::Router, perspective: Perspective) -> axum::Router {
    let speaker = perspective.clone();
    app.route(
        "/api/perspective",
        axum::routing::get(move |headers| http_describe(perspective.clone(), headers)),
    )
    .route(
        "/api/perspective/speak",
        axum::routing::post(move |headers, body| http_speak(speaker.clone(), headers, body)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    const WG: &str = "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=";

    fn spike() -> Perspective {
        Perspective::new(
            PerspectiveKey::from_secret_bytes(&[0x3e; 32]),
            "lab".to_owned(),
            "https://lab.example/lab_desk".to_owned(),
            WG,
        )
        .expect("spike")
    }

    async fn call(app: &axum::Router, request: axum::http::Request<axum::body::Body>) -> (StatusCode, Value) {
        let response = app.clone().oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    fn speak_request(text: &str, extra: Option<(&str, &str)>) -> axum::http::Request<axum::body::Body> {
        let mut builder = axum::http::Request::post("/api/perspective/speak")
            .header("content-type", "application/json");
        if let Some((name, value)) = extra {
            builder = builder.header(name, value);
        }
        builder
            .body(axum::body::Body::from(json!({ "text": text }).to_string()))
            .expect("request")
    }

    #[tokio::test]
    async fn a_spoken_line_is_recorded_then_signed_as_that_event() {
        let app = with_routes(axum::Router::new(), spike());
        let (status, spoken) = call(&app, speak_request("I am the Northgate Calibration Lab.", None)).await;
        assert_eq!(status, StatusCode::OK);
        let envelope: op_identity::perspective::PerspectiveEnvelope =
            serde_json::from_value(spoken["envelope"].clone()).expect("envelope");
        envelope.verify_text("I am the Northgate Calibration Lab.").expect("verifies");
        assert_eq!(envelope.seq, spoken["event"]["event_id"].as_u64().unwrap());
        assert_eq!(envelope.prev, spoken["event"]["prev_hash"].as_str().unwrap());
        let canonical = spoken["event"]["canonical"].as_str().unwrap();
        assert_eq!(text_hash(canonical), spoken["event"]["event_hash"].as_str().unwrap());
        assert!(canonical.contains(&envelope.text_hash));

        let (status, described) = call(
            &app,
            axum::http::Request::get("/api/perspective").body(axum::body::Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let events = described["events"].as_array().unwrap();
        assert_eq!(events.len(), 2, "bind then speak");
        assert_eq!(events[1]["prev_hash"], events[0]["event_hash"]);
        let binding: PerspectiveBinding = serde_json::from_value(described["binding"].clone()).unwrap();
        envelope.verify_bound(&binding).expect("bound");
    }

    #[tokio::test]
    async fn identity_metadata_is_refused() {
        let app = with_routes(axum::Router::new(), spike());
        let (status, _) = call(&app, speak_request("hello", Some(("authorization", "Bearer x")))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn the_key_file_must_be_hex() {
        assert!(parse_secret(&"3e".repeat(32)).is_ok());
        assert!(parse_secret("not hex").is_err());
        assert!(parse_secret(&"3e".repeat(31)).is_err());
    }
}
