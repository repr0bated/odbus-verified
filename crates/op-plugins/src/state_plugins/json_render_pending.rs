//! Per-identity PENDING composite layer for generator mode.
//!
//! Composites are data trees of sealed primitives (no scripts, no runtime-compiled
//! Svelte). They are flagged `pending-review` and never mutate the sealed catalog.
//! Validators and the browser accept them in the same generation turn.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const PENDING_REVIEW_FLAG: &str = "pending-review";

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PendingComposite {
    pub name: String,
    pub description: String,
    pub props_schema: Value,
    pub slots: Vec<String>,
    /// Expansion tree: only sealed primitive (or already-accepted) types.
    pub expansion: Value,
    /// Always pending-review until an operator promotes (promotion is out of band).
    pub review_flag: String,
    pub created_by_principal: String,
    pub created_at_unix: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PendingCompositeLayer {
    pub entries: BTreeMap<String, PendingComposite>,
}

impl PendingCompositeLayer {
    pub fn insert(&mut self, entry: PendingComposite) -> Result<()> {
        ensure!(
            entry.review_flag == PENDING_REVIEW_FLAG,
            "pending composites must carry the pending-review flag"
        );
        ensure!(
            !entry.name.is_empty()
                && entry.name.len() <= 80
                && entry
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
            "invalid pending composite name"
        );
        ensure!(
            self.entries.insert(entry.name.clone(), entry).is_none(),
            "duplicate pending composite"
        );
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&PendingComposite> {
        self.entries.get(name)
    }

    pub fn list(&self) -> Vec<&PendingComposite> {
        self.entries.values().collect()
    }
}

/// Validate that an expansion tree only references `allowed` component names
/// (sealed primitives plus other pending entries already in the layer).
pub fn validate_expansion(expansion: &Value, allowed: &BTreeSet<String>) -> Result<()> {
    let root = expansion
        .get("root")
        .and_then(Value::as_str)
        .context("composite expansion root missing")?;
    let elements = expansion
        .get("elements")
        .and_then(Value::as_object)
        .context("composite expansion elements missing")?;
    ensure!(elements.contains_key(root), "expansion root absent from elements");
    for (id, element) in elements {
        ensure!(!id.is_empty() && id.len() <= 80, "invalid expansion element id");
        let ty = element
            .get("type")
            .and_then(Value::as_str)
            .context("expansion element type missing")?;
        ensure!(
            allowed.contains(ty),
            "composite expansion references undeclared type {ty}"
        );
    }
    Ok(())
}

/// Merge sealed component names with pending names for validator admission.
pub fn admitted_names(
    sealed: impl IntoIterator<Item = String>,
    pending: &PendingCompositeLayer,
) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = sealed.into_iter().collect();
    names.extend(pending.entries.keys().cloned());
    names
}
