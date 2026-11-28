//! One-use admission for the provider-only threetched generation path.
//!
//! A chat turn registers the exact authored SID1 and requested route before
//! opening the loopback WebSocket. The root-owned gateway must then bind its
//! Lungs connection to that same identity, prepare the same route, and consume
//! the admission immediately before provider egress. Tokens are random,
//! bounded, short lived, process local, and never identity credentials.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

use crate::identity_receiver::VerifiedSid1;
use crate::runtime::VerifiedCaller;

const MAX_ADMISSIONS: usize = 128;
const MAX_CREDENTIAL_BYTES: usize = 16 * 1024;
const MAX_NATIVE_SESSION_BYTES: usize = 256;
const MAX_AGENT_ALIAS_BYTES: usize = 128;
const MAX_ROUTE_LABEL_BYTES: usize = 256;
const REGISTERED_TTL: Duration = Duration::from_secs(30);
const PREPARED_TTL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdmissionState {
    Registered,
    Prepared,
    Acknowledged,
}

struct Admission {
    credential_sha256: [u8; 32],
    identity: VerifiedSid1,
    native_session_id: String,
    agent_alias: String,
    expected_provider: Option<String>,
    expected_model: Option<String>,
    selected_provider: Option<String>,
    selected_model: Option<String>,
    state: AdmissionState,
    expires_at: Instant,
}

static ADMISSIONS: OnceLock<Mutex<HashMap<String, Admission>>> = OnceLock::new();

fn registry() -> &'static Mutex<HashMap<String, Admission>> {
    ADMISSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_registry() -> Result<std::sync::MutexGuard<'static, HashMap<String, Admission>>> {
    registry()
        .lock()
        .map_err(|_| anyhow::anyhow!("native generation admission registry is unavailable"))
}

fn prune_expired(admissions: &mut HashMap<String, Admission>, now: Instant) {
    admissions.retain(|_, admission| admission.expires_at > now);
}

fn credential_wire(encoded: &str) -> Result<Vec<u8>> {
    ensure!(
        !encoded.is_empty()
            && encoded.len() <= MAX_CREDENTIAL_BYTES.saturating_mul(2)
            && !encoded.contains('=')
            && encoded
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')),
        "native generation SID1 metadata is invalid"
    );
    let wire = URL_SAFE_NO_PAD
        .decode(encoded)
        .context("native generation SID1 metadata is invalid")?;
    ensure!(
        !wire.is_empty() && wire.len() <= MAX_CREDENTIAL_BYTES,
        "native generation SID1 metadata exceeds its bound"
    );
    Ok(wire)
}

fn credential_digest(wire: &[u8]) -> [u8; 32] {
    Sha256::digest(wire).into()
}

fn valid_native_session(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_NATIVE_SESSION_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_agent_alias(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_AGENT_ALIAS_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn valid_route_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ROUTE_LABEL_BYTES
        && !value.chars().any(char::is_control)
}

fn canonical_token(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|token| token.to_string() == value)
}

fn validate_selection(provider: &str, model: &str) -> Result<()> {
    ensure!(
        valid_route_label(provider) && valid_route_label(model),
        "native generation selection is invalid"
    );
    Ok(())
}

/// Keeps an unconsumed admission live only for this bridge turn.
pub(crate) struct NativeGenerationTicket {
    token: String,
    identity_session: String,
}

impl NativeGenerationTicket {
    pub(crate) fn token(&self) -> &str {
        &self.token
    }

    pub(crate) fn identity_session(&self) -> &str {
        &self.identity_session
    }
}

impl Drop for NativeGenerationTicket {
    fn drop(&mut self) {
        if let Ok(mut admissions) = registry().lock() {
            admissions.remove(&self.token);
        }
    }
}

/// Register one exact authenticated chat turn before any gateway ACK.
pub(crate) async fn register(
    credential: &str,
    native_session_id: &str,
    agent_alias: &str,
    expected_provider: Option<&str>,
    expected_model: Option<&str>,
) -> Result<NativeGenerationTicket> {
    ensure!(
        valid_native_session(native_session_id) && valid_agent_alias(agent_alias),
        "native generation route is invalid"
    );
    if let Some(provider) = expected_provider {
        ensure!(
            valid_route_label(provider),
            "native generation provider is invalid"
        );
    }
    if let Some(model) = expected_model {
        ensure!(
            valid_route_label(model),
            "native generation model is invalid"
        );
    }

    let wire = credential_wire(credential)?;
    let identity = crate::identity_receiver::verify_sid1(&wire, "grpc")
        .await
        .context("native generation identity is no longer current")?;
    let identity_session = identity.claims().session_id.clone();
    ensure!(
        uuid::Uuid::parse_str(&identity_session)
            .is_ok_and(|session| session.to_string() == identity_session),
        "native generation identity session is invalid"
    );

    let token = uuid::Uuid::new_v4().to_string();
    let now = Instant::now();
    let mut admissions = lock_registry()?;
    prune_expired(&mut admissions, now);
    ensure!(
        admissions.len() < MAX_ADMISSIONS,
        "native generation admission capacity is exhausted"
    );
    let previous = admissions.insert(
        token.clone(),
        Admission {
            credential_sha256: credential_digest(&wire),
            identity,
            native_session_id: native_session_id.to_owned(),
            agent_alias: agent_alias.to_owned(),
            expected_provider: expected_provider.map(str::to_owned),
            expected_model: expected_model.map(str::to_owned),
            selected_provider: None,
            selected_model: None,
            state: AdmissionState::Registered,
            expires_at: now + REGISTERED_TTL,
        },
    );
    ensure!(previous.is_none(), "native generation admission token collision");
    Ok(NativeGenerationTicket {
        token,
        identity_session,
    })
}

/// Verify the root gateway's kernel-bound identity and pin its resolved route.
pub(crate) async fn prepare(
    token: &str,
    credential: &str,
    native_session_id: &str,
    agent_alias: &str,
    provider: &str,
    model: &str,
    caller: &VerifiedCaller,
) -> Result<()> {
    ensure!(
        canonical_token(token)
            && valid_native_session(native_session_id)
            && valid_agent_alias(agent_alias),
        "native generation admission request is invalid"
    );
    validate_selection(provider, model)?;
    let wire = credential_wire(credential)?;
    let forwarded = crate::identity_receiver::verify_sid1(&wire, "grpc")
        .await
        .context("native generation identity is no longer current")?;
    ensure!(
        caller.claims() == forwarded.claims(),
        "native generation Lungs binding differs from the forwarded identity"
    );

    let now = Instant::now();
    let mut admissions = lock_registry()?;
    prune_expired(&mut admissions, now);
    let admission = admissions
        .get_mut(token)
        .context("native generation admission is absent or expired")?;
    ensure!(
        admission.state == AdmissionState::Registered
            && admission.credential_sha256 == credential_digest(&wire)
            && admission.identity.claims() == forwarded.claims()
            && admission.native_session_id == native_session_id
            && admission.agent_alias == agent_alias
            && admission
                .expected_provider
                .as_deref()
                .is_none_or(|expected| expected == provider)
            && admission
                .expected_model
                .as_deref()
                .is_none_or(|expected| expected == model),
        "native generation admission does not match the prepared route"
    );
    admission.selected_provider = Some(provider.to_owned());
    admission.selected_model = Some(model.to_owned());
    admission.state = AdmissionState::Prepared;
    admission.expires_at = now + PREPARED_TTL;
    Ok(())
}

/// Confirm that the bridge accepted the gateway's exact prepared-route ACK.
/// A JSON frame alone never advances this state.
pub(crate) fn acknowledge(
    token: &str,
    native_session_id: &str,
    agent_alias: &str,
    provider: &str,
    model: &str,
) -> Result<()> {
    ensure!(
        canonical_token(token)
            && valid_native_session(native_session_id)
            && valid_agent_alias(agent_alias),
        "native generation acknowledgment is invalid"
    );
    validate_selection(provider, model)?;
    let now = Instant::now();
    let mut admissions = lock_registry()?;
    prune_expired(&mut admissions, now);
    let admission = admissions
        .get_mut(token)
        .context("native generation admission is absent or expired")?;
    ensure!(
        admission.state == AdmissionState::Prepared
            && admission.native_session_id == native_session_id
            && admission.agent_alias == agent_alias
            && admission.selected_provider.as_deref() == Some(provider)
            && admission.selected_model.as_deref() == Some(model),
        "native generation acknowledgment does not match the prepared route"
    );
    admission.state = AdmissionState::Acknowledged;
    admission.expires_at = now + PREPARED_TTL;
    Ok(())
}

/// Consume the bridge-acknowledged route exactly once immediately before
/// provider egress.
pub(crate) fn commit(
    token: &str,
    native_session_id: &str,
    agent_alias: &str,
    provider: &str,
    model: &str,
    caller: &VerifiedCaller,
) -> Result<()> {
    ensure!(
        canonical_token(token)
            && valid_native_session(native_session_id)
            && valid_agent_alias(agent_alias),
        "native generation commit is invalid"
    );
    validate_selection(provider, model)?;
    let now = Instant::now();
    let mut admissions = lock_registry()?;
    prune_expired(&mut admissions, now);
    let admission = admissions
        .get(token)
        .context("native generation admission is absent or expired")?;
    ensure!(
        admission.state == AdmissionState::Acknowledged
            && admission.identity.claims() == caller.claims()
            && admission.native_session_id == native_session_id
            && admission.agent_alias == agent_alias
            && admission.selected_provider.as_deref() == Some(provider)
            && admission.selected_model.as_deref() == Some(model),
        "native generation commit does not match the acknowledged route"
    );
    admissions.remove(token);
    Ok(())
}
