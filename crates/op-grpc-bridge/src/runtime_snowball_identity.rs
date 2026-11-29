//! Public identity metadata for Snowball ledger edges and identity rows.
//!
//! Source: the identity owner's committed sled record, converted to the
//! sealed `ContainerIdentitySled` shape and passed through the shared schema
//! filter with that record's generated schema (declared, non-secret fields
//! only). From that view only public values are kept, and the two
//! cryptographic ones are reduced to digests: the WireGuard public key to a
//! `blake3:` fingerprint, the sealed SID1 envelope to a `blake3:` reference.
//! No private key, secret, token or credential bytes reach an edge.
//!
//! The bridge core asks while it holds its commit lock, so lookups only read
//! a cache; a miss is filled by a background read of the identity store
//! (never under the core lock) and the edge carries the scope's own
//! principal/session until then.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::Result;
use op_cozo_store::CozoGraphShuttle;
use op_plugins::state_plugins::identity_sled::ContainerIdentitySled;
use serde_json::Value;

use crate::core::snowball_edges::PublicIdentity;
use crate::core::{BridgeCore, StateScope};

struct Cache {
    store: Arc<CozoGraphShuttle>,
    host_session: Option<String>,
    known: RwLock<HashMap<String, PublicIdentity>>,
    loading: Mutex<HashSet<String>>,
}

fn host_session() -> Option<String> {
    ["OP_BRIDGE_LEDGER_SESSION_ID", "OP_IDENTITY_SESSION_ID", "IDENTITY_SLED_HOST_SESSION_ID"]
        .iter()
        .find_map(|name| std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()))
}

/// Schema-filtered public view of one session's committed sled.
pub(crate) fn public_identity(store: &CozoGraphShuttle, session: &str) -> Result<Option<PublicIdentity>> {
    let revision = store.read_identity_revision(session)?;
    let Some(record) = revision.record.as_ref() else { return Ok(None) };
    let sled = crate::runtime_identity::record_to_sled(record, revision.genesis.as_ref())?;
    Ok(Some(public_view(&sled)?))
}

fn public_view(sled: &ContainerIdentitySled) -> Result<PublicIdentity> {
    let schema = serde_json::to_value(schemars::schema_for!(ContainerIdentitySled))?;
    let view = op_state_store::schema_projection::filter_to_schema(&schema, &serde_json::to_value(sled)?);
    let text = |value: Option<&Value>| {
        value.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
    };
    let digest = |value: Option<&Value>| text(value).map(|s| format!("blake3:{}", blake3::hash(s.as_bytes())));
    Ok(PublicIdentity {
        principal_id: String::new(),
        session_id: text(view.get("session_id")),
        principal_kind: text(view.get("principal_kind")),
        instance_name: text(view.pointer("/instance/name")),
        alias: text(view.pointer("/org_relation/name")),
        wireguard_fingerprint: digest(view.get("wireguard_pubkey")),
        sealed_id_ref: digest(view.get("sealed_id")),
        genesis: text(view.get("genesis")),
        authority_scope: None,
        scope_class: String::new(),
    })
}

impl Cache {
    fn lookup(self: &Arc<Self>, scope: &StateScope, actor: &str) -> Option<PublicIdentity> {
        let session = match scope {
            StateScope::Private { session_id, .. } => session_id.clone(),
            StateScope::Public => self.host_session.clone()?,
        };
        if let Some(found) = self.known.read().ok()?.get(&session) {
            let mut identity = found.clone();
            identity.principal_id = actor.to_owned();
            return Some(identity);
        }
        if self.loading.lock().ok()?.insert(session.clone()) {
            let cache = self.clone();
            std::thread::spawn(move || {
                match public_identity(&cache.store, &session) {
                    Ok(Some(identity)) => {
                        if let Ok(mut known) = cache.known.write() {
                            known.insert(session.clone(), identity);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!(%error, %session, "snowball edge identity lookup failed"),
                }
                if let Ok(mut loading) = cache.loading.lock() {
                    loading.remove(&session);
                }
            });
        }
        None
    }
}

/// Install the cache-backed source on the core.
pub(crate) fn install(core: &BridgeCore, store: Arc<CozoGraphShuttle>) -> Result<()> {
    let cache = Arc::new(Cache {
        store,
        host_session: host_session(),
        known: RwLock::new(HashMap::new()),
        loading: Mutex::new(HashSet::new()),
    });
    core.set_identity_source(Arc::new(move |scope: &StateScope, actor: &str| cache.lookup(scope, actor)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_view_keeps_only_public_identity_and_digests_keys() {
        let sled: ContainerIdentitySled = serde_json::from_value(serde_json::json!({
            "session_id": "2a2d9aa8-5468-309c-2db4-342221450de8",
            "wireguard_pubkey": "PUBKEYBASE64=",
            "sealed_id": "SID1.sealed-bytes",
            "principal_kind": "service",
            "genesis": "ab".repeat(32),
        })).unwrap();
        let identity = public_view(&sled).unwrap();
        let encoded = serde_json::to_string(&identity).unwrap();
        assert!(!encoded.contains("PUBKEYBASE64") && !encoded.contains("sealed-bytes"));
        assert!(identity.wireguard_fingerprint.as_deref().unwrap().starts_with("blake3:"));
        assert!(identity.sealed_id_ref.as_deref().unwrap().starts_with("blake3:"));
        assert_eq!(identity.principal_kind.as_deref(), Some("service"));
    }
}
