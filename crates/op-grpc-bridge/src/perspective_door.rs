//! The container speaks in the first person through its own UI door. Each
//! answer is recorded as an event on the container's persistent perspective
//! chain, then signed with the container's Ed25519 perspective key (bound to
//! its WireGuard key), so a page can verify the line and its chain link
//! without trusting the server.
//!
//! On when `OP_PERSPECTIVE_PRINCIPAL` is set. Settings, read like every UI door
//! setting (environment, then `/etc/op-dbus/env/<NAME>`):
//! `OP_PERSPECTIVE_PRINCIPAL`, `OP_PERSPECTIVE_NETWORK` and
//! `OP_PERSPECTIVE_WG_PUBLIC_KEY` (this container's WireGuard public key).
//!
//! Genesis: the first start with no chain creates the perspective key inside
//! the container (`/etc/op-dbus/secrets/perspective_key`, mode 0600, never
//! served) unless one is already there, and records the binding as event 1 of
//! `/var/lib/op-dbus/perspective/chain.jsonl`. Every later start replays and
//! verifies that chain and refuses to serve when the chain is broken, its key
//! is gone, or the key, principal, network or WireGuard key differ from what
//! event 1 bound. A refusal fails the door, so a damaged identity never speaks.
//!
//! Each event is written and synced to the chain file before the answer is
//! signed, so a signed answer always names an event that survives a restart.
//!
//! Moving the identity (`op-perspective export --to HOST`, then move the
//! container, then `op-perspective import --host HOST` on the new host, both
//! with the bridge stopped): export records a handoff as the chain's last
//! event, and a chain whose last event is a handoff never speaks again until
//! an import naming that same host is recorded after it. So the original stops
//! the moment it is exported, a plain copy of a live container cannot be
//! imported, and a copy that resumes anyway forks the chain, which witnesses
//! refuse.
//!
//!   GET  /api/perspective                 binding and every event's canonical bytes
//!   GET  /api/perspective/head            {principal, perspective_key, seq, hash}
//!   GET  /api/perspective/events?after=N  up to 256 events after N, and the head
//!   GET  /api/perspective/stream?after=N  the same events, then new ones live (SSE)
//!   POST /api/perspective/speak           {"text": "..."} -> {envelope, event}

use std::convert::Infallible;
use std::io::{BufRead, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use axum::http::StatusCode;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use op_identity::perspective::{PerspectiveBinding, PerspectiveKey, text_hash};
use op_state_store::event_chain::{ChainConfig, ChainEvent, Decision, EventChain, OperationType};
use serde_json::{Value, json};
use tokio::sync::{Mutex, broadcast};

const KEY_PATH: &str = "/etc/op-dbus/secrets/perspective_key";
const CHAIN_DIR: &str = "/var/lib/op-dbus/perspective";
const CHAIN_FILE: &str = "chain.jsonl";
const PLUGIN: &str = "perspective";
const SCHEMA: &str = "1";
/// Longest answer the container signs, in bytes.
const MAX_TEXT: usize = 16 * 1024;
/// At most this many lines are spoken over HTTP in any minute, and in any hour, so an
/// open page cannot fill the chain. Each refused call gets 429 and when to try again.
const SPEAK_PER_MINUTE: usize = 30;
const SPEAK_PER_HOUR: usize = 600;
/// Most events one events call returns.
const PAGE: usize = 256;
/// The last event of a chain that has left this host.
const HANDOFF: &str = "export";
/// The event that resumes a handed-off chain on its new host.
const ARRIVAL: &str = "import";

fn valid_host(label: &str) -> bool {
    (1..=64).contains(&label.len())
        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Where the key and the chain live. Fixed in service; tests point it at a
/// temporary directory.
#[derive(Clone, Debug)]
pub(crate) struct Paths {
    pub(crate) key: PathBuf,
    pub(crate) chain_dir: PathBuf,
}

impl Paths {
    fn service() -> Self {
        Self {
            key: PathBuf::from(KEY_PATH),
            chain_dir: PathBuf::from(CHAIN_DIR),
        }
    }

    pub(crate) fn chain(&self) -> PathBuf {
        self.chain_dir.join(CHAIN_FILE)
    }
}

/// Who this container says it is, from its settings.
#[derive(Clone, Debug)]
pub(crate) struct Config {
    pub(crate) principal: String,
    pub(crate) network: String,
    pub(crate) wg_public_key: String,
}

impl Config {
    /// `None` when `OP_PERSPECTIVE_PRINCIPAL` is not set.
    pub(crate) fn from_settings() -> Result<Option<Self>> {
        let Some(principal) = crate::container_ui::setting("OP_PERSPECTIVE_PRINCIPAL")?
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            principal,
            network: required("OP_PERSPECTIVE_NETWORK")?,
            wg_public_key: required("OP_PERSPECTIVE_WG_PUBLIC_KEY")?,
        }))
    }
}

/// `op-perspective export --to HOST` or `op-perspective import --host HOST`,
/// run inside the container with the bridge stopped.
pub(crate) fn command(args: &[String]) -> Result<()> {
    let config = Config::from_settings()?.context("OP_PERSPECTIVE_PRINCIPAL is not set; this container has no perspective")?;
    let paths = Paths::service();
    let event = match args {
        [verb, flag, host] if verb == "export" && flag == "--to" => Perspective::export_to(&paths, config, host)?,
        [verb, flag, host] if verb == "import" && flag == "--host" => Perspective::import_on(&paths, config, host)?,
        _ => bail!("usage: op-perspective export --to HOST | op-perspective import --host HOST"),
    };
    println!("{}", serde_json::to_string_pretty(&event)?);
    Ok(())
}

#[derive(Clone)]
pub(crate) struct Perspective {
    inner: Arc<Inner>,
}

struct Inner {
    key: PerspectiveKey,
    principal: String,
    network: String,
    binding: PerspectiveBinding,
    /// This container's verified decoy-issued identity, when it holds one.
    issued: Option<Value>,
    state: Mutex<State>,
    live: broadcast::Sender<Value>,
    limit: std::sync::Mutex<SpeakLimit>,
}

/// Times of recent HTTP speak calls, for the per-minute and per-hour limits.
pub(crate) struct SpeakLimit {
    per_minute: usize,
    per_hour: usize,
    times: std::collections::VecDeque<std::time::Instant>,
}

impl SpeakLimit {
    pub(crate) fn new(per_minute: usize, per_hour: usize) -> Self {
        Self { per_minute, per_hour, times: std::collections::VecDeque::new() }
    }

    /// Take one call at `now`, or say how long until one fits.
    pub(crate) fn admit(&mut self, now: std::time::Instant) -> std::result::Result<(), std::time::Duration> {
        let minute = std::time::Duration::from_secs(60);
        let hour = std::time::Duration::from_secs(3600);
        while self.times.front().is_some_and(|t| now.duration_since(*t) >= hour) {
            self.times.pop_front();
        }
        let in_minute = self.times.iter().filter(|t| now.duration_since(**t) < minute).count();
        if in_minute >= self.per_minute {
            let oldest = self.times[self.times.len() - in_minute];
            return Err(minute - now.duration_since(oldest));
        }
        if self.times.len() >= self.per_hour {
            return Err(hour - now.duration_since(self.times[0]));
        }
        self.times.push_back(now);
        Ok(())
    }
}

struct State {
    chain: EventChain,
    /// Open for append and held under an exclusive lock for the life of the
    /// process, so a second process cannot write the same chain.
    file: nix::fcntl::Flock<std::fs::File>,
}

fn required(name: &str) -> Result<String> {
    crate::container_ui::setting(name)?
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .with_context(|| format!("{name} is required when OP_PERSPECTIVE_PRINCIPAL is set"))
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_key(path: &Path) -> Result<Option<PerspectiveKey>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(PerspectiveKey::from_secret_bytes(&parse_secret(&text)?))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).context("perspective key unreadable"),
    }
}

fn sync_dir(dir: &Path) -> Result<()> {
    std::fs::File::open(dir)
        .and_then(|d| d.sync_all())
        .with_context(|| format!("cannot sync {}", dir.display()))
}

/// Create the key inside the container. Written to a private temporary file,
/// synced, then linked into place, so the key file is either whole or absent
/// and an existing key is never replaced.
fn create_key(path: &Path) -> Result<PerspectiveKey> {
    let dir = path.parent().context("perspective key path has no directory")?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let key = PerspectiveKey::generate();
    let staging = dir.join(format!(".perspective_key.{}", std::process::id()));
    let _ = std::fs::remove_file(&staging);
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staging)
            .context("cannot stage the perspective key")?;
        file.write_all(hex(&key.secret_bytes()).as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    let linked = std::fs::hard_link(&staging, path);
    let _ = std::fs::remove_file(&staging);
    linked.context("a perspective key appeared while this one was being created")?;
    sync_dir(dir)?;
    Ok(key)
}

fn genesis_payload(binding: &PerspectiveBinding) -> Value {
    json!({
        "perspective_key": binding.perspective_key,
        "wg_public_key": binding.wg_public_key,
        "sig": binding.sig,
    })
}

impl Perspective {
    /// `None` when this container does not speak in the first person.
    ///
    /// Bring-up gate: when the container holds its decoy-issued identity
    /// (IID1), it must verify for exactly the WireGuard key the perspective key
    /// is bound to, or the identity does not speak. Without one, the routes
    /// still come up and `describe` says the identity is not issued.
    pub(crate) fn load() -> Result<Option<Self>> {
        let Some(config) = Config::from_settings()? else { return Ok(None) };
        let issued = crate::runtime_identity_owner::own_issued_identity(&config.wg_public_key)
            .context("this container's issued identity does not verify for its WireGuard key")?
            .map(|claims| {
                json!({
                    "principal_id": claims.principal_id,
                    "session_id": claims.session_id,
                    "issued_at": claims.issued_at,
                })
            });
        let perspective = Self::open_any(&Paths::service(), config, issued)?;
        perspective.refuse_handed_off()?;
        Ok(Some(perspective))
    }

    /// Open the chain at `paths`, or start it at genesis when there is none.
    /// Refuses a chain that has been handed off to another host.
    pub(crate) fn open(paths: &Paths, config: Config) -> Result<Self> {
        let perspective = Self::open_any(paths, config, None)?;
        perspective.refuse_handed_off()?;
        Ok(perspective)
    }

    fn open_any(paths: &Paths, config: Config, issued: Option<Value>) -> Result<Self> {
        std::fs::create_dir_all(&paths.chain_dir)
            .with_context(|| format!("cannot create {}", paths.chain_dir.display()))?;
        let chain_path = paths.chain();
        let existed = chain_path.exists();
        let raw = std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o640)
            .open(&chain_path)
            .with_context(|| format!("cannot open {}", chain_path.display()))?;
        let file = nix::fcntl::Flock::lock(raw, nix::fcntl::FlockArg::LockExclusiveNonblock)
            .map_err(|(_, errno)| anyhow::anyhow!("the perspective chain is held by another process: {errno}"))?;
        if !existed {
            sync_dir(&paths.chain_dir)?;
        }
        let chain = replay(&file)?;

        let key = match (read_key(&paths.key)?, chain.events().is_empty()) {
            (Some(key), _) => key,
            (None, true) => create_key(&paths.key)?,
            (None, false) => bail!(
                "the perspective chain has {} events but its key is gone; refusing to start a new identity over it",
                chain.events().len()
            ),
        };
        let binding = key.bind(&config.principal, &config.wg_public_key)?;
        let (live, _) = broadcast::channel(64);
        let perspective = Self {
            inner: Arc::new(Inner {
                key,
                principal: config.principal,
                network: config.network,
                binding,
                issued,
                state: Mutex::new(State { chain, file }),
                live,
                limit: std::sync::Mutex::new(SpeakLimit::new(SPEAK_PER_MINUTE, SPEAK_PER_HOUR)),
            }),
        };
        perspective.genesis_or_check()?;
        Ok(perspective)
    }

    /// Record the binding at genesis, or check that event 1 bound this key,
    /// this principal, this network and this WireGuard key.
    fn genesis_or_check(&self) -> Result<()> {
        let inner = &self.inner;
        let mut state = inner.state.try_lock().context("perspective chain busy at start")?;
        let expected = genesis_payload(&inner.binding);
        let Some(first) = state.chain.events().first().cloned() else {
            let payload = simd_json::serde::to_owned_value(&expected)?;
            append(
                &mut state,
                &inner.principal,
                &inner.network,
                OperationType::Custom("bind".to_owned()),
                &payload,
            )?;
            return Ok(());
        };
        ensure!(
            matches!(&first.op, OperationType::Custom(name) if name == "bind"),
            "event 1 of the perspective chain is not a binding"
        );
        ensure!(
            first.actor_id == inner.principal,
            "the perspective chain was bound for principal {:?}, not {:?}",
            first.actor_id,
            inner.principal
        );
        ensure!(
            first.target == inner.network,
            "the perspective chain was bound for network {:?}, not {:?}",
            first.target,
            inner.network
        );
        let recorded: Value = match first.input_payload.as_ref() {
            Some(payload) => serde_json::from_str(&simd_json::to_string(payload)?)?,
            None => bail!("event 1 has no payload"),
        };
        ensure!(
            recorded["perspective_key"] == expected["perspective_key"],
            "the perspective chain was bound to another perspective key"
        );
        ensure!(
            recorded["wg_public_key"] == expected["wg_public_key"],
            "the perspective chain was bound to another WireGuard key"
        );
        ensure!(recorded == expected, "event 1 does not hold this container's binding");
        Ok(())
    }

    fn last_op(&self) -> Result<Option<(String, Value, u64)>> {
        let state = self.inner.state.try_lock().context("perspective chain busy")?;
        let Some(last) = state.chain.events().last() else { return Ok(None) };
        let OperationType::Custom(name) = &last.op else { return Ok(None) };
        let payload = match last.input_payload.as_ref() {
            Some(payload) => serde_json::from_str(&simd_json::to_string(payload)?)?,
            None => Value::Null,
        };
        Ok(Some((name.clone(), payload, last.event_id)))
    }

    fn refuse_handed_off(&self) -> Result<()> {
        if let Some((op, payload, seq)) = self.last_op()?
            && op == HANDOFF
        {
            bail!(
                "this identity was exported to host {} at event {seq}; it speaks again only after `op-perspective import --host {}` on that host",
                payload["to"],
                payload["to"].as_str().unwrap_or("?")
            );
        }
        Ok(())
    }

    /// Record that this identity is leaving for `to`. After this the chain
    /// refuses to speak on any host until an import for `to` is recorded.
    pub(crate) fn export_to(paths: &Paths, config: Config, to: &str) -> Result<Value> {
        ensure!(valid_host(to), "the host label must be 1 to 64 letters, digits, dots or dashes");
        let perspective = Self::open(paths, config)?;
        perspective.handoff(HANDOFF, json!({ "to": to }))
    }

    /// Record that this identity has arrived on `host`. Only a chain whose last
    /// event hands it off to that same host can be imported.
    pub(crate) fn import_on(paths: &Paths, config: Config, host: &str) -> Result<Value> {
        ensure!(valid_host(host), "the host label must be 1 to 64 letters, digits, dots or dashes");
        let perspective = Self::open_any(paths, config, None)?;
        match perspective.last_op()? {
            Some((op, payload, _)) if op == HANDOFF && payload["to"] == host => {}
            Some((op, payload, seq)) if op == HANDOFF => bail!(
                "this identity was exported to host {} at event {seq}, not to {host:?}",
                payload["to"]
            ),
            _ => bail!(
                "this chain was never exported, so it may still be live where it came from; export it there first"
            ),
        }
        perspective.handoff(ARRIVAL, json!({ "host": host }))
    }

    fn handoff(&self, op: &str, payload: Value) -> Result<Value> {
        let inner = &self.inner;
        let mut state = inner.state.try_lock().context("perspective chain busy")?;
        let payload = simd_json::serde::to_owned_value(&payload)?;
        let event = append(
            &mut state,
            &inner.principal,
            &inner.network,
            OperationType::Custom(op.to_owned()),
            &payload,
        )?;
        event_json(&event)
    }

    /// The binding and every event, each with the exact bytes its hash covers.
    pub(crate) async fn describe(&self) -> Result<Value> {
        let state = self.inner.state.lock().await;
        let events = state.chain.events().iter().map(event_json).collect::<Result<Vec<_>>>()?;
        Ok(json!({
            "principal": self.inner.principal,
            "network": self.inner.network,
            "binding": self.inner.binding,
            "issued": self.inner.issued,
            "events": events,
        }))
    }

    fn head_of(&self, chain: &EventChain) -> Value {
        let last = chain.events().last();
        json!({
            "principal": self.inner.principal,
            "perspective_key": self.inner.binding.perspective_key,
            "seq": last.map_or(0, |e| e.event_id),
            "hash": last.map_or_else(|| chain.last_hash().to_owned(), |e| e.event_hash.clone()),
        })
    }

    pub(crate) async fn head(&self) -> Value {
        let state = self.inner.state.lock().await;
        self.head_of(&state.chain)
    }

    /// Up to [`PAGE`] events after `after`, and the head at the time of the read.
    pub(crate) async fn events_after(&self, after: u64) -> Result<Value> {
        let state = self.inner.state.lock().await;
        let events = state
            .chain
            .events()
            .iter()
            .filter(|e| e.event_id > after)
            .take(PAGE)
            .map(event_json)
            .collect::<Result<Vec<_>>>()?;
        Ok(json!({ "head": self.head_of(&state.chain), "events": events }))
    }

    /// Record the answer on the chain and sync it, then sign it as that event.
    pub(crate) async fn speak(&self, text: &str) -> Result<Value> {
        ensure!(text.len() <= MAX_TEXT, "the answer is longer than {MAX_TEXT} bytes");
        let inner = &self.inner;
        let mut state = inner.state.lock().await;
        let payload = simd_json::json!({
            "network": inner.network.as_str(),
            "perspective_key": inner.binding.perspective_key.as_str(),
            "text_hash": text_hash(text),
        });
        let event = append(
            &mut state,
            &inner.principal,
            &inner.network,
            OperationType::Custom("speak".to_owned()),
            &payload,
        )?;
        let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let envelope = inner.key.speak(
            &inner.principal,
            &inner.network,
            event.event_id,
            &event.prev_hash,
            text,
            &at,
        )?;
        let event = event_json(&event)?;
        let _ = inner.live.send(event.clone());
        Ok(json!({ "envelope": envelope, "event": event }))
    }

    fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.inner.live.subscribe()
    }
}

/// Read every line of the chain file, replay it and verify every hash and link.
fn replay(file: &std::fs::File) -> Result<EventChain> {
    let mut chain = EventChain::new(ChainConfig::default());
    let reader = std::io::BufReader::new(file.try_clone()?);
    for (index, line) in reader.lines().enumerate() {
        let line = line.context("perspective chain unreadable")?;
        ensure!(
            !line.trim().is_empty(),
            "perspective chain line {} is empty; the file was cut or edited",
            index + 1
        );
        let event: ChainEvent = serde_json::from_str(&line)
            .with_context(|| format!("perspective chain line {} is not an event", index + 1))?;
        ensure!(
            event.event_id == index as u64 + 1,
            "perspective chain line {} holds event {}",
            index + 1,
            event.event_id
        );
        ensure!(
            event.canonical_bytes().is_some(),
            "perspective chain event {} is not a current Keccak event",
            event.event_id
        );
        chain.replay_event(event).map_err(anyhow::Error::msg)?;
    }
    let verdict = chain.verify_chain();
    ensure!(verdict.valid, "the perspective chain does not verify: {verdict:?}");
    Ok(chain)
}

/// Build the next event, write it to the chain file and sync, and only then
/// add it to the chain in memory.
fn append(
    state: &mut State,
    principal: &str,
    network: &str,
    op: OperationType,
    payload: &simd_json::OwnedValue,
) -> Result<ChainEvent> {
    let event = ChainEvent::new(
        state.chain.next_event_id(),
        state.chain.last_hash().to_owned(),
        principal.to_owned(),
        PLUGIN.to_owned(),
        SCHEMA.to_owned(),
        op,
        network.to_owned(),
        vec![],
        Decision::Allow,
        payload,
    );
    let mut line = serde_json::to_string(&event)?;
    line.push('\n');
    let file: &mut std::fs::File = &mut state.file;
    file.write_all(line.as_bytes()).context("cannot write the perspective chain")?;
    file.sync_data().context("cannot sync the perspective chain")?;
    state.chain.replay_event(event.clone()).map_err(anyhow::Error::msg)?;
    Ok(event)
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

fn refuse_identity(headers: &axum::http::HeaderMap) -> Option<Response> {
    headers
        .keys()
        .any(|name| crate::container_ui_door::identity_header(name.as_str()))
        .then(|| failure(StatusCode::UNAUTHORIZED, "the container is the identity; identity metadata is refused"))
}

#[derive(serde::Deserialize)]
pub(crate) struct After {
    #[serde(default)]
    after: u64,
}

async fn http_describe(perspective: Perspective, headers: axum::http::HeaderMap) -> Response {
    if let Some(refused) = refuse_identity(&headers) {
        return refused;
    }
    match perspective.describe().await {
        Ok(value) => axum::Json(value).into_response(),
        Err(error) => failure(StatusCode::SERVICE_UNAVAILABLE, error),
    }
}

async fn http_head(perspective: Perspective, headers: axum::http::HeaderMap) -> Response {
    if let Some(refused) = refuse_identity(&headers) {
        return refused;
    }
    axum::Json(perspective.head().await).into_response()
}

async fn http_events(perspective: Perspective, headers: axum::http::HeaderMap, after: After) -> Response {
    if let Some(refused) = refuse_identity(&headers) {
        return refused;
    }
    match perspective.events_after(after.after).await {
        Ok(value) => axum::Json(value).into_response(),
        Err(error) => failure(StatusCode::SERVICE_UNAVAILABLE, error),
    }
}

/// The events after `after`, then each new one as it is recorded. A client
/// that falls behind gets a `lagged` event and reconnects with its last seq.
async fn http_stream(perspective: Perspective, headers: axum::http::HeaderMap, after: After) -> Response {
    if let Some(refused) = refuse_identity(&headers) {
        return refused;
    }
    let mut live = perspective.subscribe();
    let backlog = match perspective.events_after(after.after).await {
        Ok(value) => value["events"].as_array().cloned().unwrap_or_default(),
        Err(error) => return failure(StatusCode::SERVICE_UNAVAILABLE, error),
    };
    let mut last = backlog
        .last()
        .and_then(|e| e["event_id"].as_u64())
        .unwrap_or(after.after);
    let stream = async_stream::stream! {
        for event in backlog {
            yield Ok::<Event, Infallible>(Event::default().event("chain").data(event.to_string()));
        }
        loop {
            match live.recv().await {
                Ok(event) => {
                    let id = event["event_id"].as_u64().unwrap_or(0);
                    if id > last {
                        last = id;
                        yield Ok(Event::default().event("chain").data(event.to_string()));
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    yield Ok(Event::default().event("lagged").data(json!({ "after": last }).to_string()));
                    break;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
}

async fn http_speak(
    perspective: Perspective,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> Response {
    if let Some(refused) = refuse_identity(&headers) {
        return refused;
    }
    let Some(text) = body.get("text").and_then(Value::as_str) else {
        return failure(StatusCode::BAD_REQUEST, "text is required");
    };
    let admitted = perspective
        .inner
        .limit
        .lock()
        .map_err(|_| std::time::Duration::from_secs(60))
        .and_then(|mut limit| limit.admit(std::time::Instant::now()));
    if let Err(wait) = admitted {
        let seconds = wait.as_secs().max(1);
        let mut response = failure(
            StatusCode::TOO_MANY_REQUESTS,
            format!("this identity has spoken as often as it may for now; try again in {seconds} s"),
        );
        if let Ok(value) = axum::http::HeaderValue::from_str(&seconds.to_string()) {
            response.headers_mut().insert(axum::http::header::RETRY_AFTER, value);
        }
        return response;
    }
    match perspective.speak(text).await {
        Ok(value) => axum::Json(value).into_response(),
        Err(error) => failure(StatusCode::BAD_REQUEST, error),
    }
}

/// Mount the routes when this container speaks in the first person.
pub(crate) fn mount(app: axum::Router) -> Result<axum::Router> {
    let Some(perspective) = Perspective::load()? else { return Ok(app) };
    {
        let state = perspective.inner.state.try_lock().context("perspective chain busy at start")?;
        tracing::info!(
            principal = %perspective.inner.principal,
            key = %perspective.inner.binding.perspective_key,
            events = state.chain.events().len(),
            "perspective routes on the UI door"
        );
    }
    Ok(with_routes(app, perspective))
}

pub(crate) fn with_routes(app: axum::Router, perspective: Perspective) -> axum::Router {
    use axum::extract::Query;
    use axum::routing::{get, post};
    let (p1, p2, p3, p4, p5) = (
        perspective.clone(),
        perspective.clone(),
        perspective.clone(),
        perspective.clone(),
        perspective,
    );
    // The reads are public: any page may verify this identity, so they answer any origin,
    // without credentials. Speaking stays same-origin.
    let reads = axum::Router::new()
        .route("/api/perspective", get(move |h| http_describe(p1.clone(), h)))
        .route("/api/perspective/head", get(move |h| http_head(p2.clone(), h)))
        .route(
            "/api/perspective/events",
            get(move |h, Query(a): Query<After>| http_events(p3.clone(), h, a)),
        )
        .route(
            "/api/perspective/stream",
            get(move |h, Query(a): Query<After>| http_stream(p4.clone(), h, a)),
        )
        .layer(
            tower_http::cors::CorsLayer::new()
                .allow_origin(tower_http::cors::Any)
                .allow_methods([axum::http::Method::GET]),
        );
    app.merge(reads)
        .route("/api/perspective/speak", post(move |h, b| http_speak(p5.clone(), h, b)))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use tower::ServiceExt;

    const WG: &str = "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=";
    const OTHER_WG: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

    fn config(wg: &str) -> Config {
        Config {
            principal: "lab".to_owned(),
            network: "https://lab.example/lab_desk".to_owned(),
            wg_public_key: wg.to_owned(),
        }
    }

    fn paths(dir: &Path) -> Paths {
        Paths {
            key: dir.join("secrets/perspective_key"),
            chain_dir: dir.join("perspective"),
        }
    }

    async fn call(app: &axum::Router, request: axum::http::Request<axum::body::Body>) -> (StatusCode, Value) {
        let response = app.clone().oneshot(request).await.expect("response");
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.expect("body");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    fn get(path: &str) -> axum::http::Request<axum::body::Body> {
        axum::http::Request::get(path).body(axum::body::Body::empty()).unwrap()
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
    async fn genesis_creates_the_key_inside_and_binds_it_as_event_one() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let perspective = Perspective::open(&paths, config(WG)).expect("genesis");
        let mode = std::fs::metadata(&paths.key).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the key is private");
        let described = perspective.describe().await.unwrap();
        let events = described["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0]["canonical"].as_str().unwrap().contains("\"bind\""));
        let binding: PerspectiveBinding = serde_json::from_value(described["binding"].clone()).unwrap();
        binding.verify().expect("binding verifies");
    }

    #[test]
    fn the_speak_limit_holds_per_minute_and_per_hour() {
        let start = std::time::Instant::now();
        let mut limit = SpeakLimit::new(3, 5);
        for _ in 0..3 {
            limit.admit(start).expect("under the minute limit");
        }
        let wait = limit.admit(start).expect_err("fourth in the minute");
        assert_eq!(wait, std::time::Duration::from_secs(60));
        let later = start + std::time::Duration::from_secs(61);
        limit.admit(later).expect("a new minute");
        limit.admit(later).expect("still under the hour");
        let wait = limit.admit(later).expect_err("sixth in the hour");
        assert_eq!(wait, std::time::Duration::from_secs(3600 - 61));
        limit.admit(start + std::time::Duration::from_secs(3601)).expect("the first ones aged out");
    }

    #[tokio::test]
    async fn speaking_too_often_is_refused_with_when_to_retry() {
        let dir = tempfile::tempdir().unwrap();
        let app = with_routes(axum::Router::new(), Perspective::open(&paths(dir.path()), config(WG)).unwrap());
        for n in 0..SPEAK_PER_MINUTE {
            let (status, _) = call(&app, speak_request(&format!("line {n}"), None)).await;
            assert_eq!(status, StatusCode::OK, "line {n}");
        }
        let response = app.clone().oneshot(speak_request("one too many", None)).await.unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(response.headers().get(axum::http::header::RETRY_AFTER).is_some());
        let (_, described) = call(&app, get("/api/perspective")).await;
        assert_eq!(described["events"].as_array().unwrap().len(), SPEAK_PER_MINUTE + 1, "the refused line was not recorded");
    }

    #[tokio::test]
    async fn a_spoken_line_survives_a_restart_and_the_chain_continues() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let first = {
            let app = with_routes(axum::Router::new(), Perspective::open(&paths, config(WG)).unwrap());
            let (status, spoken) = call(&app, speak_request("I am the Northgate Calibration Lab.", None)).await;
            assert_eq!(status, StatusCode::OK);
            spoken
        };
        let envelope: op_identity::perspective::PerspectiveEnvelope =
            serde_json::from_value(first["envelope"].clone()).unwrap();
        envelope.verify_text("I am the Northgate Calibration Lab.").expect("verifies");
        assert_eq!(envelope.seq, 2);

        let app = with_routes(axum::Router::new(), Perspective::open(&paths, config(WG)).expect("reopens"));
        let (_, described) = call(&app, get("/api/perspective")).await;
        let events = described["events"].as_array().unwrap();
        assert_eq!(events.len(), 2, "bind and the line, after a restart");
        assert_eq!(events[1], first["event"]);
        let canonical = events[1]["canonical"].as_str().unwrap();
        assert_eq!(text_hash(canonical), events[1]["event_hash"].as_str().unwrap());
        let binding: PerspectiveBinding = serde_json::from_value(described["binding"].clone()).unwrap();
        envelope.verify_bound(&binding).expect("same key after restart");

        let (_, second) = call(&app, speak_request("We can calibrate on Tuesday.", None)).await;
        assert_eq!(second["envelope"]["seq"], 3);
        assert_eq!(second["event"]["prev_hash"], events[1]["event_hash"]);

        let (_, head) = call(&app, get("/api/perspective/head")).await;
        assert_eq!(head["seq"], 3);
        assert_eq!(head["hash"], second["event"]["event_hash"]);
        let (_, page) = call(&app, get("/api/perspective/events?after=2")).await;
        assert_eq!(page["events"].as_array().unwrap().len(), 1);
        assert_eq!(page["events"][0], second["event"]);
    }

    #[tokio::test]
    async fn a_changed_byte_on_disk_stops_the_identity() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        {
            let perspective = Perspective::open(&paths, config(WG)).unwrap();
            perspective.speak("quote: 120 dollars").await.unwrap();
        }
        let text = std::fs::read_to_string(paths.chain()).unwrap();
        let changed = text.replacen("\"lab\"", "\"lap\"", 2);
        assert_ne!(changed, text);
        std::fs::write(paths.chain(), changed).unwrap();
        let error = Perspective::open(&paths, config(WG)).err().expect("refused");
        assert!(format!("{error:#}").contains("does not verify"), "{error:#}");
    }

    #[tokio::test]
    async fn a_lost_key_or_another_wireguard_key_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        drop(Perspective::open(&paths, config(WG)).unwrap());
        let error = Perspective::open(&paths, config(OTHER_WG)).err().expect("refused");
        assert!(format!("{error:#}").contains("another WireGuard key"), "{error:#}");
        std::fs::remove_file(&paths.key).unwrap();
        let error = Perspective::open(&paths, config(WG)).err().expect("refused");
        assert!(format!("{error:#}").contains("key is gone"), "{error:#}");
    }

    #[tokio::test]
    async fn a_second_process_cannot_write_the_same_chain() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let _held = Perspective::open(&paths, config(WG)).unwrap();
        let error = Perspective::open(&paths, config(WG)).err().expect("refused");
        assert!(format!("{error:#}").contains("held by another process"), "{error:#}");
    }

    #[tokio::test]
    async fn an_exported_identity_stops_until_imported_on_its_new_host() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        {
            let perspective = Perspective::open(&paths, config(WG)).unwrap();
            perspective.speak("before the move").await.unwrap();
        }
        let error = Perspective::import_on(&paths, config(WG), "host-b").err().expect("not exported");
        assert!(format!("{error:#}").contains("never exported"), "{error:#}");

        let handoff = Perspective::export_to(&paths, config(WG), "host-b").unwrap();
        assert_eq!(handoff["event_id"], 3);
        let error = Perspective::open(&paths, config(WG)).err().expect("handed off");
        assert!(format!("{error:#}").contains("exported to host"), "{error:#}");
        let error = Perspective::import_on(&paths, config(WG), "host-c").err().expect("wrong host");
        assert!(format!("{error:#}").contains("not to"), "{error:#}");

        let arrival = Perspective::import_on(&paths, config(WG), "host-b").unwrap();
        assert_eq!(arrival["prev_hash"], handoff["event_hash"]);
        let moved = Perspective::open(&paths, config(WG)).expect("speaks on the new host");
        let spoken = moved.speak("after the move").await.unwrap();
        assert_eq!(spoken["envelope"]["seq"], 5);
        drop(moved);
        let error = Perspective::import_on(&paths, config(WG), "host-b").err().expect("already live");
        assert!(format!("{error:#}").contains("never exported"), "{error:#}");
    }

    #[tokio::test]
    async fn the_reads_answer_any_origin_and_speaking_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let app = with_routes(axum::Router::new(), Perspective::open(&paths(dir.path()), config(WG)).unwrap());
        let read = axum::http::Request::get("/api/perspective/head")
            .header("origin", "https://other.example")
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.clone().oneshot(read).await.unwrap();
        assert_eq!(res.status(), 200);
        assert_eq!(res.headers()["access-control-allow-origin"], "*");
        assert!(res.headers().get("access-control-allow-credentials").is_none());
        let speak = axum::http::Request::post("/api/perspective/speak")
            .header("origin", "https://other.example")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(r#"{"text":"hi"}"#))
            .unwrap();
        let res = app.oneshot(speak).await.unwrap();
        assert!(res.headers().get("access-control-allow-origin").is_none());
    }

    #[test]
    fn host_labels_are_plain() {
        assert!(valid_host("vps-2.3tched"));
        assert!(!valid_host(""));
        assert!(!valid_host("a b"));
        assert!(!valid_host(&"a".repeat(65)));
    }

    #[tokio::test]
    async fn identity_metadata_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let app = with_routes(axum::Router::new(), Perspective::open(&paths(dir.path()), config(WG)).unwrap());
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
