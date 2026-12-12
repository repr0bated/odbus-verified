//! Edge / causal-link chain of the Snowball ledger, in the compliance store's
//! shape.
//!
//! The compliance app (`compliance-datasets-provenance`, served behind
//! `/compliance` on the door) keeps its graph in Cozo as two relations built
//! by one helper, `relation(name, "String", spec)` (key `id: String`, every
//! column optional, plus a trailing `extra: Json`):
//!
//! ```text
//! cc_relationships { id: String => type, from_id, to_id, source_document_id,
//!                    provenance: String?, confidence: Float?, extra: Json? }
//! cc_entities      { id: String => name, type, source_document_id,
//!                    version_id: String?, properties: Json?, extra: Json? }
//! ```
//!
//! with ids of the form `<prefix>_<sha256(...)[..24]>` (its `lnk_` ids). Each
//! Snowball ledger line carries one [`SnowballEdge`] with exactly the
//! `cc_relationships` columns, and the bridge folds one [`IdentityRow`] per
//! identity with exactly the `cc_entities` columns. Edges are a second hash
//! chain beside the keccak event chain: `edge_hash = sha256(body)` where the
//! body includes `prev_edge_hash`, the bound event id/hash, actor, point id and
//! the public identity. Replay recomputes every edge from its record and the
//! previous edge; any difference refuses the ledger.
//!
//! Edge kinds (`type`): `caused_by` (an outcome or execution checkpoint to the
//! attempt that caused it) and `follows` (to the previous event of the same
//! episode, or to the episode node for its first event).
//!
//! Qdrant point id: the compliance pipeline's derivation
//! (`scripts/vectorize/vectorize_compliance.py::point_id`, UUIDv5 under
//! namespace `3c1e2a7d-9f04-4b6a-8d21-5e7c0a9f2b6d`, parts joined by `|`)
//! with parts `["snowball_ledger", actor_id, session_id, event_hash]` —
//! the same shape as the ctl_plane_chatbot worker's
//! `scoped_record_point_id(kind, principal_id, session_id, record_id)`.
//! Host-scope events use session `host`. Known at write time.
//!
//! Every edge `extra`, identity and identity row is passed through the shared
//! schema filter (`op_state_store::schema_projection::filter_to_schema`) with
//! its own generated JSON Schema: only declared fields, never secrets.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) const EDGE_PROVENANCE: &str = "snowball-ledger:op-grpc-bridge-ledger-v1";
/// Actor recorded for bridge-internal events that name no principal.
pub(crate) const SYSTEM_ACTOR: &str = "system:op-grpc-bridge";
/// Edge-chain genesis; fixed forever.
pub(crate) fn edge_genesis_hash() -> String {
    sha256_hex(b"snowball-edge-genesis-v1")
}

/// `NAMESPACE` in `scripts/vectorize/vectorize_compliance.py`.
pub(crate) const COMPLIANCE_POINT_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x3c1e_2a7d_9f04_4b6a_8d21_5e7c_0a9f_2b6d);
/// Record kind of ledger events in the compliance point-id derivation.
pub(crate) const POINT_KIND: &str = "snowball_ledger";
/// Session part for host (public-scope) events.
pub(crate) const HOST_SESSION: &str = "host";

/// Compliance pipeline `point_id(*parts)`: UUIDv5 of the `|`-joined parts.
pub(crate) fn compliance_point_id(parts: &[&str]) -> uuid::Uuid {
    uuid::Uuid::new_v5(&COMPLIANCE_POINT_NAMESPACE, parts.join("|").as_bytes())
}

/// Qdrant point id (vector id) of one ledger event.
pub(crate) fn ledger_event_point_id(actor_id: &str, session_id: Option<&str>, event_hash: &str) -> uuid::Uuid {
    compliance_point_id(&[POINT_KIND, actor_id, session_id.unwrap_or(HOST_SESSION), event_hash])
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Compliance id convention: `<prefix>_<first 24 hex of sha256>`.
fn compliance_id(prefix: &str, hash_hex: &str) -> String {
    format!("{prefix}_{}", &hash_hex[..24])
}

pub(crate) fn event_node(event_hash: &str) -> String {
    format!("evt_{event_hash}")
}

pub(crate) fn episode_node(episode: &str) -> String {
    format!("eps_{episode}")
}

/// Public identity metadata only (no keys, secrets, tokens, credential bytes).
/// Fingerprints and references are digests of the public values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublicIdentity {
    /// Principal (actor) id.
    pub principal_id: String,
    /// Session id (the container's sled / identity).
    pub session_id: Option<String>,
    /// Actor class: `human` or `service`.
    pub principal_kind: Option<String>,
    /// Incus instance (container) name.
    pub instance_name: Option<String>,
    /// Organizational alias (org relation name), when set.
    pub alias: Option<String>,
    /// `blake3:` of the WireGuard public key (the public root, fingerprinted).
    pub wireguard_fingerprint: Option<String>,
    /// `blake3:` reference to the sealed SID1 envelope (never its bytes).
    pub sealed_id_ref: Option<String>,
    /// Session genesis anchor (public blake3 hex).
    pub genesis: Option<String>,
    /// Authority scope of the call (sealed capability id).
    pub authority_scope: Option<String>,
    /// `host` (public scope) or `container` (private session scope).
    pub scope_class: String,
}

/// `cc_relationships.extra` for a Snowball edge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EdgeExtra {
    /// sha256 of the edge body (this field empty) — the edge chain link.
    pub edge_hash: String,
    /// Previous edge's `edge_hash` (genesis for the first).
    pub prev_edge_hash: String,
    /// Bound ledger event.
    pub event_id: u64,
    pub event_hash: String,
    /// Deterministic Qdrant point id for this event's vector.
    pub point_id: String,
    /// Required actor (principal) id.
    pub actor_id: String,
    pub plugin_id: String,
    pub method: Option<String>,
    pub operation_id: Option<String>,
    pub identity: PublicIdentity,
}

/// One edge, with exactly the compliance `cc_relationships` columns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnowballEdge {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub from_id: String,
    pub to_id: String,
    /// The episode (scope key) the event belongs to.
    pub source_document_id: String,
    pub provenance: String,
    pub confidence: f64,
    pub extra: EdgeExtra,
}

/// What caused an event, decided from derived state before append and again
/// on replay.
pub(crate) enum Cause {
    /// Outcome or execution checkpoint of an attempt.
    CausedBy { attempt_hash: String },
    /// Previous event of the same episode (None: first of the episode).
    Follows { previous_hash: Option<String> },
}

pub(crate) struct EdgeInput<'a> {
    pub episode: &'a str,
    pub event_id: u64,
    pub event_hash: &'a str,
    pub actor_id: &'a str,
    pub plugin_id: &'a str,
    pub method: Option<&'a str>,
    pub operation_id: Option<&'a str>,
    pub cause: Cause,
    pub identity: PublicIdentity,
    pub prev_edge_hash: &'a str,
}

fn schema_value<T: schemars::JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(T)).expect("generated schema is JSON")
}

/// Pass a value through its own generated schema; refuse anything extra.
pub(crate) fn filtered<T>(value: &T) -> Result<T>
where
    T: Serialize + serde::de::DeserializeOwned + schemars::JsonSchema,
{
    let raw = serde_json::to_value(value)?;
    let kept = op_state_store::schema_projection::filter_to_schema(&schema_value::<T>(), &raw);
    serde_json::from_value(kept).context("schema-filtered value no longer decodes")
}

pub(crate) fn build_edge(input: EdgeInput<'_>) -> Result<SnowballEdge> {
    ensure!(!input.actor_id.is_empty(), "snowball edge requires an actor id");
    ensure!(!input.event_hash.is_empty(), "snowball edge requires its event hash");
    let mut identity = filtered(&input.identity)?;
    identity.principal_id = input.actor_id.to_owned();
    let point_id = ledger_event_point_id(input.actor_id, identity.session_id.as_deref(), input.event_hash).to_string();
    let (kind, to_id) = match input.cause {
        Cause::CausedBy { attempt_hash } => ("caused_by", event_node(&attempt_hash)),
        Cause::Follows { previous_hash: Some(hash) } => ("follows", event_node(&hash)),
        Cause::Follows { previous_hash: None } => ("follows", episode_node(input.episode)),
    };
    let mut edge = SnowballEdge {
        id: String::new(),
        kind: kind.into(),
        from_id: event_node(input.event_hash),
        to_id,
        source_document_id: input.episode.to_owned(),
        provenance: EDGE_PROVENANCE.into(),
        confidence: 1.0,
        extra: EdgeExtra {
            edge_hash: String::new(),
            prev_edge_hash: input.prev_edge_hash.to_owned(),
            event_id: input.event_id,
            event_hash: input.event_hash.to_owned(),
            point_id,
            actor_id: input.actor_id.to_owned(),
            plugin_id: input.plugin_id.to_owned(),
            method: input.method.map(str::to_owned),
            operation_id: input.operation_id.map(str::to_owned),
            identity,
        },
    };
    edge.extra = filtered(&edge.extra)?;
    let hash = sha256_hex(&serde_json::to_vec(&edge)?);
    edge.id = compliance_id("edg", &hash);
    edge.extra.edge_hash = hash;
    Ok(edge)
}

/// Rebuild the edge from the same inputs (identity taken from the stored
/// edge, which must itself be schema-clean) and require byte equality.
pub(crate) fn verify_edge(stored: &SnowballEdge, mut input: EdgeInput<'_>) -> Result<()> {
    ensure!(filtered(&stored.extra.identity)? == stored.extra.identity, "snowball edge identity carries undeclared fields");
    input.identity = stored.extra.identity.clone();
    let expected = build_edge(input)?;
    ensure!(&expected == stored, "snowball edge does not match its record, cause or chain");
    Ok(())
}

/// One reference from an identity row to an edge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EdgeRef {
    pub edge_id: String,
    pub edge_hash: String,
    pub event_id: u64,
    pub point_id: String,
    pub actor_id: String,
}

/// `cc_entities.extra` for an identity row.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentityRowExtra {
    /// Every edge of this identity, in chain order.
    pub edges: Vec<EdgeRef>,
    pub edge_count: u64,
    /// Rolling head: sha256(previous head || edge_hash), from the edge genesis.
    pub head: String,
}

/// One identity's aggregate, with exactly the compliance `cc_entities` columns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentityRow {
    /// `idn_<sha256(scope_class:principal)[..24]>`.
    pub id: String,
    pub name: String,
    /// `identity:host` or `identity:container`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Latest episode (scope key) this identity acted in.
    pub source_document_id: String,
    /// The rolling head (changes with every edge).
    pub version_id: String,
    /// Latest public identity metadata.
    pub properties: PublicIdentity,
    pub extra: IdentityRowExtra,
}

/// Rows keyed by (scope class, principal id): host and container identities
/// never share a row.
pub(crate) type IdentityRows = std::collections::BTreeMap<(String, String), IdentityRow>;

/// Fold one verified edge into its identity's row. Runs on append and on
/// replay, so the rows are a pure function of the edge chain (and the
/// checkpoint that carries them).
pub(crate) fn fold_identity_row(rows: &mut IdentityRows, edge: &SnowballEdge) -> Result<()> {
    let identity = &edge.extra.identity;
    let key = (identity.scope_class.clone(), edge.extra.actor_id.clone());
    let row = rows.entry(key.clone()).or_insert_with(|| IdentityRow {
        id: compliance_id("idn", &sha256_hex(format!("{}:{}", key.0, key.1).as_bytes())),
        name: String::new(),
        kind: format!("identity:{}", key.0),
        source_document_id: String::new(),
        version_id: String::new(),
        properties: PublicIdentity::default(),
        extra: IdentityRowExtra { edges: Vec::new(), edge_count: 0, head: edge_genesis_hash() },
    });
    let head = sha256_hex(format!("{}{}", row.extra.head, edge.extra.edge_hash).as_bytes());
    row.extra.edges.push(EdgeRef {
        edge_id: edge.id.clone(),
        edge_hash: edge.extra.edge_hash.clone(),
        event_id: edge.extra.event_id,
        point_id: edge.extra.point_id.clone(),
        actor_id: edge.extra.actor_id.clone(),
    });
    row.extra.edge_count += 1;
    row.extra.head = head.clone();
    row.version_id = head;
    row.source_document_id = edge.source_document_id.clone();
    row.properties = identity.clone();
    row.name = identity.alias.clone()
        .or_else(|| identity.instance_name.clone())
        .unwrap_or_else(|| edge.extra.actor_id.clone());
    *row = filtered(row)?;
    Ok(())
}

/// Recompute a row's rolling head from its edge refs (consistency check).
pub(crate) fn verify_identity_row(row: &IdentityRow) -> Result<()> {
    let mut head = edge_genesis_hash();
    for edge in &row.extra.edges {
        head = sha256_hex(format!("{head}{}", edge.edge_hash).as_bytes());
    }
    ensure!(head == row.extra.head && head == row.version_id
        && row.extra.edge_count == row.extra.edges.len() as u64, "identity row head differs from its edges");
    Ok(())
}

/// Vectorization input row in the compliance `cc_chunks` shape (the ledger
/// supplies content; it is not the vector store). `id` is the point id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ComplianceChunk {
    pub id: String,
    pub document_id: String,
    pub version_id: String,
    pub parent_chunk_id: String,
    pub classification: String,
    pub status: String,
    pub heading: String,
    pub text: String,
    pub citation: String,
    pub content_hash: String,
    pub source_url: String,
    pub seq: u64,
    pub token_estimate: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(prev: &'a str, identity: PublicIdentity) -> EdgeInput<'a> {
        EdgeInput {
            episode: "session-a", event_id: 2, event_hash: "ab12", actor_id: "principal-a",
            plugin_id: "p", method: Some("m"), operation_id: Some("op"),
            cause: Cause::CausedBy { attempt_hash: "aa01".into() }, identity, prev_edge_hash: prev,
        }
    }

    #[test]
    fn edge_mirrors_compliance_columns_and_verifies() {
        let genesis = edge_genesis_hash();
        let identity = PublicIdentity { session_id: Some("session-a".into()), scope_class: "container".into(), ..Default::default() };
        let edge = build_edge(input(&genesis, identity.clone())).unwrap();
        let value = serde_json::to_value(&edge).unwrap();
        let mut columns: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        columns.sort();
        assert_eq!(columns, ["confidence", "extra", "from_id", "id", "provenance", "source_document_id", "to_id", "type"]);
        assert_eq!(edge.kind, "caused_by");
        assert_eq!(edge.to_id, "evt_aa01");
        assert!(edge.id.starts_with("edg_") && edge.id.len() == 28);
        assert_eq!(edge.extra.point_id, "b788a909-bed9-5755-9596-489b933b6cd2",
            "uuid5(NAMESPACE, 'snowball_ledger|principal-a|session-a|ab12') per vectorize_compliance.py");
        assert_eq!(edge.extra.identity.principal_id, "principal-a");
        verify_edge(&edge, input(&genesis, PublicIdentity::default())).unwrap();
        // A different chain predecessor is refused.
        assert!(verify_edge(&edge, input("other", PublicIdentity::default())).is_err());
    }

    #[test]
    fn identity_rows_aggregate_edges_with_a_rolling_head() {
        let genesis = edge_genesis_hash();
        let identity = PublicIdentity { scope_class: "container".into(), instance_name: Some("box".into()), ..Default::default() };
        let first = build_edge(input(&genesis, identity.clone())).unwrap();
        let mut next_input = input(&first.extra.edge_hash, identity);
        next_input.event_id = 3;
        next_input.event_hash = "cd34";
        next_input.cause = Cause::Follows { previous_hash: Some("ab12".into()) };
        let second = build_edge(next_input).unwrap();
        let mut rows = IdentityRows::new();
        fold_identity_row(&mut rows, &first).unwrap();
        fold_identity_row(&mut rows, &second).unwrap();
        let row = rows.get(&("container".into(), "principal-a".into())).unwrap();
        assert_eq!(row.extra.edge_count, 2);
        assert_eq!(row.extra.edges[1].point_id, second.extra.point_id);
        assert_eq!((row.name.as_str(), row.kind.as_str()), ("box", "identity:container"));
        verify_identity_row(row).unwrap();
        let mut tampered = row.clone();
        tampered.extra.edges.pop();
        assert!(verify_identity_row(&tampered).is_err());
    }
}
