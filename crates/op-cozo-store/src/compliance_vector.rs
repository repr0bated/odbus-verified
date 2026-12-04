//! Shared compliance-pipeline helpers for chatbot episodes and (later)
//! Snowball ledger records.
//!
//! Point IDs reuse the deterministic UUIDv5 derivation from
//! `scripts/vectorize/vectorize_compliance.py` (namespace
//! `3c1e2a7d-9f04-4b6a-8d21-5e7c0a9f2b6d`, name parts joined by `|`).
//! Relationship rows use the live compliance `cc_relationships` column
//! layout (`type`, `from_id`, `to_id`, `source_document_id`, `provenance`,
//! `confidence`, `extra`).

use crate::{CozoError, CozoGraphShuttle, DataValue, Num, ScriptMutability};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Same 128-bit namespace as `NAMESPACE` in `scripts/vectorize/vectorize_compliance.py`.
pub const COMPLIANCE_POINT_NAMESPACE: Uuid =
    Uuid::from_u128(0x3c1e_2a7d_9f04_4b6a_8d21_5e7c0a9f2b6d);

pub const REL_BELONGS_TO: &str = "BELONGS_TO";
pub const REL_ACTED_BY: &str = "ACTED_BY";
pub const REL_HAS_VECTOR: &str = "HAS_VECTOR";
pub const REL_PROVENANCE_CHATBOT: &str = "ctl_plane_chatbot";

/// Deterministic UUIDv5 used as the Qdrant point id (and `vector_id`).
/// `parts` are joined with `|`, matching the Python `point_id(*parts)` helper.
pub fn compliance_point_id(parts: &[&str]) -> Uuid {
    Uuid::new_v5(&COMPLIANCE_POINT_NAMESPACE, parts.join("|").as_bytes())
}

/// Scope-qualified point id for an episode or ledger event.
/// Derivation: `compliance_point_id(&[kind, principal_id, session_id, record_id])`.
pub fn scoped_record_point_id(
    kind: &str,
    principal_id: &str,
    session_id: &str,
    record_id: &str,
) -> Uuid {
    compliance_point_id(&[kind, principal_id, session_id, record_id])
}

/// Envelope the compliance vectorization pipeline accepts.
/// `record` must already be schema-filtered (and PII-omitted when flagged).
/// `actor_id` and `vector_id` travel with the payload and the Qdrant point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplianceVectorInput {
    pub actor_id: String,
    pub vector_id: String,
    pub source: String,
    pub principal_id: String,
    pub session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_genesis: Option<String>,
    pub source_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub pii_flagged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    pub record: Value,
}

impl ComplianceVectorInput {
    pub fn qdrant_payload(&self) -> Value {
        json!({
            "actor_id": self.actor_id,
            "vector_id": self.vector_id,
            "source": self.source,
            "principal_id": self.principal_id,
            "session_id": self.session_id,
            "session_genesis": self.session_genesis,
            "source_id": self.source_id,
            "conversation_id": self.conversation_id,
            "pii_flagged": self.pii_flagged,
            "content_hash": self.content_hash,
            "record": self.record,
        })
    }

    pub fn relationship_rows(&self) -> Vec<ComplianceRelationship> {
        let episode_id = self.source_id.as_str();
        let vector_id = self.vector_id.as_str();
        let actor_id = self.actor_id.as_str();
        let source_document_id = self
            .conversation_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(episode_id);
        let extra = json!({
            "actor_id": actor_id,
            "vector_id": vector_id,
            "principal_id": self.principal_id,
            "session_id": self.session_id,
            "source": self.source,
        });
        let mut rows = vec![
            ComplianceRelationship::new(
                REL_HAS_VECTOR,
                episode_id,
                vector_id,
                source_document_id,
                REL_PROVENANCE_CHATBOT,
                extra.clone(),
            ),
            ComplianceRelationship::new(
                REL_ACTED_BY,
                episode_id,
                actor_id,
                source_document_id,
                REL_PROVENANCE_CHATBOT,
                extra.clone(),
            ),
        ];
        if let Some(conversation_id) = self
            .conversation_id
            .as_deref()
            .filter(|s| !s.is_empty() && *s != episode_id)
        {
            rows.push(ComplianceRelationship::new(
                REL_BELONGS_TO,
                episode_id,
                conversation_id,
                source_document_id,
                REL_PROVENANCE_CHATBOT,
                extra,
            ));
        }
        rows
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComplianceRelationship {
    pub id: String,
    pub rel_type: String,
    pub from_id: String,
    pub to_id: String,
    pub source_document_id: String,
    pub provenance: String,
    pub confidence: f64,
    pub extra: Value,
}

impl ComplianceRelationship {
    pub fn new(
        rel_type: &str,
        from_id: &str,
        to_id: &str,
        source_document_id: &str,
        provenance: &str,
        extra: Value,
    ) -> Self {
        let id = compliance_point_id(&["edge", rel_type, from_id, to_id]).to_string();
        Self {
            id,
            rel_type: rel_type.to_string(),
            from_id: from_id.to_string(),
            to_id: to_id.to_string(),
            source_document_id: source_document_id.to_string(),
            provenance: provenance.to_string(),
            confidence: 1.0,
            extra,
        }
    }
}

impl CozoGraphShuttle {
    /// Idempotently create the compliance-shaped `cc_relationships` relation
    /// on a chatbot episode store.
    pub fn ensure_cc_relationships(&self) -> Result<(), CozoError> {
        const CREATE: &str = r#":create cc_relationships {
            id: String
            =>
            type: String,
            from_id: String,
            to_id: String,
            source_document_id: String,
            provenance: String,
            confidence: Float,
            extra: String
        }"#;
        match self
            .db
            .run_script(CREATE, BTreeMap::new(), ScriptMutability::Mutable)
        {
            Ok(_) => {}
            Err(error) => {
                let message = error.to_string();
                if !message.contains("already exists")
                    && !message.contains("AlreadyExists")
                    && !message.contains("conflicts with an existing")
                {
                    return Err(CozoError::Other(format!(
                        "cc_relationships initialization failed: {message}"
                    )));
                }
            }
        }
        self.db
            .run_script(
                "?[id, type, from_id, to_id, source_document_id, provenance, confidence, extra] := *cc_relationships{id, type, from_id, to_id, source_document_id, provenance, confidence, extra} :limit 0",
                BTreeMap::new(),
                ScriptMutability::Immutable,
            )
            .map_err(|error| {
                CozoError::Other(format!("cc_relationships verification failed: {error}"))
            })?;
        Ok(())
    }

    pub fn put_cc_relationships(&self, rows: &[ComplianceRelationship]) -> Result<(), CozoError> {
        self.ensure_cc_relationships()?;
        for row in rows {
            let extra = serde_json::to_string(&row.extra).map_err(|error| {
                CozoError::Other(format!("cc_relationships extra encode failed: {error}"))
            })?;
            let mut values = BTreeMap::new();
            values.insert("id".into(), DataValue::Str(row.id.as_str().into()));
            values.insert("type".into(), DataValue::Str(row.rel_type.as_str().into()));
            values.insert("from".into(), DataValue::Str(row.from_id.as_str().into()));
            values.insert("to".into(), DataValue::Str(row.to_id.as_str().into()));
            values.insert(
                "doc".into(),
                DataValue::Str(row.source_document_id.as_str().into()),
            );
            values.insert(
                "prov".into(),
                DataValue::Str(row.provenance.as_str().into()),
            );
            values.insert("conf".into(), DataValue::Num(Num::Float(row.confidence)));
            values.insert("extra".into(), DataValue::Str(extra.into()));
            self.db
                .run_script(
                    "?[id, type, from_id, to_id, source_document_id, provenance, confidence, extra] <- [[$id, $type, $from, $to, $doc, $prov, $conf, $extra]] :put cc_relationships {id => type, from_id, to_id, source_document_id, provenance, confidence, extra}",
                    values,
                    ScriptMutability::Mutable,
                )
                .map_err(|error| {
                    CozoError::Other(format!("cc_relationships put failed: {error}"))
                })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compliance_point_id_matches_python_uuid5() {
        assert_eq!(
            COMPLIANCE_POINT_NAMESPACE.to_string(),
            "3c1e2a7d-9f04-4b6a-8d21-5e7c0a9f2b6d"
        );
        assert_eq!(
            compliance_point_id(&["episode", "did:op:a", "sess", "ep1"]).to_string(),
            "6d9b1e39-0879-5af6-b84a-2c17202277e9"
        );
        assert_eq!(
            scoped_record_point_id("episode", "did:op:a", "sess", "ep1"),
            compliance_point_id(&["episode", "did:op:a", "sess", "ep1"])
        );
    }

    #[test]
    fn compliance_input_carries_actor_and_vector_ids() {
        let vector_id = scoped_record_point_id("episode", "did:op:a", "sess", "ep-1").to_string();
        let input = ComplianceVectorInput {
            actor_id: "did:op:a".into(),
            vector_id: vector_id.clone(),
            source: "episode".into(),
            principal_id: "did:op:a".into(),
            session_id: "sess".into(),
            session_genesis: Some("gen".into()),
            source_id: "ep-1".into(),
            conversation_id: Some("conv-1".into()),
            pii_flagged: true,
            content_hash: Some("abc".into()),
            record: json!({"outcome": "answered", "goal_text": Value::Null}),
        };
        let payload = input.qdrant_payload();
        assert_eq!(payload["actor_id"], json!("did:op:a"));
        assert_eq!(payload["vector_id"], json!(vector_id));
        let rows = input.relationship_rows();
        let kinds: Vec<_> = rows.iter().map(|r| r.rel_type.as_str()).collect();
        assert_eq!(kinds, vec!["HAS_VECTOR", "ACTED_BY", "BELONGS_TO"]);
        assert!(
            rows.iter()
                .all(|r| r.extra["vector_id"] == json!(vector_id))
        );
        assert!(
            rows.iter()
                .all(|r| r.extra["actor_id"] == json!("did:op:a"))
        );
    }
    #[test]
    fn put_cc_relationships_round_trip() {
        let store = crate::CozoGraphShuttle::new_in_memory().unwrap();
        store.initialize_chatbot_episode_store().unwrap();
        let vector_id = scoped_record_point_id("episode", "did:op:a", "sess", "ep-1").to_string();
        let input = ComplianceVectorInput {
            actor_id: "did:op:a".into(),
            vector_id: vector_id.clone(),
            source: "episode".into(),
            principal_id: "did:op:a".into(),
            session_id: "sess".into(),
            session_genesis: Some("gen".into()),
            source_id: "ep-1".into(),
            conversation_id: Some("conv-1".into()),
            pii_flagged: true,
            content_hash: Some("abc".into()),
            record: json!({"outcome_class": "answered"}),
        };
        store
            .put_cc_relationships(&input.relationship_rows())
            .unwrap();
        let result = store
            .db
            .run_script(
                "?[type, from_id, to_id] := *cc_relationships{type, from_id, to_id}",
                BTreeMap::new(),
                ScriptMutability::Immutable,
            )
            .unwrap();
        let as_str = |value: &DataValue| match value {
            DataValue::Str(s) => s.to_string(),
            other => panic!("expected string, got {other:?}"),
        };
        let mut got: Vec<(String, String, String)> = result
            .rows
            .iter()
            .map(|row| (as_str(&row[0]), as_str(&row[1]), as_str(&row[2])))
            .collect();
        got.sort();
        let mut expected = vec![
            ("ACTED_BY".into(), "ep-1".into(), "did:op:a".into()),
            ("BELONGS_TO".into(), "ep-1".into(), "conv-1".into()),
            ("HAS_VECTOR".into(), "ep-1".into(), vector_id),
        ];
        expected.sort();
        assert_eq!(got, expected);
    }
}
