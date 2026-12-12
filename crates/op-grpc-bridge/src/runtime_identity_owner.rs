//! Fresh-runtime identity owners. Cozo owns revisions; identity alone publishes
//! the paired metadata/credential generation. Native observations and guards are
//! carried to the enclosing durable terminal, never synthesized from arguments.
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::{Arc, LazyLock, Mutex, Weak, atomic::{AtomicBool, Ordering}}};
use anyhow::{Context as _, ensure};
use base64::Engine as _;
use op_core::projection_shm::{self, CredentialPublication};
use op_cozo_store::{CozoGraphShuttle, GenesisInputsRecord, IdentityCompareExchange, IdentityIntent,
    IdentityRecoverySnapshot, IdentityRevision, IdentitySledRecord, SessionEventRecord};
use op_plugins::state_plugins::{identity_sled::{ContainerIdentitySled, IdentitySledState,
    RECORD_FORMAT, SCHEMA_CONTENT_HASH, SessionEvent}, incus::{IncusInstance, IncusPlugin,
    IncusRootRepairBackend, IncusState, IdentitySessionPowerState}};
use serde_json::Value as JsonValue;
use crate::{core::{BackendProjection, BackendStateUpdate, StateScope},
    runtime::{BackendContext, BackendOutcome, Runtime, RuntimeError, VerifiedCaller},
    identity_binding::{configured_chatbot_key, control_plane_chatbot_session_id,
        identity_instance_matches, identity_session_binding_matches, validate_sled,
        CONTROL_PLANE_CHATBOT_CONTAINER, RESERVED_CHATBOT_CONTAINER},
    runtime_identity::record_to_sled};

#[path = "runtime_identity_root.rs"] mod root_repair;
#[path = "runtime_identity_clean.rs"] mod clean_provision;
#[path = "runtime_identity_physical.rs"] mod physical_root;
#[path = "runtime_identity_seed.rs"] mod seed_provision;
#[path = "runtime_identity_delete.rs"] mod delete_provision;
#[path = "runtime_identity_human.rs"] mod human;
#[path = "runtime_identity_rename.rs"] mod rename;
#[path = "runtime_identity_native.rs"] pub(crate) mod native_attachment;
#[path = "runtime_identity_upgrade.rs"] mod native_upgrade;
#[path = "runtime_identity_lxd.rs"] pub(crate) mod lxd_subsidiary;
#[path = "runtime_identity_exec.rs"] mod guest_exec;

const MAX_EVENTS_IN_STATE: usize = 256;
const MAX_HISTORY_LIMIT: usize = 4096;
const OWN_IDENTITY_READ_CAPABILITY: &str = "cap.identity.sled.self.read@v1";

pub(crate) fn supports(plugin: &str, method: &str) -> bool {
    match plugin {
        "identity_sled" => matches!(method, "execute_in_owned_container" | "upgrade_own_native_root" | "prepare_container" | "rename_container" | "get_identity" | "get_own_identity"
            | "inspect_own_root_repair_preflight" | "write_identity" | "inspect_identity_inventory"
            | "refresh_credential" | "provision_container" | "inspect_provision_preflight"
            | "delete_provision_record" | "repair_own_root" | "migrate_own_physical_root"
            | "inspect_own_physical_root_migration_preflight" | "attach_btrfs_device"
            | "touch_session" | "record_session_event" | "get_session_history"),
        "human_principal" => matches!(method, "register_key" | "revoke_key" | "set_alias"
            | "resolve_key" | "get_principal" | "list_principals"),
        _ => false,
    }
}

#[derive(Default)]
struct NativeLifetime {
    effect: AtomicBool,
    guards: Mutex<Vec<Box<dyn Send + Sync>>>,
    observed: Mutex<Vec<BackendProjection>>,
    identity: Mutex<Option<projection_shm::ProjectionCommit>>,
}
struct IdentitySledStore {
    cozo: Arc<CozoGraphShuttle>,
    lifetime: Arc<NativeLifetime>,
    allow_pending_rename: bool,
}
impl IdentitySledStore {
    fn mark_effect(&self) { self.lifetime.effect.store(true, Ordering::Release); }
    async fn lifecycle_lock(&self, session: &str) -> Arc<tokio::sync::Mutex<()>> {
        static LOCKS: LazyLock<Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
        let mut locks = LOCKS.lock().expect("identity locks poisoned");
        locks.retain(|_, lock| lock.strong_count() != 0);
        if let Some(lock) = locks.get(session).and_then(Weak::upgrade) { return lock; }
        let lock = Arc::new(tokio::sync::Mutex::new(()));
        locks.insert(session.into(), Arc::downgrade(&lock));
        lock
    }
}
struct NativeOwner {
    runtime: Runtime,
    caller: VerifiedCaller,
    plugin: String,
    method: String,
    operation_id: String,
    request_event_id: u64,
    request_event_hash: String,
    lifetime: Arc<NativeLifetime>,
}
impl NativeOwner {
    fn retain(&self, guard: impl Send + Sync + 'static) {
        self.lifetime.guards.lock().expect("native guards poisoned").push(Box::new(guard));
    }
    fn require_actor(&self, principal: &str) -> anyhow::Result<()> {
        ensure!(principal == self.caller.principal_id, "identity caller mismatch");
        Ok(())
    }
    async fn revalidate(&self) -> anyhow::Result<()> {
        self.runtime.authorize_nested(&self.caller, &self.plugin, &self.method).await?;
        if self.plugin == "identity_sled" {
            let pinned = strict_identity_contract()?;
            let admitted = self.runtime.catalog().plugin("identity_sled").context("identity plugin absent")?;
            ensure!(pinned.schema_hash == admitted.schema_hash
                && admitted.sealed_schema_json.as_deref() == Some(pinned.blob.schema_json.as_str()),
                "identity native owner and runtime catalog differ");
        }
        Ok(())
    }
    async fn verify_own(&self, sled: &ContainerIdentitySled) -> anyhow::Result<()> {
        self.revalidate().await?;
        verify_own_binding(&self.caller, sled)?;
        let wire = self.runtime.identity_wire(&self.caller).await?;
        crate::sid1_checks::match_bound_session(&wire, sled, "grpc", now()).map_err(anyhow::Error::msg)?;
        ensure!(self.caller.sealed_identity.as_deref() == sled.sealed_id.as_deref(),
            "original caller credential no longer matches identity");
        // Inactive is power policy, not credential revocation.
        seed_provision::target_key_is_registered(&sled.wireguard_pubkey).await
    }
    async fn observe_incus(&self, snapshot: &IncusState) -> anyhow::Result<()> {
        let updates = project_native(&self.runtime, &self.caller, "incus", serde_json::to_value(snapshot)?)?;
        let mut observed = self.lifetime.observed.lock().expect("native observations poisoned");
        observed.retain(|projection| projection.plugin_id != "incus");
        observed.extend(updates);
        Ok(())
    }
    async fn commit_identity_intent<T, F>(&self, operation_id: String, commit: F)
        -> anyhow::Result<T>
    where T: Send + 'static,
        F: FnOnce(Option<&[u8]>) -> anyhow::Result<(Option<simd_json::OwnedValue>, T)> + Send + 'static,
    {
        self.revalidate().await?;
        let runtime = self.runtime.clone();
        let lifetime = self.lifetime.clone();
        tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let directory = runtime.catalog_dir();
            let pinned = crate::sealed_schema_reader::read_manifest_pinned_schema_document(directory, "identity_sled")?;
            crate::method_contract_admission::admit_compiled_state_contract(&pinned, "identity_sled")?;
            pinned.schema.validate_public_state_policy()?;
            let state_dir = projection_shm::shm_state_dir();
            ensure!(projection_shm::pending_identity_publication_in(&state_dir)?.is_none(),
                "identity publication requires exact startup recovery");
            let expected = state_value(&runtime.identity_store().read_identity_recovery_state(MAX_EVENTS_IN_STATE)?)?;
            let bytes = projection_shm::read_credential_projection_bytes_in(&state_dir, "identity_sled")?
                .context("identity credential projection absent")?;
            ensure!(serde_json::from_slice::<JsonValue>(&bytes)? == serde_json::to_value(&expected)?,
                "durable identity owner differs from committed credentials");
            let group = std::env::var("OP_IDENTITY_PROJECTION_GROUP").unwrap_or_else(|_| "secrets".into());
            let gid = nix::unistd::Group::from_name(&group)?.context("credential reader group absent")?.gid.as_raw();
            lifetime.effect.store(true, Ordering::Release);
            let publication = projection_shm::commit_identity_projection_durable_in(&state_dir, gid, &operation_id, |previous| {
                ensure!(previous == Some(bytes.as_slice()), "identity credential generation changed before CAS");
                let (state, durable) = commit(previous)?;
                let current = crate::sealed_schema_reader::read_manifest_pinned_schema_document(directory, "identity_sled")?;
                ensure!(current.schema_hash == pinned.schema_hash && current.blob.schema_json == pinned.blob.schema_json,
                    "identity seal changed during native publication");
                let pair = state.map(|private| -> anyhow::Result<_> {
                    let public = op_plugins::state_plugins::identity_sled::identity_metadata_projection(&private)?;
                    // Validate the wire projection separately; the scalar metadata owner remains unchanged.
                    pinned.schema.project_public_state(&public)?;
                    Ok((simd_json::to_vec(&public)?, simd_json::to_vec(&private)?))
                }).transpose()?;
                Ok((pair, durable))
            })?;
            match publication {
                CredentialPublication::Committed { projection, durable } => {
                    *lifetime.identity.lock().expect("identity receipt poisoned") = Some(projection);
                    Ok(durable)
                }
                CredentialPublication::Pending { operation_id, error, .. } =>
                    Err(error.context(format!("identity publication {operation_id} requires exact startup recovery"))),
            }
        }).await.context("identity publication owner failed")?
    }
    async fn mint_identity_genesis_stamp(&self, session_id: &str, public_key: &str, expires_at: i64)
        -> anyhow::Result<GenesisStamp> {
        ensure!(self.method == "provision_container", "credential minting requires explicit provision");
        let key = canonical_key(public_key)?;
        ensure!(op_identity::session::derive_session_id(public_key) == session_id && expires_at >= 0,
            "invalid provision identity anchor");
        // The decoy terminates WireGuard and may issue the identity (IID1).
        // When one is present this owner verifies and adopts it instead of
        // minting locally; it never falls back to a local mint after a
        // present blob fails verification.
        if let Some(claims) = issued_identity_claims(session_id, public_key, expires_at)? {
            return Ok(GenesisStamp {
                sealed_id: claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?,
                claims,
            });
        }
        let events = self.runtime.core().journal_events(&self.caller.private_scope(), self.request_event_id, self.request_event_id)?;
        let event = events.into_iter().next().context("durable provision attempt is absent")?;
        ensure!(event.event_id == self.request_event_id && event.event_hash == self.request_event_hash,
            "provision attempt receipt differs");
        let head_timestamp = event.timestamp.seconds;
        let chain_head = hex::decode(&event.event_hash)?;
        ensure!(matches!(chain_head.len(), 16 | 32), "invalid arrival chain digest");
        let catalog = crate::sealed_schema_reader::read_manifest_pinned_catalog(self.runtime.catalog_dir())?;
        ensure!(catalog.plugins.contains_key("identity_sled"), "identity plugin is not sealed");
        let catalog_hash: [u8;32] = hex::decode(&catalog.catalog_hash)?.try_into()
            .map_err(|_| anyhow::anyhow!("invalid identity arrival catalog hash"))?;
        let arrival = now();
        let genesis = op_identity::session_genesis::mint_genesis(&key, &chain_head, head_timestamp, &catalog_hash, arrival);
        let bindings = crate::identity_nextdns::NextDnsBindings::from_env()?;
        let claims = op_identity::sealed_id::SealedId {
            principal_id: op_identity::session::derive_principal_id(public_key),
            principal_kind: "wireguard-principal".into(), session_id: session_id.into(),
            wireguard_pubkey: public_key.into(), session_genesis: hex::encode(genesis),
            trace_id: hex::encode(uuid::Uuid::new_v4().as_bytes()), schema_version: RECORD_FORMAT,
            issued_at: arrival, expires_at, arrival_timestamp: arrival,
            chain_head_at_arrival: event.event_hash, catalog_hash_at_arrival: catalog.catalog_hash,
            head_timestamp_at_arrival: head_timestamp, transport_scope: "dbus,grpc,mcp,mqtt".into(),
            nextdns: bindings.get(public_key).cloned(),
        };
        Ok(GenesisStamp { sealed_id: claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?, claims })
    }
}
struct GenesisStamp { sealed_id: String, claims: op_identity::sealed_id::SealedId }

const DEFAULT_ISSUED_IDENTITY_PATH: &str = "/agent/user/issued_identity.iid1";

/// Verify a decoy-issued identity (standard-base64 IID1) for exactly this
/// session, key and term against the decoy trust store.
fn verify_issued_claims(issued: &str, trust_store: &[u8], session_id: &str, public_key: &str,
    expires_at: i64) -> anyhow::Result<op_identity::sealed_id::SealedId> {
    use op_identity::issued_identity::{IssuedIdentity, parse_trust_store};
    let wire = base64::engine::general_purpose::STANDARD.decode(issued.trim())
        .context("issued identity is not standard base64")?;
    let issued = IssuedIdentity::verify(&wire, &parse_trust_store(trust_store)?, public_key)?;
    ensure!(issued.sealed.session_id == session_id, "issued identity is for a different session");
    ensure!(issued.sealed.schema_version == RECORD_FORMAT && issued.sealed.expires_at == expires_at,
        "issued identity has a different record format or term");
    Ok(issued.sealed)
}

/// The decoy-issued claims at `OP_ISSUED_IDENTITY_PATH`, if a blob is present.
fn issued_identity_claims(session_id: &str, public_key: &str, expires_at: i64)
    -> anyhow::Result<Option<op_identity::sealed_id::SealedId>> {
    let path = std::env::var("OP_ISSUED_IDENTITY_PATH").unwrap_or_else(|_| DEFAULT_ISSUED_IDENTITY_PATH.into());
    let issued = match std::fs::read_to_string(&path) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {path}")),
    };
    let trust_path = std::env::var("OP_DECOY_TRUST_STORE")
        .unwrap_or_else(|_| crate::oracle_assertion::DEFAULT_DECOY_TRUST_STORE.into());
    let trust = std::fs::read(&trust_path).with_context(|| format!("reading {trust_path}"))?;
    verify_issued_claims(&issued, &trust, session_id, public_key, expires_at).map(Some)
}

/// This container's own decoy-issued identity for `public_key`, checked as
/// startup adoption checks it: the IID1 verifies against the decoy trust store
/// for exactly this key's session, and an installed `sealed_id` must be the
/// same identity. `None` when no IID1 is installed.
pub(crate) fn own_issued_identity(public_key: &str)
    -> anyhow::Result<Option<op_identity::sealed_id::SealedId>> {
    canonical_key(public_key)?;
    let session = op_identity::session::derive_session_id(public_key);
    let Some(claims) = issued_identity_claims(&session, public_key, 0)? else { return Ok(None) };
    let inline = claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?;
    let installed_path = std::env::var("OP_ISSUED_SEALED_ID_PATH").unwrap_or_else(|_| "/agent/user/sealed_id".into());
    match std::fs::read_to_string(&installed_path) {
        Ok(installed) => ensure!(installed.trim() == inline, "installed sealed_id differs from the decoy-issued identity"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("reading {installed_path}")),
    }
    Ok(Some(claims))
}

/// Startup adoption of this container's own decoy-issued identity.
///
/// The sled is not durable; `sealed_id` is its persistence. When the sled has
/// no record for the container's own key, verify the decoy-issued IID1 (and the
/// installed `sealed_id`, if any) and commit it as a fresh `service` record.
/// The key also gets its human-principal registration (the registry the door
/// verifies against). Never overwrites a record or a deletion tombstone; an
/// existing record must carry the same SID1. Returns whether a record was
/// committed. The own key is `OP_IDENTITY_OWN_WIREGUARD_PUBKEY`, else the
/// configured control-plane chatbot key.
pub(crate) fn adopt_issued_identity_at_startup(cozo: &CozoGraphShuttle) -> anyhow::Result<bool> {
    let Some(key) = ["OP_IDENTITY_OWN_WIREGUARD_PUBKEY", "OP_CONTROL_PLANE_CHATBOT_WIREGUARD_PUBKEY"]
        .iter().find_map(|name| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
    else { return Ok(false) };
    canonical_key(&key)?;
    let session = op_identity::session::derive_session_id(&key);
    let Some(claims) = issued_identity_claims(&session, &key, 0)? else { return Ok(false) };
    let inline = claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?;
    let installed_path = std::env::var("OP_ISSUED_SEALED_ID_PATH").unwrap_or_else(|_| "/agent/user/sealed_id".into());
    match std::fs::read_to_string(&installed_path) {
        Ok(installed) => ensure!(installed.trim() == inline, "installed sealed_id differs from the decoy-issued identity"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("reading {installed_path}")),
    }
    let registry = crate::human_principal_registry::store().context("human principal store unavailable")?;
    match registry.get_human_principal_by_pubkey(&key)? {
        Some(record) => ensure!(record.revoked_at == 0
            && record.principal_id == op_identity::session::derive_principal_id(&key), "own principal is revoked or rebound"),
        None => registry.put_human_principal(&op_cozo_store::HumanPrincipalRecord {
            principal_id: op_identity::session::derive_principal_id(&key), human_pubkey: key.clone(),
            display_alias: std::env::var("OP_IDENTITY_OWN_DISPLAY_ALIAS").unwrap_or_else(|_| "control-plane-chatbot".into()),
            registered_at: now(), revoked_at: 0 })?,
    }
    let expected = cozo.read_identity_revision(&session)?;
    if let Some(record) = &expected.record {
        ensure!(record.sealed_id == inline, "the sled holds a different identity than the decoy issued");
        return Ok(false);
    }
    ensure!(expected.revision == 0 && expected.operation_id.is_empty() && expected.genesis.is_none(),
        "issued identity cannot overwrite a deletion tombstone");
    let sled: ContainerIdentitySled = serde_json::from_value(serde_json::json!({
        "session_id": session, "wireguard_pubkey": key, "principal_kind": "service",
        "active": true, "expires_at": 0,
        "session_started_at": claims.arrival_timestamp, "last_seen_at": claims.arrival_timestamp,
        "schema_version": claims.schema_version, "genesis": claims.session_genesis,
        "trace_id": claims.trace_id, "sealed_id": inline,
        "arrival_timestamp": claims.arrival_timestamp,
        "chain_head_at_arrival": claims.chain_head_at_arrival,
        "catalog_hash_at_arrival": claims.catalog_hash_at_arrival,
        "head_timestamp_at_arrival": claims.head_timestamp_at_arrival
    }))?;
    let operation = format!("adopt-issued-{}", uuid::Uuid::new_v4().simple());
    cozo.apply_identity_intent(&session, &operation, IdentityIntent::CompareExchange(Box::new(IdentityCompareExchange {
        expected, record: Some(sled_to_record(&sled)?), genesis: Some(sled_to_genesis(&sled)) })))?;
    Ok(true)
}

/// The explicitly selected configured host human, or `None` when no
/// initialization is requested. `OP_LOCAL_HUMAN_INITIALIZE_SESSION` must name
/// exactly the configured session, which must derive from the configured key,
/// as must the configured principal.
fn local_human_selection(lookup: impl Fn(&str) -> Option<String>) -> anyhow::Result<Option<(String, String)>> {
    let value = |name: &str| lookup(name).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let Some(selected) = value("OP_LOCAL_HUMAN_INITIALIZE_SESSION") else { return Ok(None) };
    let key = value("OP_LOCAL_HUMAN_WIREGUARD_PUBKEY")
        .context("initialization requires the configured host human key")?;
    canonical_key(&key)?;
    let session = op_identity::session::derive_session_id(&key);
    ensure!(selected == session
        && value("OP_LOCAL_HUMAN_SESSION_ID").as_deref() == Some(session.as_str())
        && value("OP_LOCAL_HUMAN_PRINCIPAL_ID").as_deref()
            == Some(op_identity::session::derive_principal_id(&key).as_str()),
        "initialization requires the explicitly selected configured host human");
    Ok(Some((session, key)))
}
/// Explicit local-human selection consumes the Decoy-issued volume import
/// performed earlier in startup. Missing/failed imports never mint a second
/// host identity or overwrite a revocation tombstone.
pub(crate) fn initialize_configured_local_human_at_startup(
    cozo: &CozoGraphShuttle, catalog_dir: &std::path::Path, _head: Option<(String, i64)>,
) -> anyhow::Result<bool> {
    let Some((session, key)) = local_human_selection(|name| std::env::var(name).ok())? else {
        return Ok(false)
    };
    let catalog = crate::sealed_schema_reader::read_manifest_pinned_catalog(catalog_dir)?;
    ensure!(catalog.plugins.contains_key("identity_sled"), "identity plugin is not sealed");
    validate_imported_human(&cozo.read_identity_revision(&session)?, &key)?;
    Ok(false)
}

fn validate_imported_human(revision: &IdentityRevision, key: &str) -> anyhow::Result<()> {
    let sled = revision_sled(revision)?
        .context("configured human must first import its exact Decoy-issued identity volume")?;
    ensure!(sled.wireguard_pubkey == key && sled.session_id == op_identity::session::derive_session_id(key)
        && sled.principal_kind.as_deref() == Some("human") && sled.is_anchored() && sled.sealed_id.is_some(),
        "configured human imported identity is absent, unanchored or rebound");
    validate_sled(&sled)
}

#[cfg(test)]
mod local_human_tests {
    const KEY: &str = "wNhmhGDpdkScmSdcHnzhr/1vmTIL5wxLXcve/jwk9xE=";

    fn env(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.clone())
    }
    fn configured(selected: &str) -> Vec<(&'static str, String)> {
        vec![("OP_LOCAL_HUMAN_INITIALIZE_SESSION", selected.into()),
            ("OP_LOCAL_HUMAN_WIREGUARD_PUBKEY", KEY.into()),
            ("OP_LOCAL_HUMAN_SESSION_ID", op_identity::session::derive_session_id(KEY)),
            ("OP_LOCAL_HUMAN_PRINCIPAL_ID", op_identity::session::derive_principal_id(KEY))]
    }

    #[test]
    fn initialization_requires_the_explicitly_selected_configured_human() {
        let session = op_identity::session::derive_session_id(KEY);
        assert!(super::local_human_selection(env(vec![])).unwrap().is_none());
        assert_eq!(super::local_human_selection(env(configured(&session))).unwrap(),
            Some((session.clone(), KEY.to_owned())));
        assert!(super::local_human_selection(env(configured("b0c777e3-0955-cd8b-3d01-ca12998cae28"))).is_err());
        for drop in ["OP_LOCAL_HUMAN_WIREGUARD_PUBKEY", "OP_LOCAL_HUMAN_SESSION_ID", "OP_LOCAL_HUMAN_PRINCIPAL_ID"] {
            let pairs = configured(&session).into_iter().filter(|(name, _)| *name != drop).collect();
            assert!(super::local_human_selection(env(pairs)).is_err(), "{drop}");
        }
        let mut rebound = configured(&session);
        rebound[3].1 = "c9bdf32e-811d-2495-b688-277c9e5c4d36".into();
        assert!(super::local_human_selection(env(rebound)).is_err());
    }

    #[test]
    fn initialization_never_mints_an_absent_or_revoked_human() {
        let cozo = op_cozo_store::CozoGraphShuttle::new_in_memory().unwrap();
        let session = op_identity::session::derive_session_id(KEY);
        let absent = cozo.read_identity_revision(&session).unwrap();
        assert!(super::validate_imported_human(&absent, KEY).is_err());
        assert_eq!(cozo.read_identity_revision(&session).unwrap(), absent);
        let revoked = op_cozo_store::IdentityRevision {revision:3, operation_id:"revoked".into(), ..absent};
        assert!(super::validate_imported_human(&revoked, KEY).is_err());
    }
}

/// The container IS the identity; its sled is the pool volume
/// `identity-<session>` (provision-container.sh), mounted read-only in the
/// container at /agent/user and holding the decoy-issued IID1 and its SID1.
/// The volume is the source. This verifies each volume against the decoy
/// trust store and the container that carries its session and key, then
/// commits the Cozo identity record lungs binds by, or refreshes its
/// container binding. Cozo stays an index. Returns how many records changed.
pub(crate) async fn adopt_identity_volumes(cozo: Arc<CozoGraphShuttle>) -> anyhow::Result<usize> {
    let pool = std::env::var("OP_CONTAINER_POOL").unwrap_or_else(|_| "3tched-pool".into());
    let root = PathBuf::from(format!("/var/lib/incus/storage-pools/{pool}/custom"));
    let entries = match std::fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error).with_context(|| format!("reading {}", root.display())),
    };
    let trust_path = std::env::var("OP_DECOY_TRUST_STORE")
        .unwrap_or_else(|_| crate::oracle_assertion::DEFAULT_DECOY_TRUST_STORE.into());
    let trust = std::fs::read(&trust_path).with_context(|| format!("reading {trust_path}"))?;
    let native = op_plugins::state_plugins::incus::IncusRootRepairBackend::local();
    let mut changed = 0;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(session) = name.strip_prefix("default_identity-") else { continue };
        match adopt_identity_volume(&cozo, &native, &entry.path(), session, &trust).await {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, session, "identity volume not adopted"),
        }
    }
    Ok(changed)
}

async fn adopt_identity_volume(
    cozo: &Arc<CozoGraphShuttle>, native: &op_plugins::state_plugins::incus::IncusRootRepairBackend,
    dir: &std::path::Path, session: &str, trust: &[u8],
) -> anyhow::Result<bool> {
    let stored = std::fs::read_to_string(dir.join("session_id")).context("sled has no session_id")?;
    ensure!(stored.trim() == session, "sled session_id differs from its volume name");
    let names = native.instances_with_session(session).await?;
    let [name] = names.as_slice() else {
        anyhow::bail!("session {session} has {} containers, expected one", names.len())
    };
    let (metadata, _) = native.instance(name).await?;
    let instance = op_plugins::state_plugins::incus::IncusPlugin::instance_from_native_metadata(metadata.clone())?;
    ensure!(instance.instance_type == "container", "identity instance is not a container");
    let key = instance.config.as_ref()
        .and_then(|config| config.get("user.opdbus.wireguard_public_key")).cloned()
        .context("identity container carries no key")?;
    canonical_key(&key)?;
    ensure!(op_identity::session::derive_session_id(&key) == session, "identity key does not derive the session");
    if configured_chatbot_key().as_deref() != Some(key.as_str()) {
        let parent = metadata["config"]["user.opdbus.parent_principal_id"].as_str();
        native_attachment::validate_instance(&metadata, session, &key, parent)?;
    }
    let issued = std::fs::read_to_string(dir.join("issued_identity.iid1")).context("sled has no issued identity")?;
    let claims = verify_issued_claims(&issued, trust, session, &key, 0)?;
    let inline = claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?;
    let installed = std::fs::read_to_string(dir.join("sealed_id")).context("sled has no sealed_id")?;
    ensure!(installed.trim() == inline, "sled sealed_id differs from the decoy-issued identity");
    // The configured control-plane chatbot may be re-provisioned from @seed
    // under a new Incus UUID. Prove its previous native instance is gone
    // (neither its name nor its UUID exists) before the commit may rebind it.
    let previous_present = match chatbot_previous_instance(&cozo, &key, session)? {
        Some((name, uuid)) => Some(native.instance_name_or_uuid_present(&name, &uuid).await?),
        None => None,
    };
    let cozo = cozo.clone();
    tokio::task::spawn_blocking(move || commit_volume_identity(&cozo, &key, &claims, &inline, instance, previous_present, None)).await?
}

fn volume_actor_kind(chatbot: bool, declared: Option<&str>, parent: Option<&str>) -> anyhow::Result<&'static str> {
    if chatbot {
        ensure!(parent.is_none() && matches!(declared, None | Some("service")),
            "chatbot cannot acquire a subsidiary parent or human class");
        return Ok("service");
    }
    match (declared, parent) {
        (Some("service"), Some(parent)) if !parent.is_empty() => Ok("service"),
        (None | Some("human"), None) => Ok("human"),
        _ => anyhow::bail!("identity volume has an invalid actor class/parent binding"),
    }
}

/// The stored native name and UUID of the configured control-plane chatbot,
/// when this volume is that chatbot. Every other identity returns None.
fn chatbot_previous_instance(cozo: &CozoGraphShuttle, key: &str, session: &str)
    -> anyhow::Result<Option<(String, String)>> {
    if configured_chatbot_key().as_deref() != Some(key)
        || control_plane_chatbot_session_id().as_deref() != Some(session) {
        return Ok(None);
    }
    let expected = cozo.read_identity_revision(session)?;
    let Some(record) = expected.record.as_ref() else { return Ok(None) };
    let sled = crate::runtime_identity::record_to_sled(record, expected.genesis.as_ref())?;
    Ok(sled.instance.as_ref().and_then(|stored| {
        let uuid = stored.config.as_ref()?.get("volatile.uuid")?.clone();
        Some((stored.name.clone(), uuid))
    }))
}

/// The only exception to the startup UUID fence: the configured control-plane
/// chatbot key and session, a real UUID change, and proof that no instance
/// with the previous name or UUID still exists.
fn chatbot_rebind_allowed(key: &str, session: &str, configured_key: Option<&str>,
    configured_session: Option<&str>, old_uuid: Option<&str>, new_uuid: Option<&str>,
    previous_present: Option<bool>) -> bool {
    configured_key == Some(key) && configured_session == Some(session)
        && old_uuid.is_some_and(|old| !old.is_empty()) && new_uuid.is_some_and(|new| !new.is_empty())
        && old_uuid != new_uuid && previous_present == Some(false)
}

fn commit_volume_identity(
    cozo: &CozoGraphShuttle, key: &str, claims: &op_identity::sealed_id::SealedId, inline: &str,
    instance: op_plugins::state_plugins::incus::IncusInstance,
    chatbot_previous_present: Option<bool>,
    admitted_subsidiary: Option<op_plugins::state_plugins::identity_sled::OrgRelation>,
) -> anyhow::Result<bool> {
    let session = claims.session_id.clone();
    let config = instance.config.as_ref().context("identity native configuration absent")?;
    let parent = config.get("user.opdbus.parent_principal_id").map(String::as_str);
    let kind = volume_actor_kind(configured_chatbot_key().as_deref() == Some(key),
        config.get("user.opdbus.principal_kind").map(String::as_str), parent)?;
    let expected = cozo.read_identity_revision(&session)?;
    if parent.is_some() && admitted_subsidiary.is_none() {
        // Only the admitted parent-authorized native intent may create a child.
        let Some(record) = expected.record.as_ref() else { return Ok(false) };
        ensure!(record.principal_kind.as_deref() == Some("service")
            && cozo.read_clean_provision(&session)?.is_some(),
            "subsidiary needs its committed owner/provenance receipt");
    }
    let registry = crate::human_principal_registry::store().context("human principal store unavailable")?;
    let principal = op_identity::session::derive_principal_id(key);
    match registry.get_human_principal_by_pubkey(key)? {
        Some(record) => ensure!(record.revoked_at == 0 && record.principal_id == principal,
            "identity principal is revoked or rebound"),
        None => registry.put_human_principal(&op_cozo_store::HumanPrincipalRecord {
            principal_id: principal, human_pubkey: key.to_owned(), display_alias: instance.name.clone(),
            registered_at: now(), revoked_at: 0 })?,
    }
    let uuid_of = |instance: &op_plugins::state_plugins::incus::IncusInstance| {
        instance.config.as_ref().and_then(|config| config.get("volatile.uuid")).cloned()
    };
    if let Some(record) = &expected.record {
        ensure!(record.sealed_id == inline, "the Cozo index holds a different identity than the sled");
        let mut sled = crate::runtime_identity::record_to_sled(record, expected.genesis.as_ref())?;
        ensure!(record.wireguard_pubkey == key && record.principal_kind.as_deref() == Some(kind),
            "identity key or actor class changed");
        let mut reprovisioned = None;
        if let Some(stored) = &sled.instance {
            let same = stored.name == instance.name && uuid_of(stored).is_some()
                && uuid_of(stored) == uuid_of(&instance);
            if !same {
                let (old, new) = (uuid_of(stored), uuid_of(&instance));
                // A subsidiary's UUID was just pinned in its durable parent intent,
                // which only a proven-absent replacement can have cleared.
                let replaced = admitted_subsidiary.is_some() && stored.name == instance.name && new.is_some();
                ensure!(replaced || chatbot_rebind_allowed(key, &session, configured_chatbot_key().as_deref(),
                    control_plane_chatbot_session_id().as_deref(), old.as_deref(), new.as_deref(),
                    chatbot_previous_present),
                    "startup import cannot replace an existing native identity UUID");
                reprovisioned = Some((stored.name.clone(), old.unwrap_or_default(), new.unwrap_or_default()));
            }
        }
        let active = instance.status == "Running";
        if sled.active == active && sled.instance.as_ref() == Some(&instance) { return Ok(false) }
        sled.instance = Some(instance);
        sled.active = active;
        // A chatbot re-provision is its own durable revision; the operation id
        // names both native UUIDs so the identity history audits the swap.
        let operation = match &reprovisioned {
            Some((old_name, old, new)) => {
                tracing::warn!(session = %session, %old_name, new_name = %sled.instance.as_ref().map_or("", |bound| bound.name.as_str()), %old, %new,
                    "container re-provisioned under a new native UUID");
                if admitted_subsidiary.is_some() { format!("sled-subsidiary-reprovision-{old}-{new}") }
                else { format!("sled-chatbot-reprovision-{old}-{new}") }
            }
            None => format!("sled-rebind-{}", uuid::Uuid::new_v4().simple()),
        };
        let genesis = expected.genesis.clone();
        cozo.apply_identity_intent(&session, &operation, IdentityIntent::CompareExchange(Box::new(IdentityCompareExchange {
            expected, record: Some(sled_to_record(&sled)?), genesis })))?;
        return Ok(true);
    }
    ensure!(expected.revision == 0 && expected.operation_id.is_empty() && expected.genesis.is_none(),
        "an identity sled cannot overwrite a deletion tombstone");
    let mut sled: ContainerIdentitySled = serde_json::from_value(serde_json::json!({
        "session_id": session, "wireguard_pubkey": key, "principal_kind": kind,
        "active": instance.status == "Running", "expires_at": 0, "instance": instance,
        "session_started_at": claims.arrival_timestamp, "last_seen_at": claims.arrival_timestamp,
        "schema_version": claims.schema_version, "genesis": claims.session_genesis,
        "trace_id": claims.trace_id, "sealed_id": inline,
        "arrival_timestamp": claims.arrival_timestamp,
        "chain_head_at_arrival": claims.chain_head_at_arrival,
        "catalog_hash_at_arrival": claims.catalog_hash_at_arrival,
        "head_timestamp_at_arrival": claims.head_timestamp_at_arrival
    }))?;
    sled.org_relation = admitted_subsidiary;
    let operation = format!("sled-adopt-{}", uuid::Uuid::new_v4().simple());
    cozo.apply_identity_intent(&session, &operation, IdentityIntent::CompareExchange(Box::new(IdentityCompareExchange {
        expected, record: Some(sled_to_record(&sled)?), genesis: Some(sled_to_genesis(&sled)) })))?;
    Ok(true)
}

#[cfg(test)]
mod chatbot_rebind_tests {
    use super::chatbot_rebind_allowed as allowed;
    const K: &str = "o/78l2auGGZdV+lnzOWZai6+gohTTo/pa10U9QOr1Dk=";
    const S: &str = "2a2d9aa8-5468-309c-2db4-342221450de8";
    const OLD: &str = "03a17769-53a8-4ae8-95de-e151c5377396";
    const NEW: &str = "b781ea28-ca79-4e94-a78a-3632ca9b1f6e";

    #[test]
    fn only_the_configured_chatbot_with_its_old_instance_gone_rebinds() {
        assert!(allowed(K, S, Some(K), Some(S), Some(OLD), Some(NEW), Some(false)));
        // Old name or UUID still present, or presence unknown.
        assert!(!allowed(K, S, Some(K), Some(S), Some(OLD), Some(NEW), Some(true)));
        assert!(!allowed(K, S, Some(K), Some(S), Some(OLD), Some(NEW), None));
        // Any other identity, or no configured chatbot.
        assert!(!allowed("other", S, Some(K), Some(S), Some(OLD), Some(NEW), Some(false)));
        assert!(!allowed(K, "other", Some(K), Some(S), Some(OLD), Some(NEW), Some(false)));
        assert!(!allowed(K, S, None, Some(S), Some(OLD), Some(NEW), Some(false)));
        assert!(!allowed(K, S, Some(K), None, Some(OLD), Some(NEW), Some(false)));
        // Missing or unchanged UUIDs.
        assert!(!allowed(K, S, Some(K), Some(S), None, Some(NEW), Some(false)));
        assert!(!allowed(K, S, Some(K), Some(S), Some(OLD), None, Some(false)));
        assert!(!allowed(K, S, Some(K), Some(S), Some(OLD), Some(OLD), Some(false)));
        assert!(!allowed(K, S, Some(K), Some(S), Some(""), Some(NEW), Some(false)));
    }
}

#[cfg(test)]
mod issued_identity_tests {
    use base64::Engine as _;
    use ed25519_dalek::SigningKey;
    use op_identity::issued_identity::{IssueRequest, IssuedIdentity};
    const KEY: &str = "wNhmhGDpdkScmSdcHnzhr/1vmTIL5wxLXcve/jwk9xE=";

    #[test]
    fn adopts_only_a_signed_identity_for_this_session_key_and_term() {
        let signer = SigningKey::from_bytes(&[5u8; 32]);
        let wire = IssuedIdentity::issue(&signer, "decoy-t", IssueRequest {
            wireguard_pubkey: KEY, catalog_hash_hex: &"ab".repeat(32), nextdns: op_identity::sealed_id::NextDnsContext { profile_id: "689ec7".into(), device_name: "test".into() },
            schema_version: super::RECORD_FORMAT, now: 1_800_000_000 }).unwrap().to_wire().unwrap();
        let issued = base64::engine::general_purpose::STANDARD.encode(wire);
        let trust = |key: &SigningKey| format!(r#"{{"decoy_keys":{{"decoy-t":"{}"}}}}"#,
            base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes())).into_bytes();
        let session = op_identity::session::derive_session_id(KEY);
        let claims = super::verify_issued_claims(&issued, &trust(&signer), &session, KEY, 0).unwrap();
        assert_eq!(claims.session_id, session);
        assert!(super::verify_issued_claims(&issued, &trust(&signer), "other", KEY, 0).is_err());
        assert!(super::verify_issued_claims(&issued, &trust(&signer), &session, KEY, 60).is_err());
        let other = SigningKey::from_bytes(&[6u8; 32]);
        assert!(super::verify_issued_claims(&issued, &trust(&other), &session, KEY, 0).is_err());
    }
}
fn apply_genesis_stamp(sled: &mut ContainerIdentitySled, stamp: &GenesisStamp) -> anyhow::Result<()> {
    ensure!(!sled.is_anchored() && sled.session_id == stamp.claims.session_id
        && sled.wireguard_pubkey == stamp.claims.wireguard_pubkey, "provision anchor cannot overwrite existing identity");
    ensure!(identity_session_binding_matches(sled)
        && stamp.claims.schema_version == sled.schema_version
        && stamp.claims.expires_at == sled.expires_at.unwrap_or(0),
        "provision credential requires the exact native binding and immutable term");
    sled.genesis = Some(stamp.claims.session_genesis.clone());
    sled.trace_id = stamp.claims.trace_id.clone();
    sled.sealed_id = Some(stamp.sealed_id.clone());
    sled.arrival_timestamp = stamp.claims.arrival_timestamp;
    sled.chain_head_at_arrival = stamp.claims.chain_head_at_arrival.clone();
    sled.catalog_hash_at_arrival = stamp.claims.catalog_hash_at_arrival.clone();
    sled.head_timestamp_at_arrival = stamp.claims.head_timestamp_at_arrival;
    Ok(())
}

fn project_native(runtime: &Runtime, caller: &VerifiedCaller, plugin: &str, state: JsonValue) -> anyhow::Result<Vec<BackendProjection>> {
    let pinned = crate::sealed_schema_reader::read_manifest_pinned_schema_document(runtime.catalog_dir(), plugin)?;
    let entry = runtime.catalog().plugin(plugin).context("native observation plugin absent")?;
    ensure!(entry.schema_hash == pinned.schema_hash, "native observation seal changed");
    pinned.schema.validate_public_state_policy()?;
    let public = pinned.schema.project_public_state(&simd_json::serde::to_owned_value(&state)?)?;
    let mut updates = Vec::with_capacity(2);
    if let Some(public) = public {
        updates.push(BackendProjection { plugin_id: plugin.into(), object_path: op_plugins::canonical::plugin_path(plugin),
            schema_hash: pinned.schema_hash.clone(), scope: StateScope::Public,
            state: BackendStateUpdate::Replace(serde_json::to_value(public)?) });
    }
    updates.push(BackendProjection { plugin_id: plugin.into(), object_path: op_plugins::canonical::plugin_path(plugin),
        schema_hash: pinned.schema_hash, scope: caller.private_scope(), state: BackendStateUpdate::Replace(state) });
    Ok(updates)
}

pub(crate) async fn dispatch(ctx: &BackendContext<'_>, plugin: &str, method: &str, args: &JsonValue)
    -> Result<BackendOutcome, RuntimeError> {
    if !supports(plugin, method) { return Err(RuntimeError::unsupported("unknown identity owner method")); }
    ctx.runtime.authorize_nested(ctx.caller, plugin, method).await?;
    let lifetime = Arc::new(NativeLifetime::default());
    let engine = NativeOwner { runtime: ctx.runtime.clone(), caller: ctx.caller.clone(), plugin: plugin.into(),
        method: method.into(), operation_id: ctx.operation_id.to_string(), request_event_id: ctx.request_event_id,
        request_event_hash: ctx.request_event_hash.clone(), lifetime: lifetime.clone() };
    let store = IdentitySledStore { cozo: ctx.runtime.identity_store().clone(), lifetime: lifetime.clone(),
        allow_pending_rename: matches!(method, "rename_container" | "delete_provision_record") };
    let result = if plugin == "human_principal" {
        human::dispatch(&engine, method, args).await
    } else {
        identity_method(&engine, &store, method, args).await
    };
    if result.is_err() && matches!(method, "repair_own_root" | "prepare_container" | "rename_container")
        && (lifetime.effect.load(Ordering::Acquire)
            || result.as_ref().err().and_then(|error| error.downcast_ref::<RuntimeError>())
                .is_some_and(RuntimeError::outcome_unknown)) {
        // Observe once after an uncertain native maintenance request. A failed
        // readback leaves the original error unknown, never an empty success.
        if let Ok(snapshot) = IncusRootRepairBackend::local().default_project_state().await {
            let _ = engine.observe_incus(&snapshot).await;
        }
    }
    let additional = std::mem::take(&mut *lifetime.observed.lock().expect("native observations poisoned"));
    let state = lifetime.identity.lock().expect("identity receipt poisoned").take()
        .map(BackendStateUpdate::IdentityPublished).unwrap_or(BackendStateUpdate::Unchanged);
    match result {
        Ok(result) => Ok(BackendOutcome { result, state,
            scope: ctx.caller.private_scope(), additional, guard: Some(Box::new(lifetime)) }),
        Err(error) => {
            let mut error = if lifetime.effect.load(Ordering::Acquire) { RuntimeError::unknown(error) }
                else { match error.downcast::<RuntimeError>() {
                    Ok(error) => error,
                    Err(error) => RuntimeError::before_effect(error),
                } };
            if !matches!(state, BackendStateUpdate::Unchanged) {
                error = error.with_state(state, ctx.caller.private_scope());
            }
            if !additional.is_empty() { error = error.with_additional(additional); }
            Err(error.with_guard(Box::new(lifetime)))
        }
    }
}

/// One identity SDK command: an admitted argv execution in the caller's own
/// container, inside the caller's current operation (not a nested operation,
/// which `Runtime::call` refuses once an execution is open). The caller keeps
/// needing its own exec grant, and the command's JSON stdout is the result.
pub(crate) async fn execute_in_callers_container(ctx: &BackendContext<'_>, label: &str, command: Vec<String>)
    -> Result<JsonValue, RuntimeError> {
    const PLUGIN: &str = "identity_sled";
    const METHOD: &str = "execute_in_owned_container";
    ctx.runtime.authorize_nested(ctx.caller, PLUGIN, METHOD).await?;
    let lifetime = Arc::new(NativeLifetime::default());
    let engine = NativeOwner { runtime: ctx.runtime.clone(), caller: ctx.caller.clone(), plugin: PLUGIN.into(),
        method: METHOD.into(), operation_id: ctx.operation_id.to_string(), request_event_id: ctx.request_event_id,
        request_event_hash: ctx.request_event_hash.clone(), lifetime: lifetime.clone() };
    let store = IdentitySledStore { cozo: ctx.runtime.identity_store().clone(), lifetime: lifetime.clone(),
        allow_pending_rename: false };
    let operation_id = uuid::Uuid::new_v4().to_string();
    let args = serde_json::json!({"operation_id": operation_id, "session_id": ctx.caller.session_id, "command": command});
    let output = identity_method(&engine, &store, METHOD, &args).await.map_err(|error| {
        if lifetime.effect.load(Ordering::Acquire) { RuntimeError::unknown(error) } else { RuntimeError::before_effect(error) }
    })?;
    let output: op_plugins::state_plugins::identity_sled::ExecuteInOwnedContainerOutput =
        serde_json::from_value(output).map_err(|error| RuntimeError::unknown(error.into()))?;
    if output.operation_id != operation_id || output.session_id != ctx.caller.session_id
        || output.stdout_truncated || output.stderr_truncated {
        return Err(RuntimeError::unknown(anyhow::anyhow!(
            "container result operation, identity or output bound changed")));
    }
    if output.exit_code != 0 {
        return Err(RuntimeError::unknown(anyhow::anyhow!(
            "{label} exited {} in the caller's container: {}", output.exit_code, output.stderr.trim())));
    }
    serde_json::from_str(output.stdout.trim())
        .context("container command did not print JSON")
        .map_err(RuntimeError::unknown)
}

struct VerifiedIdentityActor<'a> { actor_id: &'a str, session_id: &'a str, genesis: &'a str }
#[derive(Debug)]
struct DurableResult<T> { value: T, replayed: bool }
fn now() -> i64 { chrono::Utc::now().timestamp() }
fn arg_str<'a>(args: &'a JsonValue, name: &str) -> &'a str { args.get(name).and_then(JsonValue::as_str).unwrap_or("") }
fn canonical_key(key: &str) -> anyhow::Result<[u8;32]> {
    let raw = base64::engine::general_purpose::STANDARD.decode(key)?;
    ensure!(base64::engine::general_purpose::STANDARD.encode(&raw) == key, "noncanonical identity key");
    raw.try_into().map_err(|_| anyhow::anyhow!("identity key must contain 32 bytes"))
}
fn sled_to_record(sled: &ContainerIdentitySled) -> anyhow::Result<IdentitySledRecord> {
    validate_sled(sled)?;
    Ok(IdentitySledRecord {
        session_id: sled.session_id.clone(),
        wireguard_pubkey: sled.wireguard_pubkey.clone(),
        interface: sled.interface.clone(),
        peer_ip: sled.peer_ip.clone().unwrap_or_default(),
        mutation_index: i64::try_from(sled.mutation_index)?,
        session_genesis: sled.genesis.clone().unwrap_or_default(),
        trace_id: sled.trace_id.clone(),
        schema_version: i64::from(sled.schema_version),
        vector_id: sled.vector_id.clone(),
        sealed_id: sled.sealed_id.clone().unwrap_or_default(),
        principal_kind: sled.principal_kind.clone(),
        org_relation_json: sled
            .org_relation
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?
            .unwrap_or_default(),
        btrfs_device_json: sled
            .btrfs_device
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?
            .unwrap_or_default(),
        instance_json: sled
            .instance
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?
            .unwrap_or_default(),
        session_started_at: sled.session_started_at,
        last_seen_at: sled.last_seen_at,
        active: sled.active,
        expires_at: sled.expires_at.unwrap_or(0),
    })
}

fn sled_to_genesis(sled: &ContainerIdentitySled) -> GenesisInputsRecord {
    GenesisInputsRecord {
        session_id: sled.session_id.clone(),
        arrival_timestamp: sled.arrival_timestamp,
        chain_head_at_arrival: sled.chain_head_at_arrival.clone(),
        catalog_hash_at_arrival: sled.catalog_hash_at_arrival.clone(),
        head_timestamp_at_arrival: sled.head_timestamp_at_arrival,
        schema_content_hash: SCHEMA_CONTENT_HASH.trim().to_string(),
    }
}
fn event_from_record(row: &SessionEventRecord) -> anyhow::Result<SessionEvent> {
    anyhow::ensure!(row.seq >= 0, "negative durable session event sequence");
    Ok(SessionEvent {
        session_id: row.session_id.clone(),
        seq: u64::try_from(row.seq)?,
        kind: row.kind.clone(),
        subid: row.subid.clone(),
        content: row.content.clone(),
        created_at: row.created_at,
    })
}
fn state_value(snapshot: &IdentityRecoverySnapshot) -> anyhow::Result<simd_json::OwnedValue> {
    let mut sessions = HashSet::with_capacity(snapshot.identities.len());
    let mut sleds = Vec::with_capacity(snapshot.identities.len());
    for revision in &snapshot.identities {
        ensure!(sessions.insert(revision.session_id.as_str()), "duplicate durable identity revision");
        ensure!(revision.record.as_ref().is_none_or(|record| record.session_id == revision.session_id)
            && revision.genesis.as_ref().is_none_or(|genesis| genesis.session_id == revision.session_id),
            "durable identity revision owner mismatch");
        if let Some(sled) = revision_sled(revision)? { sleds.push(sled); }
    }
    sleds.sort_unstable_by(|a,b| a.session_id.cmp(&b.session_id));
    let events = snapshot.events.iter().map(event_from_record).collect::<anyhow::Result<Vec<_>>>()?;
    Ok(simd_json::serde::to_owned_value(IdentitySledState { sleds, events })?)
}
type SledCacheState = IdentitySledState;
fn strict_identity_contract()
-> anyhow::Result<crate::sealed_schema_reader::ManifestPinnedSchemaDocument> {
    let pinned = crate::sealed_schema_reader::read_manifest_pinned_schema_document(
        &crate::sealed_schema_reader::blob_catalog_dir_from_env(),
        "identity_sled",
    )?;
    crate::method_contract_admission::admit_compiled_state_contract(&pinned, "identity_sled")?;
    Ok(pinned)
}

fn same_identity_contract(
    expected: &crate::sealed_schema_reader::ManifestPinnedSchemaDocument,
) -> anyhow::Result<()> {
    let current = strict_identity_contract()?;
    anyhow::ensure!(
        current.schema_hash == expected.schema_hash
            && current.blob.schema_json == expected.blob.schema_json,
        "identity plugin seal changed during credential state access"
    );
    Ok(())
}

fn strict_private_state() -> anyhow::Result<SledCacheState> {
    let contract = strict_identity_contract()?;
    let state_dir = op_core::projection_shm::shm_state_dir();
    let bytes =
        op_core::projection_shm::read_credential_projection_bytes_in(&state_dir, "identity_sled")?
            .ok_or_else(|| anyhow::anyhow!("committed identity credential projection is absent"))?;
    same_identity_contract(&contract)?;
    let value: JsonValue = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(
        value.get("sleds").is_some_and(JsonValue::is_array),
        "identity sleds missing"
    );
    anyhow::ensure!(
        value.get("events").is_some_and(JsonValue::is_array),
        "identity events missing"
    );
    let state: SledCacheState = serde_json::from_value(value)?;
    let mut ids = HashSet::new();
    for sled in &state.sleds {
        anyhow::ensure!(
            ids.insert(sled.session_id.as_str()),
            "duplicate identity in SHM"
        );
        validate_sled(sled)?;
    }
    let mut events = HashSet::new();
    for event in &state.events {
        anyhow::ensure!(
            events.insert((event.session_id.as_str(), event.seq)),
            "duplicate event in SHM"
        );
    }
    Ok(state)
}

async fn preflight_native_identity_effect() -> anyhow::Result<()> {
    tokio::task::spawn_blocking(|| {
        let contract = strict_identity_contract()?;
        let state_dir = op_core::projection_shm::shm_state_dir();
        anyhow::ensure!(
            op_core::projection_shm::pending_identity_publication_in(&state_dir)?.is_none(),
            "identity publication is pending recovery; native lifecycle is blocked"
        );
        same_identity_contract(&contract)
    })
    .await?
}

async fn read_private_state() -> anyhow::Result<SledCacheState> {
    tokio::task::spawn_blocking(strict_private_state).await?
}
fn publication_value<T>(durable: DurableResult<T>) -> anyhow::Result<T> {
    tracing::debug!(replayed = durable.replayed, "identity native intent committed");
    Ok(durable.value)
}
async fn require_published_identity(store: &IdentitySledStore) -> anyhow::Result<()> {
    let cozo = store.cozo.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let published = strict_private_state()?;
        let actual = state_value(&cozo.read_identity_recovery_state(MAX_EVENTS_IN_STATE)?)?;
        ensure!(serde_json::to_value(published)? == serde_json::to_value(actual)?,
            "identity replay requires already committed native credentials");
        Ok(())
    }).await?
}
async fn commit_cas<T: Send + 'static>(
    engine: &NativeOwner,
    store: &IdentitySledStore,
    operation_id: String,
    session_id: String,
    expected: IdentityRevision,
    record: Option<IdentitySledRecord>,
    genesis: Option<GenesisInputsRecord>,
    value: T,
) -> anyhow::Result<T> {
    let cozo = store.cozo.clone();
    let publication = engine
        .commit_identity_intent(operation_id.clone(), move |_| {
            let committed = cozo.apply_identity_intent(
                &session_id,
                &operation_id,
                IdentityIntent::CompareExchange(Box::new(IdentityCompareExchange {
                    expected,
                    record,
                    genesis,
                })),
            )?;
            let snapshot = cozo.read_identity_recovery_state(MAX_EVENTS_IN_STATE)?;
            Ok((
                Some(state_value(&snapshot)?),
                DurableResult {
                    value,
                    replayed: committed.replayed,
                },
            ))
        })
        .await?;
    publication_value(publication)
}

async fn load_revision(
    store: &IdentitySledStore,
    session_id: &str,
) -> anyhow::Result<IdentityRevision> {
    let cozo = store.cozo.clone();
    let session_id = session_id.to_string();
    let allow_pending_rename = store.allow_pending_rename;
    tokio::task::spawn_blocking(move || {
        ensure!(allow_pending_rename || cozo.read_container_rename(&session_id)?
            .is_none_or(|journal| journal.committed_revision != 0),
            "identity has an unresolved native rename; reconcile its original operation before lifecycle effects");
        Ok::<_, anyhow::Error>(cozo.read_identity_revision(&session_id)?)
    })
    .await?
}

fn revision_sled(revision: &IdentityRevision) -> anyhow::Result<Option<ContainerIdentitySled>> {
    revision
        .record
        .as_ref()
        .map(|record| record_to_sled(record, revision.genesis.as_ref()))
        .transpose()
}
async fn commit_sled_update<T: Send + 'static>(
    engine: &NativeOwner,
    store: &IdentitySledStore,
    operation_id: String,
    expected: IdentityRevision,
    sled: ContainerIdentitySled,
    value: T,
) -> anyhow::Result<T> {
    let genesis = expected.genesis.clone();
    let record = sled_to_record(&sled)?;
    commit_cas(
        engine,
        store,
        operation_id,
        sled.session_id.clone(),
        expected,
        Some(record),
        genesis,
        value,
    )
    .await
}
fn verify_own_binding(caller: &VerifiedCaller, sled: &ContainerIdentitySled) -> anyhow::Result<()> {
    ensure!(sled.is_anchored() && sled.session_id == caller.session_id
        && sled.genesis.as_deref() == Some(caller.session_genesis.as_str())
        && sled.wireguard_pubkey == caller.claims().wireguard_pubkey
        && op_identity::session::derive_principal_id(&sled.wireguard_pubkey) == caller.principal_id
        && op_identity::session::derive_session_id(&sled.wireguard_pubkey) == sled.session_id,
        "verified caller does not own identity");
    Ok(())
}

fn redact_own_identity(identity: ContainerIdentitySled) -> anyhow::Result<JsonValue> {
    // Arbitrary Incus config, descriptions and device payloads may contain
    // credentials. Keep only the typed instance lifecycle/storage metadata.
    let instance = identity.instance.map(|instance| IncusInstance {
        name: instance.name,
        status: instance.status,
        instance_type: instance.instance_type,
        status_code: instance.status_code,
        storage_pool: instance.storage_pool,
        ..IncusInstance::default()
    });
    // An explicit allowlist also withholds future credential-bearing record
    // fields. This remains a projection of the existing typed identity output.
    Ok(serde_json::json!({"identity": {
        "session_id": identity.session_id,
        "wireguard_pubkey": identity.wireguard_pubkey,
        "principal_kind": identity.principal_kind,
        "mutation_index": identity.mutation_index,
        "genesis": identity.genesis,
        "trace_id": identity.trace_id,
        "schema_version": identity.schema_version,
        "btrfs_device": identity.btrfs_device,
        "instance": instance,
        "session_started_at": identity.session_started_at,
        "last_seen_at": identity.last_seen_at,
        "active": identity.active,
        "expires_at": identity.expires_at,
        "arrival_timestamp": identity.arrival_timestamp,
        "chain_head_at_arrival": identity.chain_head_at_arrival,
        "catalog_hash_at_arrival": identity.catalog_hash_at_arrival,
        "head_timestamp_at_arrival": identity.head_timestamp_at_arrival
    }}))
}

async fn own_identity_output(
    caller: &VerifiedCaller,
    sled: ContainerIdentitySled,
    grants: HashSet<String>,
) -> anyhow::Result<JsonValue> {
    ensure!(grants.contains(OWN_IDENTITY_READ_CAPABILITY),
        "own identity requires the exact self-read capability in the current snapshot");
    let mut held_capabilities: Vec<_> = grants.into_iter().map(JsonValue::String).collect();
    held_capabilities.sort_unstable_by(|left, right| left.as_str().cmp(&right.as_str()));
    let mut output = redact_own_identity(sled)?;
    output["principal_id"] = JsonValue::String(caller.principal_id.clone());
    output["held_capabilities"] = JsonValue::Array(held_capabilities);
    caller.authority.revalidate().await?;
    Ok(output)
}

pub(crate) struct IdentityRootStartGuard {
    should_start: bool,
    _legacy: Option<root_repair::RootStartGuard>,
    _physical: Option<physical_root::PhysicalRootGuard>,
    _clean: Option<clean_provision::CleanRootGuard>,
}

impl From<root_repair::RootStartGuard> for IdentityRootStartGuard {
    fn from(guard: root_repair::RootStartGuard) -> Self {
        Self {
            should_start: guard.should_start,
            _legacy: Some(guard),
            _physical: None,
            _clean: None,
        }
    }
}
impl From<physical_root::PhysicalRootGuard> for IdentityRootStartGuard {
    fn from(guard: physical_root::PhysicalRootGuard) -> Self {
        Self {
            should_start: guard.should_start,
            _legacy: None,
            _physical: Some(guard),
            _clean: None,
        }
    }
}
impl From<clean_provision::CleanRootGuard> for IdentityRootStartGuard {
    fn from(guard: clean_provision::CleanRootGuard) -> Self {
        Self { should_start: guard.should_start, _legacy: None, _physical: None, _clean: Some(guard) }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdentityStorageAttachment {
    /// Verify externally mounted storage before marking it logically attached.
    Attached,
}

type IdentityStorageVerifier = Arc<
    dyn Fn(IdentityStorageAttachment, &std::path::Path, &std::path::Path, &str) -> anyhow::Result<()>
        + Send
        + Sync,
>;

fn native_identity_storage_verifier() -> IdentityStorageVerifier {
    Arc::new(|_effect, device, mount, uuid| {
        op_network::btrfs::verify_identity_mount(device, mount, uuid)
            .context("identity storage must already be mounted by the external host provisioner or Incus; the bridge does not mount storage")
    })
}
async fn apply_identity_btrfs(
    sled: &mut ContainerIdentitySled,
    effect: IdentityStorageAttachment,
    effector: &IdentityStorageVerifier,
) -> anyhow::Result<()> {
    let Some(device) = sled.btrfs_device.clone() else {
        return Ok(());
    };
    anyhow::ensure!(
        !device.device_path.is_empty()
            && !device.mount_point.is_empty()
            && !device.btrfs_uuid.is_empty(),
        "registered identity filesystem binding is incomplete"
    );
    let path = PathBuf::from(device.device_path);
    let mount = PathBuf::from(device.mount_point);
    let uuid = device.btrfs_uuid;
    let effector = effector.clone();
    tokio::task::spawn_blocking(move || effector(effect, &path, &mount, &uuid)).await??;
    if let Some(device) = sled.btrfs_device.as_mut() {
        device.attached = matches!(effect, IdentityStorageAttachment::Attached);
    }
    Ok(())
}
async fn prepare_identity_root_start(
    store: &IdentitySledStore,
    expected: &IdentityRevision,
    sled: &mut ContainerIdentitySled,
    effector: &IdentityStorageVerifier,
) -> anyhow::Result<Option<IdentityRootStartGuard>> {
    if let Some(guard) = clean_provision::guard_start(store, expected, sled).await? {
        if let Some(device) = sled.btrfs_device.as_mut() { device.attached = true; }
        return Ok(Some(guard.into()));
    }
    let block_backed = sled
        .btrfs_device
        .as_ref()
        .is_some_and(|device| std::path::Path::new(&device.device_path).starts_with("/dev"));
    if block_backed {
        // Physical root guards may require this configured mount to exist.
        apply_identity_btrfs(sled, IdentityStorageAttachment::Attached, effector).await?;
    } else if let Some(device) = sled.btrfs_device.as_mut() {
        // Historical image-root guards require logical attachment while
        // verifying an externally prepared sprout. This provisional flag
        // remains local until all storage verification and readback succeed.
        device.attached = true;
    }
    let guard = if sled.instance.is_none() {
        None
    } else {
        match physical_root::guard_start(store, expected, sled).await? {
            Some(guard) => Some(IdentityRootStartGuard::from(guard)),
            None => match root_repair::guard_own_root_start(store, expected, sled).await? {
                Some(guard) => Some(IdentityRootStartGuard::from(guard)),
                None => seed_provision::guard_start(store, expected, sled)
                    .await?
                    .map(IdentityRootStartGuard::from),
            },
        }
    };
    if !block_backed {
        apply_identity_btrfs(sled, IdentityStorageAttachment::Attached, effector).await?;
    }
    Ok(guard)
}

async fn stored_session(session_id: &str) -> anyhow::Result<Option<ContainerIdentitySled>> {
    Ok(read_private_state().await?.sleds.into_iter().find(|sled| sled.session_id == session_id))
}
fn disclosed_identity(mut sled: ContainerIdentitySled, caller: &VerifiedCaller) -> anyhow::Result<JsonValue> {
    if sled.session_id == caller.session_id && sled.genesis.as_deref() == Some(caller.session_genesis.as_str()) {
        return Ok(serde_json::json!({"identity": sled}));
    }
    sled.sealed_id = None;
    redact_own_identity(sled)
}
async fn identity_method(engine: &NativeOwner, store: &IdentitySledStore, method: &str, args: &JsonValue)
    -> anyhow::Result<JsonValue> {
    engine.revalidate().await?;
    require_published_identity(store).await?;
    let actor = VerifiedIdentityActor { actor_id: &engine.caller.principal_id,
        session_id: &engine.caller.session_id, genesis: &engine.caller.session_genesis };
    match method {
        "upgrade_own_native_root" => native_upgrade::upgrade(engine, store, actor, arg_str(args, "plan_sha256")).await,
        "execute_in_owned_container" => guest_exec::execute(engine, store, args).await,
        "prepare_container" => prepare_container(engine, store, actor, args).await,
        "rename_container" => rename::rename(engine, store, serde_json::from_value(args.clone())?).await,
        "get_own_identity" => {
            ensure!(args.as_object().is_some_and(|args| args.is_empty()),
                "get_own_identity accepts no arguments");
            let sled = stored_session(&engine.caller.session_id).await?
                .context("identity session not found")?;
            engine.verify_own(&sled).await?;
            let grants = engine.runtime.current_grants(&engine.caller).await?;
            let output = own_identity_output(&engine.caller, sled, grants).await?;
            // Recheck the sealed method and current exact self-read grant after
            // the snapshot and serialization, not only the caller's credential.
            engine.revalidate().await?;
            Ok(output)
        }
        "get_identity" => {
            let target = if arg_str(args, "session_id").is_empty() {
                std::env::var("IDENTITY_SLED_HOST_SESSION_ID").ok().filter(|s| !s.trim().is_empty())
                    .context("host identity session is not configured")?.trim().to_owned()
            } else { arg_str(args, "session_id").into() };
            let sled = stored_session(&target).await?.context("identity session not found")?;
            engine.revalidate().await?;
            disclosed_identity(sled, &engine.caller)
        }
        "inspect_own_root_repair_preflight" => root_repair::inspect_own_root_repair_preflight(
            engine, store, actor.actor_id, actor.session_id, actor.genesis).await,
        "repair_own_root" => root_repair::repair_own_root(engine, store, actor,
            serde_json::from_value(args.clone())?, root_repair::capture_repair_seal()?, engine.operation_id.clone()).await,
        "migrate_own_physical_root" => physical_root::migrate(engine, store, actor, serde_json::from_value(args.clone())?).await,
        "inspect_own_physical_root_migration_preflight" => physical_root::preflight(engine, store, actor).await,
        "provision_container" | "inspect_provision_preflight" => {
            let input = seed_provision::ProvisionInput { wireguard_pubkey: arg_str(args, "wireguard_pubkey").into(),
                plan_sha256: arg_str(args, "plan_sha256").into(),
                creation_mode: serde_json::from_value(args.get("creation_mode").cloned()
                    .unwrap_or_else(|| serde_json::json!("replace_chatbot")))?,
                parent_principal_id: args.get("parent_principal_id").and_then(JsonValue::as_str).map(str::to_owned) };
            let result = clean_provision::provision(engine, store, actor, input,
                seed_provision::capture_method_seal(method)?, &engine.operation_id, method == "inspect_provision_preflight").await?;
            if method == "provision_container" {
                let mut result = result;
                let sled: ContainerIdentitySled = serde_json::from_value(result["identity"].clone())?;
                result["identity"] = disclosed_identity(sled, &engine.caller)?["identity"].take();
                Ok(result)
            } else { Ok(result) }
        }
        "delete_provision_record" => delete_provision::delete(engine, store, actor,
            serde_json::from_value(args.clone())?, seed_provision::capture_method_seal(method)?).await,
        "inspect_identity_inventory" => {
            let query: op_cozo_store::IdentityInventoryQuery = serde_json::from_value(args.clone())?;
            let cozo = store.cozo.clone();
            let result = tokio::task::spawn_blocking(move || cozo.inspect_identity_inventory(query)).await??;
            engine.revalidate().await?;
            Ok(serde_json::to_value(result)?)
        }
        "refresh_credential" => refresh_credential(engine, store).await,
        "write_identity" => {
            let key = arg_str(args, "wireguard_pubkey");
            canonical_key(key)?;
            let session = op_identity::session::derive_session_id(key);
            engine.retain(store.lifecycle_lock(&session).await.lock_owned().await);
            let expected = load_revision(store, &session).await?;
            let mut sled = revision_sled(&expected)?.context("explicit provision is required first")?;
            ensure!(sled.wireguard_pubkey == key && sled.is_anchored() && sled.sealed_id.is_some(),
                "write_identity cannot mint or replace a missing identity anchor");
            if let Some(value) = args.get("btrfs_device") {
                let supplied: Option<op_plugins::state_plugins::identity_sled::SledBtrfsDevice> = serde_json::from_value(value.clone())?;
                ensure!(supplied == sled.btrfs_device, "storage binding changes require the explicit native maintenance owner");
            }
            if let Some(interface) = args.get("interface").and_then(JsonValue::as_str) { sled.interface = interface.into(); }
            if let Some(peer_ip) = args.get("peer_ip") { sled.peer_ip = serde_json::from_value(peer_ip.clone())?; }
            sled.last_seen_at = now();
            sled.mutation_index = sled.mutation_index.checked_add(1).context("identity mutation index overflow")?;
            engine.revalidate().await?;
            let sled = commit_sled_update(engine, store, engine.operation_id.clone(), expected, sled.clone(), sled).await?;
            disclosed_identity(sled, &engine.caller)
        }
        "attach_btrfs_device" | "touch_session" => {
            lifecycle(engine, store, arg_str(args, "session_id"), method == "touch_session").await
        }
        "record_session_event" => {
            let session = arg_str(args, "session_id").to_owned();
            let kind = arg_str(args, "kind").to_owned();
            ensure!(!session.is_empty() && !kind.is_empty(), "session event owner and kind are required");
            engine.retain(store.lifecycle_lock(&session).await.lock_owned().await);
            ensure!(load_revision(store, &session).await?.record.is_some(), "identity session is absent");
            let cozo = store.cozo.clone();
            let subid = arg_str(args,"subid").to_owned();
            let content = arg_str(args,"content").to_owned();
            let target = session.clone();
            let publication = engine.commit_identity_intent(engine.operation_id.clone(), move |_| {
                let seq = cozo.append_session_event(&target, &kind, &subid, &content, now())?;
                let snapshot = cozo.read_identity_recovery_state(MAX_EVENTS_IN_STATE)?;
                Ok((Some(state_value(&snapshot)?), DurableResult { value: u64::try_from(seq)?, replayed: false }))
            }).await?;
            Ok(serde_json::json!({"session_id":session,"seq":publication_value(publication)?}))
        }
        "get_session_history" => {
            let session = arg_str(args,"session_id").to_owned();
            ensure!(!session.is_empty(), "history session is required");
            let requested = usize::try_from(args.get("limit").and_then(JsonValue::as_u64).unwrap_or(0))?;
            let limit = if requested == 0 { 100 } else { requested };
            ensure!(limit <= MAX_HISTORY_LIMIT, "identity history limit exceeded");
            let cozo = store.cozo.clone();
            let rows = tokio::task::spawn_blocking(move || cozo.list_session_events(&session, limit)).await??;
            engine.revalidate().await?;
            Ok(serde_json::json!({"events":rows.iter().map(event_from_record).collect::<anyhow::Result<Vec<_>>>()?}))
        }
        _ => anyhow::bail!("identity owner method was not admitted"),
    }
}

fn subsidiary_owner_matches(principal: &str, target: &ContainerIdentitySled, provenance: &JsonValue) -> bool {
    target.principal_kind.as_deref() == Some("service")
        && target.instance.as_ref().and_then(|instance| instance.config.as_ref())
            .and_then(|config| config.get("user.opdbus.parent_principal_id")).map(String::as_str) == Some(principal)
        && provenance["version"] == 5 && provenance["creation_mode"] == "create_subsidiary"
        && provenance["parent_principal_id"] == principal && provenance["caller_principal_id"] == principal
}

async fn admit_lifecycle_owner(engine: &NativeOwner, store: &IdentitySledStore,
    target: &ContainerIdentitySled) -> anyhow::Result<()> {
    seed_provision::target_key_is_registered(&target.wireguard_pubkey).await?;
    let caller = revision_sled(&load_revision(store, &engine.caller.session_id).await?)?
        .context("identity lifecycle caller is absent")?;
    engine.verify_own(&caller).await?;
    if target.session_id == caller.session_id {
        return engine.verify_own(target).await;
    }
    ensure!(caller.principal_kind.as_deref() == Some("human"),
        "a service may operate only its own identity");
    let principal = &engine.caller.principal_id;
    if configured_chatbot_key().as_deref() == Some(target.wireguard_pubkey.as_str()) {
        let document = crate::admission::read_grant_document()?;
        ensure!(crate::grant_document::chatbot_owner(&document).map_err(anyhow::Error::msg)?
            .is_some_and(|(owner, chatbot)| owner == *principal
                && chatbot == op_identity::session::derive_principal_id(&target.wireguard_pubkey)),
            "the configured chatbot requires its exact human owner");
        return Ok(());
    }
    let parent = target.instance.as_ref().and_then(|instance| instance.config.as_ref())
        .and_then(|config| config.get("user.opdbus.parent_principal_id"));
    ensure!(parent == Some(principal), "identity lifecycle target is not this human's subsidiary");
    let cozo = store.cozo.clone();
    let sid = target.session_id.clone();
    let receipt = tokio::task::spawn_blocking(move || cozo.read_clean_provision(&sid)).await??
        .context("subsidiary lifecycle provenance is absent")?;
    let provenance: JsonValue = serde_json::from_str(&receipt.provenance_json)?;
    ensure!(subsidiary_owner_matches(principal, target, &provenance),
        "subsidiary lifecycle parent differs from the admitted creation authority");
    Ok(())
}

async fn lifecycle(engine: &NativeOwner, store: &IdentitySledStore, session: &str, start: bool)
    -> anyhow::Result<JsonValue> {
    ensure!(!session.is_empty(), "identity lifecycle requires an exact target");
    engine.retain(store.lifecycle_lock(session).await.lock_owned().await);
    let expected = load_revision(store, session).await?;
    let mut sled = revision_sled(&expected)?.context("identity session is absent")?;
    ensure!(sled.is_anchored() && sled.sealed_id.is_some(), "identity lifecycle requires existing credentials");
    admit_lifecycle_owner(engine, store, &sled).await?;
    preflight_native_identity_effect().await?;
    let guard = prepare_identity_root_start(store, &expected, &mut sled, &native_identity_storage_verifier()).await?;
    let should_start = guard.as_ref().map(|g| g.should_start);
    if let Some(guard) = guard { engine.retain(guard); }
    ensure!(load_revision(store, session).await? == expected, "identity revision changed before lifecycle effect");
    engine.revalidate().await?;
    admit_lifecycle_owner(engine, store, &sled).await?;
    if start {
        if let Some(bound) = &sled.instance {
            ensure!(identity_instance_matches(&sled, bound), "native target differs from durable identity");
            let before = IncusRootRepairBackend::local().default_project_state().await?;
            let instance = before.instances.iter().find(|i| i.name == bound.name).context("native identity instance absent")?;
            ensure!(identity_instance_matches(&sled, instance), "native identity owner changed");
            let start_required = root_repair::decide_seeded_native_start(sled.active, &instance.status)?;
            ensure!(should_start.is_none_or(|expected| expected == start_required), "native lifecycle guard raced");
            let effect = if start_required {
                store.mark_effect();
                IncusPlugin::set_bound_identity_session_power_state(session, &bound.name, IdentitySessionPowerState::Running).await
            } else { Ok(()) };
            // A failed native request can still have taken effect. Observe once, never replay.
            let snapshot = IncusRootRepairBackend::local().default_project_state().await?;
            engine.observe_incus(&snapshot).await?;
            let observed = snapshot.instances.iter().find(|i| i.name == bound.name).context("native lifecycle readback absent")?;
            ensure!(identity_instance_matches(&sled, observed), "native identity owner changed during lifecycle");
            effect?;
            ensure!(observed.status == "Running", "native identity did not start");
            sled.active = true;
            // Re-verify the exact existing storage receipt, never invent a Running record.
            let verified = if let Some(instance) = clean_provision::observe_power(engine, store, &expected, &sled, "Running").await? {
                Some(instance)
            } else if let Some(instance) = physical_root::observe_power(engine, store, &expected, &sled, "Running").await? {
                Some(instance)
            } else if let Some(instance) = root_repair::observe_owned_power_effect(engine, store, &expected, &sled, "Running").await? {
                Some(instance)
            } else { seed_provision::observe_power(engine, store, &expected, &sled, "Running").await? };
            sled.instance = Some(verified.unwrap_or_else(|| observed.clone()));
        } else {
            ensure!(sled.principal_kind.as_deref() == Some("human"), "identity has no native or human binding");
            sled.active = true;
        }
    }
    admit_lifecycle_owner(engine, store, &sled).await?;
    sled.last_seen_at = now();
    sled.mutation_index = sled.mutation_index.checked_add(1).context("identity mutation index overflow")?;
    let result = commit_sled_update(engine, store, engine.operation_id.clone(), expected, sled.clone(), sled).await?;
    disclosed_identity(result, &engine.caller)
}

async fn refresh_credential(engine: &NativeOwner, store: &IdentitySledStore) -> anyhow::Result<JsonValue> {
    let session = &engine.caller.session_id;
    engine.retain(store.lifecycle_lock(session).await.lock_owned().await);
    let expected = load_revision(store, session).await?;
    let sled = revision_sled(&expected)?.context("refresh identity is absent")?;
    engine.verify_own(&sled).await?;
    ensure!(sled.principal_kind.as_deref() == Some("human") && sled.schema_version == RECORD_FORMAT
        && identity_session_binding_matches(&sled), "refresh requires a current anchored human identity");
    let old = sled.sealed_id.as_deref().context("authored credential is absent")?;
    let mut claims = op_identity::sealed_id::SealedId::from_inline_ref(old)
        .map_err(|error| anyhow::anyhow!("stored identity credential is invalid: {error}"))?;
    ensure!(matches!(claims.transport_scope.as_str(), "dbus,grpc,mcp" | "dbus,grpc,mcp,mqtt"),
        "stored transport scope is not refreshable");
    claims.transport_scope = "dbus,grpc,mcp,mqtt".into();
    claims.nextdns = crate::identity_nextdns::NextDnsBindings::from_env()?.get(&sled.wireguard_pubkey).cloned();
    crate::runtime_identity::validate_refresh_claims(engine.caller.claims(), &claims, now())?;
    let candidate = claims.to_inline_ref().map_err(|error| anyhow::anyhow!("seal identity: {error}"))?;
    if candidate == old {
        require_published_identity(store).await?;
        return Ok(serde_json::json!({"refreshed":false,"session_id":session,
            "transport_scope":claims.transport_scope,"sealed_id":old}));
    }
    let cozo = store.cozo.clone();
    let target = session.clone();
    let operation = engine.operation_id.clone();
    let expected_credential = candidate.clone();
    let publication = engine.commit_identity_intent(operation.clone(), move |_| {
        let committed = cozo.apply_identity_intent(&target, &operation,
            IdentityIntent::RefreshTransportCredential { expected: Box::new(expected), sealed_id: candidate })?;
        let snapshot = cozo.read_identity_recovery_state(MAX_EVENTS_IN_STATE)?;
        Ok((Some(state_value(&snapshot)?), DurableResult { value: (), replayed: committed.replayed }))
    }).await?;
    publication_value(publication)?;
    let published = stored_session(session).await?.context("refreshed credential publication is absent")?;
    ensure!(published.sealed_id.as_deref() == Some(expected_credential.as_str()) && published.genesis == sled.genesis,
        "refreshed credential does not match native publication");
    Ok(serde_json::json!({"refreshed":true,"session_id":session,
        "transport_scope":claims.transport_scope,"sealed_id":expected_credential}))
}

async fn prepare_container(engine: &NativeOwner, store: &IdentitySledStore,
    actor: VerifiedIdentityActor<'_>, args: &JsonValue) -> anyhow::Result<JsonValue> {
    let mode: op_plugins::state_plugins::identity_sled::ContainerCreationMode = serde_json::from_value(
        args.get("creation_mode").cloned().unwrap_or_else(|| serde_json::json!("replace_chatbot")))?;
    let parent = args.get("parent_principal_id").and_then(JsonValue::as_str);
    if mode != op_plugins::state_plugins::identity_sled::ContainerCreationMode::ReplaceChatbot {
        return native_attachment::prepare(engine, store, actor, args, mode, parent).await;
    }
    ensure!(parent.is_none(), "chatbot replacement has no parent authority");
    let key = arg_str(args, "wireguard_pubkey");
    canonical_key(key)?;
    let session = op_identity::session::derive_session_id(key);
    ensure!(configured_chatbot_key().as_deref() == Some(key)
        && control_plane_chatbot_session_id().as_deref() == Some(session.as_str()),
        "prepare is restricted to the configured service identity");
    engine.retain(store.lifecycle_lock(&session).await.lock_owned().await);
    seed_provision::admit(engine, store, actor.actor_id, actor.session_id, actor.genesis,
        &seed_provision::capture_method_seal("prepare_container")?).await?;
    seed_provision::target_key_is_registered(key).await?;
    preflight_native_identity_effect().await?;
    let operation = arg_str(args, "operation_id").to_owned();
    let cozo = store.cozo.clone();
    let records = tokio::task::spawn_blocking(move || cozo.native_creation_records()).await??;
    let (body, reserved_name) = if let Some(record) = records.iter().find(|record| record.request.operation_id == operation) {
        ensure!(record.request.owner_kind == "identity" && record.request.logical_target == session
            && record.request.actor_id == actor.actor_id && record.request.caller_session == actor.session_id
            && record.request.caller_genesis == actor.genesis,
            "prepare operation belongs to a different caller or target");
        (serde_json::from_str(&record.request.request_json)?, record.request.reserved_name.clone())
    } else {
        let revision = load_revision(store, &session).await?;
        ensure!(revision.record.is_none() && revision.genesis.is_none(),
            "existing identity binding must be retained or explicitly retired");
        let native = IncusRootRepairBackend::local().default_project_state().await?;
        ensure!(!native.instances.iter().any(|instance| instance.name == session
            || instance.name == crate::identity_binding::CONTROL_PLANE_CHATBOT_CONTAINER
            || instance.name == crate::identity_binding::RESERVED_CHATBOT_CONTAINER
            || instance.config.as_ref().is_some_and(|config| config.get("user.opdbus.session_id") == Some(&session))),
            "existing native identity must be retained or explicitly retired");
        (op_plugins::state_plugins::incus::identity_creation_body(&session, key).await?,
            Some(crate::identity_binding::RESERVED_CHATBOT_CONTAINER.to_owned()))
    };
    let (record, snapshot, replayed) = crate::runtime_creation::create_identity_container(
        &engine.runtime, &engine.caller, &operation, &session, body, reserved_name).await?;
    store.mark_effect();
    engine.observe_incus(&snapshot).await?;
    Ok(serde_json::json!({"session_id":session,"name":record.name,"native_uuid":record.native_uuid,
        "operation_id":record.request.operation_id,"phase":record.phase,"replayed":replayed}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn subsidiary_execution_and_start_require_the_same_parent_and_creation_receipt() {
        let mut target: ContainerIdentitySled = serde_json::from_value(serde_json::json!({
            "session_id":"child","wireguard_pubkey":"child-key","principal_kind":"service",
            "instance":{"name":"ID-1","type":"container","status":"Running",
                "config":{"user.opdbus.parent_principal_id":"parent"}}
        })).unwrap();
        let receipt = serde_json::json!({"version":5,"creation_mode":"create_subsidiary",
            "parent_principal_id":"parent","caller_principal_id":"parent"});
        assert!(super::subsidiary_owner_matches("parent", &target, &receipt));
        assert!(!super::subsidiary_owner_matches("other", &target, &receipt));
        let mut forged = receipt.clone(); forged["caller_principal_id"] = "other".into();
        assert!(!super::subsidiary_owner_matches("parent", &target, &forged));
        target.principal_kind = Some("human".into());
        assert!(!super::subsidiary_owner_matches("parent", &target, &receipt));
    }
    #[test]
    fn explicit_subsidiary_is_never_bootstrapped_as_a_human() {
        assert_eq!(super::volume_actor_kind(false, None, None).unwrap(), "human");
        assert_eq!(super::volume_actor_kind(true, None, None).unwrap(), "service");
        assert_eq!(super::volume_actor_kind(false, Some("service"), Some("parent")).unwrap(), "service");
        assert!(super::volume_actor_kind(false, Some("human"), Some("parent")).is_err());
        assert!(super::volume_actor_kind(false, Some("service"), None).is_err());
    }
    use super::*;
    use crate::runtime::CallerAuthority;
    use std::sync::atomic::AtomicI64;

    struct ProjectionAuthority {
        catalog: PathBuf,
        state: PathBuf,
        wire: Vec<u8>,
        principal: op_cozo_store::HumanPrincipalRecord,
        registered: AtomicBool,
        now: AtomicI64,
    }

    impl ProjectionAuthority {
        fn verify(&self) -> anyhow::Result<crate::identity_receiver::VerifiedSid1> {
            let bound = crate::identity_receiver::verify_in(
                &self.catalog, self.state.to_str().unwrap(), &self.wire, "grpc",
                self.now.load(Ordering::Acquire),
            )?;
            crate::identity_receiver::verify_registered_for_test(
                bound, self.registered.load(Ordering::Acquire).then(|| self.principal.clone()),
            )
        }
    }

    #[async_trait::async_trait]
    impl CallerAuthority for ProjectionAuthority {
        async fn revalidate(&self) -> anyhow::Result<()> { self.verify().map(|_| ()) }
    }

    struct OwnIdentityFixture {
        _directory: tempfile::TempDir,
        caller: VerifiedCaller,
        sled: ContainerIdentitySled,
        authority: Arc<ProjectionAuthority>,
    }

    fn own_identity_fixture() -> OwnIdentityFixture {
        let directory = tempfile::tempdir().unwrap();
        let catalog = directory.path().join("catalog");
        let state = directory.path().join("state");
        let key = base64::engine::general_purpose::STANDARD.encode([7u8; 32]);
        let claims = op_identity::sealed_id::SealedId {
            principal_id: op_identity::session::derive_principal_id(&key),
            principal_kind: "wireguard-principal".into(),
            session_id: op_identity::session::derive_session_id(&key),
            wireguard_pubkey: key, session_genesis: "genesis".into(), trace_id: "trace".into(),
            schema_version: RECORD_FORMAT, issued_at: 100, expires_at: 200,
            arrival_timestamp: 100, chain_head_at_arrival: "chain".into(),
            catalog_hash_at_arrival: "catalog".into(), head_timestamp_at_arrival: 99,
            transport_scope: "dbus,grpc,mcp,mqtt".into(), nextdns: None,
        };
        let inline = claims.to_inline_ref().unwrap();
        let sled: ContainerIdentitySled = serde_json::from_value(serde_json::json!({
            "session_id": claims.session_id, "wireguard_pubkey": claims.wireguard_pubkey,
            "principal_kind": "human", "genesis": claims.session_genesis,
            "trace_id": claims.trace_id, "schema_version": claims.schema_version,
            "expires_at": claims.expires_at, "arrival_timestamp": claims.arrival_timestamp,
            "chain_head_at_arrival": claims.chain_head_at_arrival,
            "catalog_hash_at_arrival": claims.catalog_hash_at_arrival,
            "head_timestamp_at_arrival": claims.head_timestamp_at_arrival,
            "sealed_id": inline
        })).unwrap();
        let schema = op_state::StatePlugin::schema(
            &op_plugins::state_plugins::identity_sled::IdentitySledPlugin::new(),
        ).unwrap();
        op_blob::BlobStore::open(&catalog).unwrap()
            .write(&op_blob::blobify_plugin_schema("identity_sled", schema)).unwrap();
        let private = serde_json::json!({"sleds": [&sled], "events": []});
        projection_shm::update_projection_with_credentials_in(
            state.to_str().unwrap(), "identity_sled", nix::unistd::getgid().as_raw(), |_| {
                Ok(Some((br#"{"sleds":[],"events":[]}"#.to_vec(), serde_json::to_vec(&private)?)))
            },
        ).unwrap();
        let authority = Arc::new(ProjectionAuthority {
            catalog, state, wire: claims.seal().unwrap(),
            principal: op_cozo_store::HumanPrincipalRecord {
                principal_id: claims.principal_id, human_pubkey: claims.wireguard_pubkey,
                display_alias: String::new(), registered_at: 1, revoked_at: 0,
            },
            registered: AtomicBool::new(true), now: AtomicI64::new(150),
        });
        let mut caller = VerifiedCaller::new(&authority.verify().unwrap(), authority.clone());
        caller.sealed_identity = Some(inline);
        OwnIdentityFixture { _directory: directory, caller, sled, authority }
    }

    fn own_grants() -> HashSet<String> {
        HashSet::from(["cap.identity.sled.self.read@v1".to_owned()])
    }

    #[tokio::test]
    async fn get_own_identity_binds_principal_and_sorted_exact_current_grants() {
        let fixture = own_identity_fixture();
        let document = serde_json::json!({
            "$GUEST": {"capabilities": ["cap.identity.sled.self.read@v1", "alpha.read"]},
            (fixture.caller.principal_id.clone()): {
                "capabilities": ["zeta.read", "alpha.read"], "groups": ["$GUEST"]
            },
            "foreign-principal": {"capabilities": ["identity_sled.write"]}
        });
        let grants = crate::grant_document::capabilities_for_principal(
            &document, &fixture.caller.principal_id,
        );
        verify_own_binding(&fixture.caller, &fixture.sled).unwrap();
        let redacted = redact_own_identity(fixture.sled.clone()).unwrap();
        let result = own_identity_output(&fixture.caller, fixture.sled, grants).await.unwrap();
        assert_eq!(result, serde_json::json!({
            "identity": redacted["identity"],
            "principal_id": fixture.caller.principal_id,
            "held_capabilities": ["alpha.read", "cap.identity.sled.self.read@v1", "zeta.read"]
        }));
        assert_ne!(result["principal_id"], result["identity"]["genesis"]);
        assert!(result["identity"].get("sealed_id").is_none());
        let schema = op_state::StatePlugin::schema(
            &op_plugins::state_plugins::identity_sled::IdentitySledPlugin::new(),
        ).unwrap();
        let output = serde_json::to_value(
            schema.methods["get_own_identity"].returns.as_ref().unwrap(),
        ).unwrap();
        jsonschema::Validator::new(&output).unwrap().validate(&result).unwrap();
    }

    #[tokio::test]
    async fn get_own_identity_requires_the_exact_self_read_grant_in_the_snapshot() {
        let fixture = own_identity_fixture();
        for grants in [
            HashSet::new(),
            HashSet::from(["identity_sled.read".to_owned()]),
            HashSet::from(["cap.identity.sled.*".to_owned()]),
        ] {
            let error = own_identity_output(&fixture.caller, fixture.sled.clone(), grants)
                .await.unwrap_err();
            assert!(error.to_string().contains("exact self-read capability"));
        }
    }

    #[tokio::test]
    async fn get_own_identity_rejects_expired_authority_after_a_grant_snapshot() {
        let fixture = own_identity_fixture();
        let grants = own_grants();
        fixture.authority.now.store(200, Ordering::Release);
        let error = own_identity_output(&fixture.caller, fixture.sled, grants).await.unwrap_err();
        assert!(error.to_string().contains("expired"));
    }

    #[tokio::test]
    async fn get_own_identity_rejects_absent_principal_authority_after_a_grant_snapshot() {
        let fixture = own_identity_fixture();
        let grants = own_grants();
        fixture.authority.registered.store(false, Ordering::Release);
        let error = own_identity_output(&fixture.caller, fixture.sled, grants).await.unwrap_err();
        assert!(error.to_string().contains("no registered principal"));
    }

    #[tokio::test]
    async fn get_own_identity_rejects_removed_committed_identity_after_a_grant_snapshot() {
        let fixture = own_identity_fixture();
        let grants = own_grants();
        projection_shm::update_projection_with_credentials_in(
            fixture.authority.state.to_str().unwrap(), "identity_sled",
            nix::unistd::getgid().as_raw(), |_| {
                let empty = br#"{"sleds":[],"events":[]}"#.to_vec();
                Ok(Some((empty.clone(), empty)))
            },
        ).unwrap();
        let error = own_identity_output(&fixture.caller, fixture.sled, grants).await.unwrap_err();
        assert!(error.to_string().contains("session was not found"));
    }

    #[test]
    fn get_own_identity_binding_rejects_arbitrary_targets_and_principal_substitution() {
        let fixture = own_identity_fixture();
        for field in ["session_id", "genesis", "wireguard_pubkey"] {
            let mut foreign = serde_json::to_value(&fixture.sled).unwrap();
            foreign[field] = serde_json::json!("foreign");
            let foreign = serde_json::from_value(foreign).unwrap();
            assert!(verify_own_binding(&fixture.caller, &foreign).is_err(), "{field} accepted");
        }
        let mut caller = fixture.caller.clone();
        caller.principal_id = "foreign-principal".into();
        assert!(verify_own_binding(&caller, &fixture.sled).is_err());
    }

    #[test]
    fn own_redaction_withholds_credentials_and_admin_output_keeps_its_existing_shape() {
        let fixture = own_identity_fixture();
        let mut sled = fixture.sled;
        sled.interface = "PRIVATE_INTERFACE_SENTINEL".into();
        sled.peer_ip = Some("PRIVATE_PEER_SENTINEL".into());
        sled.vector_id = "PRIVATE_VECTOR_SENTINEL".into();
        sled.instance = Some(IncusInstance {
            name: sled.session_id.clone(), status: "Stopped".into(),
            instance_type: "container".into(), status_code: Some(102),
            storage_pool: Some("identity-pool".into()),
            description: Some("PRIVATE_DESCRIPTION_SENTINEL".into()),
            image: Some("PRIVATE_IMAGE_SENTINEL".into()),
            profiles: vec!["PRIVATE_PROFILE_SENTINEL".into()],
            config: Some(HashMap::from([("user.secret".into(), "PRIVATE_CONFIG_SENTINEL".into())])),
            expanded_config: Some(HashMap::from([
                ("user.secret".into(), "PRIVATE_EXPANDED_CONFIG_SENTINEL".into()),
            ])),
            ..IncusInstance::default()
        });
        let output = redact_own_identity(sled.clone()).unwrap();
        assert_eq!(output["identity"]["instance"]["name"], sled.session_id);
        assert_eq!(output["identity"]["instance"]["status"], "Stopped");
        assert_eq!(output["identity"]["instance"]["storage_pool"], "identity-pool");
        assert!(output["identity"].get("sealed_id").is_none());
        let encoded = serde_json::to_string(&output).unwrap();
        assert!(!encoded.contains("PRIVATE_"));
        assert!(!encoded.contains(sled.sealed_id.as_deref().unwrap()));
        let admin = disclosed_identity(sled.clone(), &fixture.caller).unwrap();
        assert_eq!(admin, serde_json::json!({"identity": sled}));
        let mut foreign = fixture.caller;
        foreign.session_id = "foreign".into();
        assert_eq!(disclosed_identity(sled, &foreign).unwrap(), output);
    }
}
