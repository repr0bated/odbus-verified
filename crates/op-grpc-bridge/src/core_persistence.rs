//! One bridge-owned append ledger: the Snowball ledger on the bridge's identity
//! sled (`snowball_ledger`). SHM is its committed read projection. Cozo is only
//! an in-memory, non-authoritative locator index rebuilt from the ledger (or
//! restored from a hash-bound checkpoint). No identity-store writes.
use anyhow::{Context, Result, bail, ensure};
use op_core::projection_shm::{
    self, PrivateProjectionDirectory, ProjectionBatchPublication, ProjectionDocuments,
};
use op_cozo_store::{CozoGraphShuttle, NamedRows};
use op_state_store::method_receipt::MethodRecoveryStatus;
use op_state_store::{ChainConfig, ChainEvent as AuditEvent, EventChain, OperationType};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::operations::OperationState;
use super::projection::{
    fold, path_segments, public_state, scope_key, select_object, state_hash, validate_scope,
};
use super::snowball_edges::{self as edges, Cause, EdgeInput, IdentityRows, PublicIdentity, SnowballEdge};
use super::snowball_ledger::{Checkpoint, SnowballLedger};
use super::*;

const MAX_RECORD_BYTES: usize = 64 * 1024 * 1024;

#[path = "core_state_commit.rs"]
mod state_commit;
#[path = "core_checkpoint.rs"]
mod checkpoint;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Publication {
    pub scope: StateScope,
    pub plugin_id: String,
    pub schema_hash: String,
    pub object_path: String,
    pub operation_id: String,
    pub state: Option<Value>,
}

/// Attribution only. The dedicated identity owner remains the sole recovery
/// authority for the paired public metadata and private credentials.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IdentityPublication {
    schema_hash: String,
    state_hash: String,
    generation: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum LedgerAction {
    State {
        publications: Vec<Publication>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        orchestration: Option<OrchestrationDelta>,
    },
    Attempt {
        operation_id: String,
        schema_hash: String,
        arguments_digest: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attribution: Option<op_execution_tracker::DelegationAttribution>,
        /// Actual sealed input binding, separate from an intentionally redacted
        /// audit mutation payload. Never exposed as a recovery result.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_digest: Option<String>,
    },
    /// Redacted execution control, never method arguments or domain output.
    Control {
        record: op_execution_tracker::ExecutionRecord,
        /// Derived by the append owner from the prior durable decision.
        final_transition: bool,
    },
    Terminal {
        operation_id: String,
        status: MethodRecoveryStatus,
        code: String,
        publications: Vec<Publication>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity_publication: Option<IdentityPublication>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result_digest: Option<String>,
    },
}

impl LedgerAction {
    pub(super) fn publications(&self) -> &[Publication] {
        match self {
            Self::State { publications, .. } | Self::Terminal { publications, .. } => publications,
            Self::Attempt { .. } | Self::Control { .. } => &[],
        }
    }

    fn identity_publication(&self) -> Option<&IdentityPublication> {
        match self {
            Self::Terminal {
                identity_publication,
                ..
            } => identity_publication.as_ref(),
            _ => None,
        }
    }

    fn effective_hash(&self, plugin: &str) -> Result<Option<String>> {
        if let Some(publication) = self
            .publications()
            .iter()
            .find(|publication| publication.plugin_id == plugin)
        {
            return state_hash(publication.state.as_ref()).map(Some);
        }
        Ok((plugin == "identity_sled")
            .then(|| self.identity_publication())
            .flatten()
            .map(|publication| publication.state_hash.clone()))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LedgerRecord {
    version: u32,
    pub owner: StateScope,
    pub event: AuditEvent,
    pub action: LedgerAction,
}

/// One Snowball ledger line: the keccak-chained record and its edge (the
/// compliance-shaped causal link, itself sha256-chained). Both are verified
/// on replay; the edge is bound to the record's event id, hash and actor.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SnowballLine {
    pub record: LedgerRecord,
    pub edge: SnowballEdge,
}

/// Public identity metadata for an actor in a scope (no secrets). Installed
/// by the runtime; absent in fixtures, where edges carry principal/session.
pub(crate) type IdentitySource =
    std::sync::Arc<dyn Fn(&StateScope, &str) -> Option<PublicIdentity> + Send + Sync>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectionHead {
    event_id: u64,
    event_hash: String,
    schema_hash: String,
    state_hash: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentityProjectionHead {
    head: ProjectionHead,
    generation: u64,
}

pub(super) struct PersistentCore {
    /// Authoritative: the Snowball ledger on the bridge's identity sled.
    ledger: SnowballLedger,
    /// Disposable locator index (in memory); never a record body or authority.
    index: CozoGraphShuttle,
    /// Each scope/plugin's latest durable tree (SHM reconstruction and
    /// explicit projection recovery), folded by append and checkpoint.
    latest: BTreeMap<(StateScope, String), (u64, Publication)>,
    /// Edge chain head (sha256), last event per episode, identity rows.
    edge_tip: String,
    episode_heads: BTreeMap<StateScope, String>,
    identity_rows: IdentityRows,
    identity_source: Option<IdentitySource>,
    catalog_dir: PathBuf,
    state_dir: String,
    private_root: PrivateProjectionDirectory,
    tip: Option<AuditEvent>,
    /// Last durable ledger line when it is ahead of `tip`. Startup does not
    /// fold that tail into derived state. The next append links here, then
    /// this cursor is cleared.
    chain_tip: Option<(u64, String)>,
    /// Derived state does not include every durable line. A checkpoint would
    /// publish that hole as the new tip, so it is refused while this is set.
    state_lags: bool,
    /// Event ids left on the sled and excluded from derived state. Carried
    /// into later checkpoints. An acknowledged span does not set `state_lags`.
    omitted: Vec<OmittedSpan>,
    heads: BTreeMap<(StateScope, String), ProjectionHead>,
    identity_head: Option<IdentityProjectionHead>,
    pub(super) operations: BTreeMap<(StateScope, String), OperationState>,
    failure: Option<String>,
    pub(super) control_stats: BTreeMap<StateScope, op_execution_tracker::ExecutionStats>,
    pub(super) active_controls: BTreeMap<(StateScope, String), op_execution_tracker::ExecutionRecord>,
}

pub(super) struct StateCommit {
    pub event: AuditEvent,
    pub published: Vec<(StateScope, String, u64)>,
    pub scope: StateScope,
    pub object_path: String,
}

fn genesis_hash() -> String {
    EventChain::new(ChainConfig {
        auto_batch: false,
        ..Default::default()
    })
    .last_hash()
    .to_owned()
}

fn binding(owner: &StateScope, action: &LedgerAction) -> Result<String> {
    Ok(blake3::hash(&serde_json::to_vec(&(owner, action))?)
        .to_hex()
        .to_string())
}

pub(super) fn journal_event(event: &AuditEvent) -> JournalEvent {
    JournalEvent {
        event_id: event.event_id,
        prev_hash: event.prev_hash.clone(),
        event_hash: event.event_hash.clone(),
        timestamp: Timestamp {
            seconds: event.timestamp.timestamp(),
            nanos: event.timestamp.timestamp_subsec_nanos() as i32,
        },
        actor_id: event.actor_id.clone(),
        capability_id: event.capability_id.clone().unwrap_or_default(),
        plugin_id: event.plugin_id.clone(),
        schema_version: event.schema_version.clone(),
        operation_type: format!("{:?}", event.op),
        target: event.target.clone(),
        tags_touched: event.tags_touched.clone(),
        decision: if event.decision == op_state_store::Decision::Allow {
            Decision::Allow as i32
        } else {
            Decision::Deny as i32
        },
        input_patch_hash: event.input_patch_hash.clone(),
        result_effective_hash: event.result_effective_hash.clone().unwrap_or_default(),
    }
}

impl PersistentCore {
    fn open(catalog: &Catalog, ledger_dir: PathBuf) -> Result<Self> {
        let catalog_dir = std::env::var_os("OP_BLOB_CATALOG_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(op_blob::catalog::DEFAULT_SHM_DIR));
        let state_dir = projection_shm::shm_state_dir();
        projection_shm::prepare_projection_directory_in(&state_dir)?;
        ensure!(
            projection_shm::pending_identity_publication_in(&state_dir)?.is_none(),
            "identity publication is pending; its identity owner must recover it before bridge activation"
        );
        let private_root = PrivateProjectionDirectory::prepare(
            &std::path::Path::new(&state_dir).join(".bridge-private"),
        )?;
        private_root.ensure_distinct_from(std::path::Path::new(&state_dir))?;
        let (ledger, checkpoint) = SnowballLedger::open(&ledger_dir)?;
        let mut owner = Self {
            ledger,
            index: CozoGraphShuttle::new_in_memory()?,
            latest: BTreeMap::new(),
            edge_tip: edges::edge_genesis_hash(),
            episode_heads: BTreeMap::new(),
            identity_rows: IdentityRows::new(),
            identity_source: None,
            catalog_dir,
            state_dir,
            private_root,
            tip: None,
            chain_tip: None,
            state_lags: false,
            omitted: Vec::new(),
            heads: BTreeMap::new(),
            identity_head: None,
            operations: BTreeMap::new(),
            control_stats: BTreeMap::new(),
            active_controls: BTreeMap::new(),
            failure: None,
        };
        for plugin in catalog.plugins() {
            owner.pin(catalog, &plugin.id, &plugin.schema_hash)?;
        }
        // The Snowball ledger is an append-only log on the identity sled. It is
        // not a subvolume and startup does not play it back. A valid checkpoint
        // is the derived state. The append cursor is the durable tail: the open
        // segment's last line, or, when that segment is empty, the last line of
        // the newest sealed segment. A missing checkpoint never restarts at id 1
        // while any line exists.
        owner.reset_control_index()?;
        owner.reset_owner_definition_index()?;
        let mut restored = false;
        match checkpoint {
            Ok(None) => {
                tracing::info!("bridge Snowball ledger opened with no checkpoint and no replay");
            }
            Ok(Some(checkpoint)) => match owner.restore_checkpoint(checkpoint) {
                Ok((after, _)) => {
                    restored = true;
                    tracing::info!(after, "bridge Snowball ledger checkpoint restored; ledger was not replayed");
                }
                Err(error) => {
                    tracing::error!(%error, "bridge ledger checkpoint rejected; derived state starts empty and the ledger is not replayed");
                }
            },
            Err(error) => {
                tracing::error!(%error, "bridge ledger checkpoint unreadable; derived state starts empty and the ledger is not replayed");
            }
        }
        owner.ledger.index_open_offsets()?;
        let durable = owner.ledger.durable_tip()?;
        let folded = owner.tip.as_ref().map(|event| event.event_id).unwrap_or(0);
        match durable {
            Some((event_id, _)) if restored && event_id < folded => {
                bail!("bridge ledger durable tip {event_id} is behind the checkpoint tip {folded}");
            }
            Some((event_id, event_hash)) if event_id > folded => {
                owner.chain_tip = Some((event_id, event_hash));
                owner.state_lags = true;
                match owner.ledger.read_record(event_id) {
                    Ok(text) => match serde_json::from_str::<SnowballLine>(&text) {
                        Ok(line)
                            if line.record.event.event_id == event_id
                                && !line.edge.extra.edge_hash.is_empty() =>
                        {
                            owner
                                .episode_heads
                                .insert(line.record.owner, line.record.event.event_hash);
                            owner.edge_tip = line.edge.extra.edge_hash;
                        }
                        Ok(_) => tracing::warn!(
                            event_id,
                            "bridge ledger durable tip has no edge; the next append keeps the checkpoint edge"
                        ),
                        Err(error) => tracing::warn!(
                            %error,
                            event_id,
                            "bridge ledger durable tip is not a snowball line; the next append keeps the checkpoint edge"
                        ),
                    },
                    Err(error) => tracing::warn!(
                        %error,
                        event_id,
                        "bridge ledger durable tip could not be read; the next append keeps the checkpoint edge"
                    ),
                }
                tracing::warn!(event_id, folded, "bridge ledger tail is ahead of derived state; append continues from the durable tip and the tail is not folded");
            }
            Some(_) => {}
            None if restored && folded > 0 => {
                bail!("bridge ledger checkpoint names a tip and the sled has no ledger line");
            }
            None => {}
        }
        // Do not clear another owner's pending marker, particularly identity's
        // credential publication. An interrupted bridge marker must name an
        // exact durable record (or an earlier retained durable tree).
        let latest = std::mem::take(&mut owner.latest);
        if let Some(pending) = projection_shm::pending_projection_publication_in(&owner.state_dir)?
        {
            owner.recover_pending(catalog, &StateScope::Public, &pending, &latest)?;
        }
        let private_scopes: std::collections::BTreeSet<_> = owner
            .heads
            .keys()
            .chain(owner.operations.keys())
            .filter_map(|(scope, _)| {
                matches!(scope, StateScope::Private { .. }).then_some(scope.clone())
            })
            .collect();
        for scope in private_scopes {
            if let Some(directory) = owner.private_directory(&scope, false)? {
                if let Some(pending) = directory.pending_document()? {
                    owner.recover_pending(catalog, &scope, &pending, &latest)?;
                }
            }
        }
        let mut recovered = BTreeMap::<StateScope, ProjectionDocuments>::new();
        for (_, publication) in latest.values() {
            if catalog.plugin(&publication.plugin_id).is_none() {
                continue;
            }
            if owner.live_state_differs(&publication.scope, &publication.plugin_id, publication.state.as_ref())? {
                tracing::warn!(
                    plugin = %publication.plugin_id,
                    "checkpoint is behind committed SHM; not republishing that plugin"
                );
                continue;
            }
            owner.pin_projection(catalog, &publication.plugin_id, &publication.schema_hash)?;
            recovered.entry(publication.scope.clone()).or_default().insert(
                publication.plugin_id.clone(),
                publication
                    .state
                    .as_ref()
                    .map(serde_json::to_vec)
                    .transpose()?,
            );
        }
        owner.latest = latest;
        for (scope, documents) in recovered {
            owner.publish_recovered(&scope, documents)?;
        }
        Ok(owner)
    }

    /// Reset every derived structure to the empty ledger.
    fn clear_derived(&mut self) -> Result<()> {
        self.tip = None;
        self.chain_tip = None;
        self.state_lags = false;
        self.omitted.clear();
        self.heads.clear();
        self.identity_head = None;
        self.operations.clear();
        self.control_stats.clear();
        self.active_controls.clear();
        self.latest.clear();
        self.edge_tip = edges::edge_genesis_hash();
        self.episode_heads.clear();
        self.identity_rows.clear();
        self.reset_control_index()?;
        self.reset_owner_definition_index()
    }

    /// The derived state at the tip, as checkpoint bytes.
    fn checkpoint_state(&self) -> Result<Vec<u8>> {
        let index = self
            .index
            .db()
            .export_relations(INDEX_RELATIONS.iter())
            .map_err(|error| anyhow::anyhow!("export bridge locator index: {error}"))?;
        let state = CheckpointState {
            tip: self.tip.clone(),
            heads: self.heads.iter().map(|((scope, plugin), head)| (scope.clone(), plugin.clone(), head)).collect(),
            identity_head: self.identity_head.as_ref(),
            operations: self.operations.iter().map(|((scope, id), state)| (scope.clone(), id.clone(), state)).collect(),
            control_stats: self.control_stats.iter().map(|(scope, stats)| (scope.clone(), stats)).collect(),
            active_controls: self.active_controls.iter().map(|((scope, id), record)| (scope.clone(), id.clone(), record)).collect(),
            latest: self.latest.values().map(|(event_id, publication)| (*event_id, publication)).collect(),
            edge_tip: &self.edge_tip,
            episode_heads: self.episode_heads.iter().map(|(scope, hash)| (scope.clone(), hash)).collect(),
            identity_rows: self.identity_rows.values().collect(),
            index,
            omitted: &self.omitted,
        };
        Ok(serde_json::to_vec(&state)?)
    }

    /// Seal the ledger tail behind a checkpoint of the derived state. Refused
    /// while that state does not include the durable tail.
    pub(super) fn write_checkpoint(&mut self) -> Result<super::snowball_ledger::CheckpointHeader> {
        self.require_available()?;
        ensure!(
            !self.state_lags,
            "bridge ledger derived state does not include the durable tail; checkpoint refused"
        );
        let (last, head) = self
            .tip
            .as_ref()
            .map_or_else(|| (0, genesis_hash()), |tip| (tip.event_id, tip.event_hash.clone()));
        let state = self.checkpoint_state()?;
        let header = self.ledger.checkpoint(last, &head, state)?;
        tracing::info!(last_event_id = last, "bridge ledger checkpoint written");
        Ok(header)
    }

    /// Restore derived state from a verified checkpoint; returns where replay
    /// starts. The state must be bound to the ledger by hash: its tip names
    /// the checkpoint's id and head hash, and the record at that id (when
    /// still retained) carries that hash.
    fn restore_checkpoint(&mut self, checkpoint: Checkpoint) -> Result<(u64, String)> {
        let Checkpoint { header, state } = checkpoint;
        let state: CheckpointStateOwned =
            serde_json::from_slice(&state).context("decode bridge ledger checkpoint state")?;
        match &state.tip {
            None => ensure!(
                header.last_event_id == 0 && header.head_hash == genesis_hash(),
                "bridge ledger checkpoint genesis binding invalid"
            ),
            Some(tip) => ensure!(
                tip.event_id == header.last_event_id && tip.event_hash == header.head_hash && tip.verify(),
                "bridge ledger checkpoint tip binding invalid"
            ),
        }
        if header.last_event_id > 0 {
            match self.ledger.read_record(header.last_event_id) {
                Ok(line) => {
                    let record = serde_json::from_str::<SnowballLine>(&line)
                        .context("decode checkpoint boundary record")?.record;
                    ensure!(
                        record.event.event_id == header.last_event_id
                            && record.event.event_hash == header.head_hash
                            && record.event.verify(),
                        "bridge ledger checkpoint does not match the ledger record it names"
                    );
                }
                Err(error) => tracing::warn!(%error, "checkpoint boundary record not retained; binding by tail linkage only"),
            }
        }
        self.clear_derived()?;
        self.index
            .db()
            .import_relations(state.index)
            .map_err(|error| anyhow::anyhow!("restore bridge locator index: {error}"))?;
        self.tip = state.tip;
        self.heads = state.heads.into_iter().map(|(scope, plugin, head)| ((scope, plugin), head)).collect();
        self.identity_head = state.identity_head;
        self.operations = state.operations.into_iter().map(|(scope, id, op)| ((scope, id), op)).collect();
        self.control_stats = state.control_stats.into_iter().collect();
        self.active_controls = state.active_controls.into_iter().map(|(scope, id, record)| ((scope, id), record)).collect();
        self.edge_tip = state.edge_tip;
        self.episode_heads = state.episode_heads.into_iter().collect();
        for row in state.identity_rows {
            edges::verify_identity_row(&row)?;
            ensure!(row.extra.edges.last().is_none_or(|edge| edge.event_id <= header.last_event_id),
                "identity row refers past the checkpoint");
            let key = (row.properties.scope_class.clone(), row.extra.edges.last()
                .map(|edge| edge.actor_id.clone()).unwrap_or_default());
            self.identity_rows.insert(key, row);
        }
        self.latest = state
            .latest
            .into_iter()
            .map(|(event_id, publication)| {
                ((publication.scope.clone(), publication.plugin_id.clone()), (event_id, publication))
            })
            .collect();
        self.omitted = state.omitted;
        Ok((header.last_event_id, header.head_hash))
    }

    pub(super) fn require_available(&self) -> Result<()> {
        if let Some(reason) = &self.failure {
            bail!("bridge durable outcome unresolved; reopen for recovery: {reason}");
        }
        Ok(())
    }

    pub(super) fn at_event_id(&self) -> u64 {
        self.chain_tip
            .as_ref()
            .map(|(id, _)| *id)
            .or_else(|| self.tip.as_ref().map(|event| event.event_id))
            .unwrap_or(0)
    }

    fn prev_hash(&self) -> String {
        self.chain_tip
            .as_ref()
            .map(|(_, hash)| hash.clone())
            .or_else(|| self.tip.as_ref().map(|event| event.event_hash.clone()))
            .unwrap_or_else(genesis_hash)
    }

    pub(super) fn pin(
        &self,
        catalog: &Catalog,
        plugin_id: &str,
        expected: &str,
    ) -> Result<op_state_store::PluginSchema> {
        self.pin_schema(catalog, plugin_id, expected, false)
    }

    fn pin_projection(
        &self,
        catalog: &Catalog,
        plugin_id: &str,
        expected: &str,
    ) -> Result<op_state_store::PluginSchema> {
        self.pin_schema(catalog, plugin_id, expected, true)
    }

    fn pin_schema(
        &self,
        catalog: &Catalog,
        plugin_id: &str,
        expected: &str,
        persisted_projection: bool,
    ) -> Result<op_state_store::PluginSchema> {
        // Tunnel 1.1 adds optional observation fields and defaulted method
        // input. The 1.0 tree remains valid verbatim; keep its ledger and
        // state hash unchanged until a normal observation replaces it.
        const TUNNEL_V1_BLOB: &str = "a2fc5ffa89ae4a5cdc51fceabbc4920bffb10f2c56b6cec454405fee2ebd11fb";
        const TUNNEL_V1_CONTRACT: &str = "e49d181730c8604640234e4326143746e73d74b101ad809b175d438d66fff30c";
        const TUNNEL_V1_1_CONTRACT: &str = "8cf1658a3d9918f109a5c7a91544291e75e6ff9e42b39fb8384d5e38b3044a01";
        // chat_router e5d00f2 adds the Shell surface to the default and example
        // of `ui_surfaces` only; every field type is unchanged. A tree pinned
        // before it remains valid verbatim; keep its ledger and state hash
        // until a normal write replaces it.
        const CHAT_ROUTER_PRE_SHELL_BLOB: &str = "7bceb47859738c903d9e148f536edd4e321f5a8b363f71e410b8253d2e355ce8";
        const CHAT_ROUTER_PRE_SHELL_CONTRACT: &str = "74e9cdfe8d5cd6fbf7abfc4a9ce4805e98b053b0e9ea0e5a8b9631e663da9fa1";
        const CHAT_ROUTER_SHELL_CONTRACT: &str = "1da9e67e80b81e0bafcd7fcfe2cb1cf8efdaec6cd7c8c031d3a059d676eb3d39";
        // Release 391 -> AI SDK chat (2026-12-01). chat_response adds only the
        // optional `ui_message_chunks` property (nothing removed, changed or
        // required; stored names stay `canvas`/`canvas_schema_hash`), and
        // chat_router changes only `ui_surfaces` default/example values. A
        // tree pinned in release 391 stays valid verbatim; keep its ledger and
        // state hash until a normal write replaces it. Hashes are from opblob
        // seal-plugins of release 391 and of this source; the method
        // reproduces TUNNEL_V1_1_CONTRACT.
        const CHAT_RESPONSE_R391_BLOB: &str = "506ccd7e41d50a314d104ba43d736b65ad61aff513554704092284bfb567a542";
        const CHAT_RESPONSE_R391_CONTRACT: &str = "af6b70215346fac27c84b48cdf53d897757a59a52605a2516837236167b97c60";
        const CHAT_RESPONSE_AI_SDK_CONTRACT: &str = "f19db5da57549ff49a89d1c10ae24c13e74b11664c667ae8930789c1e74016df";
        const CHAT_ROUTER_R391_BLOB: &str = "c9a0fada74558024009627fa6fce4c009d96d2ad0f0d83215f1f6d22f1700ee7";
        const CHAT_ROUTER_R391_CONTRACT: &str = "167eacd691e9f3b741fb809b908a942efab457503e064ecd945cdeb9508dbdcd";
        const CHAT_ROUTER_SURFACES_CONTRACT: &str = "92d561f252cc41460d148f2c79c302a736f6cd85960e88f83112587139d57751";
        // Release 395 -> picker purpose (2026-12-01). chat_router changes only
        // `ui_surfaces` default/example values: the Models purpose declares the
        // picker properties and a Compliance surface is added; every field
        // type is unchanged (sealed-schema diff against live 395). A tree
        // pinned in release 395 stays valid verbatim; keep its ledger and state
        // hash until a normal write replaces it. Hashes from opblob seal-plugins
        // of the live 395 blob and of this source (op_blob state_contract_hash).
        const CHAT_ROUTER_R395_BLOB: &str = "22f57717d1fc8f1577f8102280654937d65c489265f9087f224a9008e4ad24ec";
        const CHAT_ROUTER_R395_CONTRACT: &str = "1b9e242f6af09500a5bbb4bdad6d2de9c77474eb5b9eea34b7c4f9079389f3aa";
        const CHAT_ROUTER_PICKER_CONTRACT: &str = "bd0dbfa73d6aff3d46bef947cafa99a5a8ba3d333583d7557d81d7e100a1175b";
        // Same change, project: only `get_context` returns GetContextOutput
        // (ResolvedChatContext plus allowed_modes); no state field changes
        // (sealed-schema diff against live 395). Accept a tree pinned in 395.
        const PROJECT_R395_BLOB: &str = "fa704f1ec2acd629d3ce43ba1642b1e6d65e360d00e3c7dbeb790034ea761258";
        const PROJECT_R395_CONTRACT: &str = "75b5d838aac2eb2e3ce5850e50ba469f1f7c03c1ba0a4c7122bd35811e87187a";
        const PROJECT_PICKER_CONTRACT: &str = "b7ba3b8af9c305d5af1306ba88d6b346dba4a8fcb0316280d55a3e6c1d5baa2a";
        // Release 399 -> picker allowed lists (2026-12-02). chat_router changes
        // only the Models surface `purpose` in the `ui_surfaces` default and
        // example (adds `allowed` for provider and model); every field type is
        // unchanged (sealed-schema diff of live 399 `24189cff…` against
        // `a6aacc6e…`; no other plugin's contract changed). A tree pinned in
        // 399, or still pinned in 395, stays valid verbatim until a normal
        // write replaces it.
        const CHAT_ROUTER_R399_BLOB: &str = "24189cff333c4b56c93f038796649e6f03591aaae87489cb134287d7a09093ca";
        const CHAT_ROUTER_PICKER_ALLOWED_CONTRACT: &str = "16aa98e37cd7151bc1fb8d397c8c74d8d1106867ece436fc0183da29bd94c83b";
        // Native ZeroClaw picker (2026-12-04, picker-native-zeroclaw-20261204).
        // chat_router changes only the Models surface (`schema` and `purpose`
        // in the `ui_surfaces` default and example: picker:2 on `threetched`
        // config methods); every field type is unchanged. Hashes from opblob
        // seal-plugins of the live blob `a6aacc6e…` and of this source (op_blob
        // state_contract_hash; the live one reproduces PICKER_ALLOWED). A tree
        // pinned in 399/395 stays valid verbatim until a normal write replaces it.
        const CHAT_ROUTER_LIVE_A6AACC6E_BLOB: &str = "a6aacc6e7ce453596866bda1d260d9f86d3e13f1d11d9a9e9af094d62c02e808";
        const CHAT_ROUTER_NATIVE_PICKER_CONTRACT: &str = "50623d1eb38ca0888d1d4fdac83b30bee6691688d146a2fe71e2ff42039796c3";
        let selected = catalog
            .plugin(plugin_id)
            .context("plugin absent from admitted catalog")?;
        let contract = self.contract_hash(catalog, plugin_id)?;
        ensure!(
            selected.schema_hash == expected || contract == expected
                || (persisted_projection && plugin_id == "tunnel"
                    && contract == TUNNEL_V1_1_CONTRACT
                    && matches!(expected, TUNNEL_V1_BLOB | TUNNEL_V1_CONTRACT))
                || (persisted_projection && plugin_id == "chat_router"
                    && contract == CHAT_ROUTER_SHELL_CONTRACT
                    && matches!(expected, CHAT_ROUTER_PRE_SHELL_BLOB | CHAT_ROUTER_PRE_SHELL_CONTRACT))
                || (persisted_projection && plugin_id == "chat_response"
                    && contract == CHAT_RESPONSE_AI_SDK_CONTRACT
                    && matches!(expected, CHAT_RESPONSE_R391_BLOB | CHAT_RESPONSE_R391_CONTRACT))
                || (persisted_projection && plugin_id == "chat_router"
                    && contract == CHAT_ROUTER_SURFACES_CONTRACT
                    && matches!(expected, CHAT_ROUTER_R391_BLOB | CHAT_ROUTER_R391_CONTRACT))
                || (persisted_projection && plugin_id == "chat_router"
                    && contract == CHAT_ROUTER_PICKER_CONTRACT
                    && matches!(expected, CHAT_ROUTER_R395_BLOB | CHAT_ROUTER_R395_CONTRACT))
                || (persisted_projection && plugin_id == "chat_router"
                    && contract == CHAT_ROUTER_PICKER_ALLOWED_CONTRACT
                    && matches!(expected, CHAT_ROUTER_R399_BLOB | CHAT_ROUTER_PICKER_CONTRACT
                        | CHAT_ROUTER_R395_BLOB | CHAT_ROUTER_R395_CONTRACT))
                || (persisted_projection && plugin_id == "chat_router"
                    && contract == CHAT_ROUTER_NATIVE_PICKER_CONTRACT
                    && matches!(expected, CHAT_ROUTER_LIVE_A6AACC6E_BLOB | CHAT_ROUTER_PICKER_ALLOWED_CONTRACT
                        | CHAT_ROUTER_R399_BLOB | CHAT_ROUTER_PICKER_CONTRACT
                        | CHAT_ROUTER_R395_BLOB | CHAT_ROUTER_R395_CONTRACT))
                || (persisted_projection && plugin_id == "project"
                    && contract == PROJECT_PICKER_CONTRACT
                    && matches!(expected, PROJECT_R395_BLOB | PROJECT_R395_CONTRACT)),
            "state schema pin mismatch for {plugin_id}"
        );
        let current = Catalog::sealed_plugin(&self.catalog_dir, plugin_id)?;
        ensure!(
            current.schema_hash == selected.schema_hash
                && current.sealed_schema_json == selected.sealed_schema_json,
            "sealed plugin changed since bridge admission"
        );
        serde_json::from_value(current.schema.context("sealed plugin schema unavailable")?)
            .map_err(Into::into)
    }

    /// State pin. Stable across a purpose-only reseal; the blob hash is not.
    pub(super) fn contract_hash(&self, catalog: &Catalog, plugin_id: &str) -> Result<String> {
        let sealed = catalog
            .plugin(plugin_id)
            .context("plugin absent from admitted catalog")?
            .sealed_schema_json
            .as_deref()
            .context("sealed plugin schema absent")?;
        op_blob::blob::state_contract_hash(sealed)
            .map_err(|error| anyhow::anyhow!("state contract hash for {plugin_id}: {error}"))
    }

    fn private_directory(
        &self,
        scope: &StateScope,
        create: bool,
    ) -> Result<Option<PrivateProjectionDirectory>> {
        ensure!(
            matches!(scope, StateScope::Private { .. }),
            "public state is not a private namespace"
        );
        let key = scope_key(scope)?;
        if create {
            Ok(Some(self.private_root.prepare_child(&key)?))
        } else {
            self.private_root.open_child(&key)
        }
    }

    /// Verify and visit every record after `after`, whose predecessor hash is
    /// `previous` (genesis for 0). Linear in the records visited.
    fn walk_records(
        ledger: &SnowballLedger,
        after: u64,
        previous: String,
        mut visit: impl FnMut(SnowballLine) -> Result<()>,
    ) -> Result<u64> {
        let mut sequence = after;
        let mut previous = previous;
        ledger.visit_after(after, |content| {
            ensure!(content.len() <= MAX_RECORD_BYTES, "bridge ledger record encoding invalid");
            let line: SnowballLine = serde_json::from_str(content).context("decode bridge ledger line")?;
            let record = &line.record;
            // The edge is bound to its event; its chain link and cause are
            // checked by the owner when it folds the line.
            ensure!(line.edge.extra.event_id == record.event.event_id
                && line.edge.extra.event_hash == record.event.event_hash,
                "bridge ledger edge is not bound to its event");
            // The first record of a ledger persisted before the Keccak
            // change links to the legacy (MD5) genesis hash, and legacy
            // records verify under MD5 by their stored hash length (see
            // ChainEvent::verify). Every later link must match exactly.
            ensure!(record.version == 1 && record.event.event_id == sequence + 1
                && (record.event.prev_hash == previous
                    || (sequence == 0
                        && record.event.prev_hash == op_state_store::legacy_genesis_hash()))
                && record.event.verify(),
                "bridge ledger event hash or linkage invalid");
            validate_scope(&record.owner)?;
            let payload = record.event.input_payload.as_ref().context("bridge event binding absent")?;
            ensure!(serde_json::to_value(payload)? == serde_json::json!({"record_digest": binding(&record.owner, &record.action)?}),
                "bridge ledger state/scope binding invalid");
            if let StateScope::Private { principal_id, session_id } = &record.owner {
                ensure!(&record.event.actor_id == principal_id && record.event.session_id.as_ref() == Some(session_id),
                    "bridge ledger actor/session binding invalid");
            }
            let expected_hash = record.action.effective_hash(&record.event.plugin_id)?;
            ensure!(record.event.result_effective_hash == expected_hash, "bridge ledger state digest invalid");
            if let Some(publication) = record.action.identity_publication() {
                ensure!(publication.generation > 0 && !publication.schema_hash.is_empty()
                    && blake3::Hash::from_hex(&publication.state_hash).is_ok(),
                    "identity publication attribution is invalid");
            }
            for publication in record.action.publications() {
                ensure!(publication.state.as_ref().is_none_or(Value::is_object), "durable state root is not an object");
                validate_scope(&publication.scope)?;
                path_segments(&publication.plugin_id, &publication.object_path)?;
            }
            previous = record.event.event_hash.clone();
            sequence = sequence.checked_add(1).filter(|id| *id <= i64::MAX as u64)
                .context("bridge ledger sequence exhausted")?;
            let event_id = record.event.event_id;
            visit(line)?;
            Ok(event_id)
        })
    }

    /// Walk the retained history: from genesis when the whole chain is on the
    /// sled, otherwise from the newest checkpoint (tail only).
    fn walk_available(&self, visit: impl FnMut(SnowballLine) -> Result<()>) -> Result<u64> {
        if self.ledger.has_full_history()? {
            return Self::walk_records(&self.ledger, 0, genesis_hash(), visit);
        }
        let header = self.ledger.checkpoint_header()?.context("bridge ledger history pruned without a checkpoint")?;
        Self::walk_records(&self.ledger, header.last_event_id, header.head_hash, visit)
    }

    fn scope_class(owner: &StateScope) -> &'static str {
        match owner {
            StateScope::Public => "host",
            StateScope::Private { .. } => "container",
        }
    }

    /// What caused `action` in `owner`'s episode, from current derived state.
    fn cause_for(&self, owner: &StateScope, action: &LedgerAction) -> Cause {
        let operation = match action {
            LedgerAction::Terminal { operation_id, .. } => Some(operation_id.as_str()),
            LedgerAction::Control { record, .. } => Some(record.context.operation_id.as_str()),
            _ => None,
        };
        if let Some(state) = operation.and_then(|id| self.operations.get(&(owner.clone(), id.to_owned()))) {
            return Cause::CausedBy { attempt_hash: state.attempt_hash().to_owned() };
        }
        Cause::Follows { previous_hash: self.episode_heads.get(owner).cloned() }
    }

    fn operation_of(action: &LedgerAction) -> Option<&str> {
        match action {
            LedgerAction::Attempt { operation_id, .. } | LedgerAction::Terminal { operation_id, .. } => Some(operation_id),
            LedgerAction::Control { record, .. } => Some(&record.context.operation_id),
            LedgerAction::State { .. } => None,
        }
    }

    fn edge_input<'a>(&'a self, record: &'a LedgerRecord, episode: &'a str, identity: PublicIdentity) -> EdgeInput<'a> {
        EdgeInput {
            episode,
            event_id: record.event.event_id,
            event_hash: &record.event.event_hash,
            actor_id: if record.event.actor_id.is_empty() { edges::SYSTEM_ACTOR } else { &record.event.actor_id },
            plugin_id: &record.event.plugin_id,
            method: record.event.method_name.as_deref(),
            operation_id: Self::operation_of(&record.action),
            cause: self.cause_for(&record.owner, &record.action),
            identity,
            prev_edge_hash: &self.edge_tip,
        }
    }

    /// Public identity for the edge: the runtime's schema-filtered view when
    /// installed, otherwise what the scope itself names.
    fn public_identity(&self, owner: &StateScope, actor: &str, capability: Option<&str>) -> PublicIdentity {
        let mut identity = self
            .identity_source
            .as_ref()
            .and_then(|source| source(owner, actor))
            .unwrap_or_default();
        if let StateScope::Private { session_id, .. } = owner {
            identity.session_id.get_or_insert_with(|| session_id.clone());
        }
        identity.authority_scope = capability.filter(|c| !c.is_empty()).map(str::to_owned);
        identity.scope_class = Self::scope_class(owner).into();
        identity
    }

    /// Verify a line's edge against derived state, then fold the record and
    /// the edge. The single path for append and replay.
    pub(super) fn accept_line(&mut self, line: &SnowballLine) -> Result<()> {
        let episode = scope_key(&line.record.owner)?;
        edges::verify_edge(&line.edge, self.edge_input(&line.record, &episode, PublicIdentity::default()))?;
        ensure!(line.edge.extra.identity.scope_class == Self::scope_class(&line.record.owner),
            "snowball edge scope class differs from its record");
        self.accept_metadata(&line.record)?;
        self.episode_heads.insert(line.record.owner.clone(), line.record.event.event_hash.clone());
        self.edge_tip = line.edge.extra.edge_hash.clone();
        edges::fold_identity_row(&mut self.identity_rows, &line.edge)
    }

    pub(super) fn set_identity_source(&mut self, source: IdentitySource) {
        self.identity_source = Some(source);
    }

    pub(super) fn identity_rows(&self) -> Vec<edges::IdentityRow> {
        self.identity_rows.values().cloned().collect()
    }

    pub(super) fn accept_metadata(&mut self, record: &LedgerRecord) -> Result<()> {
        self.accept_operation(record)?;
        self.index_execution_control(record)?;
        self.index_owner_definitions(record)?;
        for publication in record.action.publications() {
            self.latest.insert(
                (publication.scope.clone(), publication.plugin_id.clone()),
                (record.event.event_id, publication.clone()),
            );
            self.heads.insert(
                (publication.scope.clone(), publication.plugin_id.clone()),
                ProjectionHead {
                    event_id: record.event.event_id,
                    event_hash: record.event.event_hash.clone(),
                    schema_hash: publication.schema_hash.clone(),
                    state_hash: state_hash(publication.state.as_ref())?,
                },
            );
        }
        if let Some(publication) = record.action.identity_publication() {
            self.identity_head = Some(IdentityProjectionHead {
                head: ProjectionHead {
                    event_id: record.event.event_id,
                    event_hash: record.event.event_hash.clone(),
                    schema_hash: publication.schema_hash.clone(),
                    state_hash: publication.state_hash.clone(),
                },
                generation: publication.generation,
            });
        }
        self.tip = Some(record.event.clone());
        Ok(())
    }

    pub(super) fn append(
        &mut self,
        catalog: &Catalog,
        owner: StateScope,
        op: &CoreMutation,
        schema_hash: &str,
        action: LedgerAction,
    ) -> Result<AuditEvent> {
        self.require_available()?;
        validate_scope(&owner)?;
        let schema = self.pin(catalog, &op.plugin_id, schema_hash)?;
        let payload = simd_json::json!({"record_digest": binding(&owner, &action)?});
        let kind = match &action {
            LedgerAction::Attempt { .. } => OperationType::MethodCall,
            LedgerAction::Terminal { .. } => OperationType::Custom("method_outcome".into()),
            LedgerAction::State { .. } => OperationType::PropertySet,
            LedgerAction::Control { .. } => OperationType::Custom("execution_checkpoint".into()),
        };
        let decision = if matches!(
            &action,
            LedgerAction::Terminal {
                status: MethodRecoveryStatus::Failed,
                ..
            }
        ) {
            op_state_store::Decision::Deny
        } else {
            op_state_store::Decision::Allow
        };
        let event_id = self
            .at_event_id()
            .checked_add(1)
            .filter(|id| *id <= i64::MAX as u64)
            .context("bridge event identity exhausted")?;
        let mut event = AuditEvent::new(
            event_id,
            self.prev_hash(),
            op.actor_id.clone(),
            op.plugin_id.clone(),
            schema.version,
            kind,
            format!("{}:{}", op.object_path, op.member_name),
            schema.tags,
            decision,
            &payload,
        );
        if let StateScope::Private {
            principal_id,
            session_id,
        } = &owner
        {
            ensure!(
                op.actor_id == *principal_id,
                "operation actor differs from verified principal"
            );
            event.session_id = Some(session_id.clone());
        }
        event.capability_id = Some(op.capability_id.clone());
        event.method_name = (!op.member_name.is_empty()).then(|| op.member_name.clone());
        event.result_effective_hash = action.effective_hash(&op.plugin_id)?;
        event.event_hash = event.compute_hash();
        let record = LedgerRecord {
            version: 1,
            owner,
            event,
            action,
        };
        // The edge (cause, point id, actor, public identity) is built from the
        // same derived state replay uses, before anything becomes durable.
        let episode = scope_key(&record.owner)?;
        let actor = if record.event.actor_id.is_empty() { edges::SYSTEM_ACTOR } else { record.event.actor_id.as_str() };
        let identity = self.public_identity(&record.owner, actor, record.event.capability_id.as_deref());
        let edge = edges::build_edge(self.edge_input(&record, &episode, identity))?;
        let line = SnowballLine { record, edge };
        let encoded = serde_json::to_string(&line)?;
        ensure!(
            encoded.len() <= MAX_RECORD_BYTES,
            "bridge ledger record exceeds byte bound"
        );
        // Durable on the sled (record + newline fsynced) before anything is
        // acknowledged or folded into derived state.
        match self.ledger.append(event_id, &encoded) {
            Ok(()) => {
                if let Err(error) = self.accept_line(&line) {
                    self.failure = Some("durable ledger metadata reconciliation failed".into());
                    return Err(error);
                }
                if self.chain_tip.is_some() {
                    self.state_lags = true;
                }
                self.chain_tip = None;
                let every = super::snowball_ledger::checkpoint_every();
                if every > 0 && self.ledger.since_checkpoint().unwrap_or(0) >= every {
                    // The append is already durable. A failed checkpoint does
                    // not replay the ledger on the next start.
                    if let Err(error) = self.write_checkpoint() {
                        tracing::warn!(%error, "bridge ledger checkpoint deferred");
                    }
                }
                Ok(line.record.event)
            }
            Err(_) => {
                self.failure = Some("Snowball ledger append or fsync barrier uncertain".into());
                bail!("bridge ledger append outcome unknown; reopen for recovery; do not retry");
            }
        }
    }

    fn recover_pending(
        &self,
        catalog: &Catalog,
        scope: &StateScope,
        pending: &projection_shm::PendingDocumentPublication,
        latest: &BTreeMap<(StateScope, String), (u64, Publication)>,
    ) -> Result<()> {
        // Only bridge-generated publication tokens can be reconciled here.
        ensure!(
            pending.operation_id.starts_with("bridge-"),
            "pending state publication belongs to another owner"
        );
        let ids = if pending.plugin_ids.is_empty() {
            vec![pending.plugin_id.clone()]
        } else {
            pending.plugin_ids.clone()
        };
        let mut documents = ProjectionDocuments::new();
        for id in &ids {
            let (_, publication) = latest.get(&(scope.clone(), id.clone())).context(
                "pending bridge publication has no durable predecessor; explicit recovery required",
            )?;
            self.pin_projection(catalog, id, &publication.schema_hash)?;
            documents.insert(
                id.clone(),
                publication
                    .state
                    .as_ref()
                    .map(serde_json::to_vec)
                    .transpose()?,
            );
        }
        let result = match scope {
            StateScope::Public => projection_shm::recover_projection_batch_in(
                &self.state_dir,
                &ids,
                &pending.operation_id,
                || Ok((documents, ())),
            )?,
            StateScope::Private { .. } => self
                .private_directory(scope, false)?
                .context("private namespace absent")?
                .recover_documents(&ids, &pending.operation_id, || Ok((documents, ())))?,
        };
        match result {
            ProjectionBatchPublication::Committed { .. } => Ok(()),
            ProjectionBatchPublication::Pending { error, .. } => {
                Err(error.context("bridge projection remains pending"))
            }
        }
    }

    /// True when committed SHM holds a different tree than the checkpoint.
    /// An absent projection is not a difference: recovery may publish it.
    /// A different tree is the newer live copy and must not be overwritten.
    fn live_state_differs(
        &self,
        scope: &StateScope,
        plugin: &str,
        state: Option<&Value>,
    ) -> Result<bool> {
        let ids = [plugin.to_owned()];
        let snapshot = match scope {
            StateScope::Public => {
                projection_shm::read_projection_snapshot_in(&self.state_dir, &ids)?
            }
            StateScope::Private { .. } => match self.private_directory(scope, false)? {
                Some(directory) => directory.read_snapshot(&ids)?,
                None => return Ok(false),
            },
        };
        let Some(bytes) = snapshot.states.get(plugin) else {
            return Ok(false);
        };
        let live: Value = serde_json::from_slice(bytes)?;
        Ok(state_hash(Some(&live))? != state_hash(state)?)
    }

    fn publish_recovered(&self, scope: &StateScope, documents: ProjectionDocuments) -> Result<()> {
        let token = format!("bridge-{}", uuid::Uuid::new_v4());
        let ids: Vec<_> = documents.keys().cloned().collect();
        let result = match scope {
            StateScope::Public => projection_shm::commit_projection_batch_durable_in(
                &self.state_dir,
                &ids,
                &token,
                |_| Ok((documents, ())),
            )?,
            StateScope::Private { .. } => self
                .private_directory(scope, true)?
                .expect("prepared namespace")
                .commit_documents_durable(&ids, &token, |_| Ok((documents, ())))?,
        };
        match result {
            ProjectionBatchPublication::Committed { .. } => Ok(()),
            ProjectionBatchPublication::Pending { error, .. } => {
                Err(error.context("bridge state recovery publication pending"))
            }
        }
    }

    pub(super) fn commit(
        &mut self,
        catalog: &Catalog,
        owner: StateScope,
        commit: BackendCommit,
        terminal: Option<(String, MethodRecoveryStatus, String, Option<String>)>,
    ) -> Result<StateCommit> {
        self.commit_with_updates(catalog, owner, commit, Vec::new(), terminal, None)
    }

    pub(super) fn snapshot(
        &self,
        catalog: &Catalog,
        scope: &StateScope,
        plugin: &str,
        path: &str,
        redact_public: bool,
    ) -> Result<Option<CommittedStateSnapshot>> {
        self.require_available()?;
        validate_scope(scope)?;
        path_segments(plugin, path)?;
        let selected = catalog
            .plugin(plugin)
            .context("plugin absent from sealed catalog")?;
        let schema = self.pin(catalog, plugin, &selected.schema_hash)?;
        let ids = [plugin.to_owned()];
        let snapshot = match scope {
            StateScope::Public => {
                projection_shm::read_projection_snapshot_in(&self.state_dir, &ids)?
            }
            StateScope::Private { .. } => {
                let Some(directory) = self.private_directory(scope, false)? else {
                    ensure!(
                        !self.heads.contains_key(&(scope.clone(), plugin.to_owned())),
                        "durable private namespace is missing; explicit recovery required"
                    );
                    return Ok(None);
                };
                directory.read_snapshot(&ids)?
            }
        };
        self.pin(catalog, plugin, &selected.schema_hash)?;
        let Some(bytes) = snapshot.states.get(plugin) else {
            if let Some(head) = self.heads.get(&(scope.clone(), plugin.to_owned())) {
                ensure!(
                    head.state_hash == state_hash(None)?,
                    "durable state is missing from committed SHM"
                );
            }
            return Ok(None);
        };
        let raw: Value = serde_json::from_slice(bytes)?;
        let head = self.heads.get(&(scope.clone(), plugin.to_owned()));
        let mut event_id = head.map_or(0, |head| head.event_id);
        if let Some(head) = head {
            self.pin_projection(catalog, plugin, &head.schema_hash)?;
            ensure!(
                head.state_hash == state_hash(Some(&raw))?,
                "committed SHM differs from the durable bridge state"
            );
        } else if *scope == StateScope::Public && plugin == "identity_sled" {
            if let Some(identity) = &self.identity_head {
                // A dedicated owner may legitimately publish newer metadata
                // outside this ledger. Never fence or misattribute that state.
                // Purpose-only reseals keep the state contract and change the
                // blob hash, so the stored pin is checked the same way as a head.
                if self.pin(catalog, plugin, &identity.head.schema_hash).is_ok()
                    && snapshot.generation >= identity.generation
                    && identity.head.state_hash == state_hash(Some(&raw))?
                {
                    event_id = identity.head.event_id;
                }
            }
        }
        let value = match scope {
            StateScope::Public if redact_public => {
                let Some(public) = public_state(plugin, &schema, raw)? else {
                    return Ok(None);
                };
                public
            }
            _ => raw,
        };
        let Some(object) = select_object(&value, plugin, path)? else {
            return Ok(None);
        };
        Ok(Some(CommittedStateSnapshot {
            effective_hash: state_hash(Some(object))?,
            state: object.clone(),
            event_id,
            generation: snapshot.generation,
            schema_hash: selected.schema_hash.clone(),
        }))
    }

    fn frame(
        &self,
        catalog: &Catalog,
        scope: &StateScope,
        plugin: &str,
        initial: bool,
    ) -> Result<Option<StateChange>> {
        let path = op_plugins::canonical::plugin_path(plugin);
        let snapshot = self.snapshot(catalog, scope, plugin, &path, true)?;
        let head = self
            .heads
            .get(&(scope.clone(), plugin.to_owned()))
            .or_else(|| {
                (*scope == StateScope::Public && plugin == "identity_sled")
                    .then_some(self.identity_head.as_ref())
                    .flatten()
                    .filter(|identity| {
                        snapshot
                            .as_ref()
                            .is_some_and(|state| state.event_id == identity.head.event_id)
                    })
                    .map(|identity| &identity.head)
            });
        if snapshot.is_none() && (initial || head.is_none()) {
            return Ok(None);
        }
        let entry = catalog
            .plugin(plugin)
            .context("state plugin absent from catalog")?;
        // No frame for a sealed private-only policy on the public channel.
        if matches!(scope, StateScope::Public) && snapshot.is_none() {
            let schema = self.pin(catalog, plugin, &entry.schema_hash)?;
            if public_state(plugin, &schema, serde_json::json!({}))?.is_none() {
                return Ok(None);
            }
        }
        let generation = match &snapshot {
            Some(snapshot) => snapshot.generation,
            None => match scope {
                StateScope::Public => {
                    projection_shm::read_projection_snapshot_in(
                        &self.state_dir,
                        &[plugin.to_owned()],
                    )?
                    .generation
                }
                StateScope::Private { .. } => {
                    self.private_directory(scope, false)?
                        .context("private state namespace absent")?
                        .read_snapshot(&[plugin.to_owned()])?
                        .generation
                }
            },
        };
        Ok(Some(StateChange {
            change_id: uuid::Uuid::new_v4().to_string(),
            event_id: head.map_or(0, |head| head.event_id),
            plugin_id: plugin.to_owned(),
            object_path: path,
            change_type: if snapshot.is_some() {
                ChangeType::PropertySet as i32
            } else {
                ChangeType::ObjectRemoved as i32
            },
            member_name: String::new(),
            old_value: None,
            new_value: snapshot
                .as_ref()
                .map(|snapshot| json_to_proto_value(&snapshot.state)),
            tags_touched: entry.tags.clone(),
            event_hash: head.map(|head| head.event_hash.clone()).unwrap_or_default(),
            timestamp: Some(now_timestamp()),
            actor_id: String::new(),
            frame_kind: if initial {
                StateFrameKind::InitialState as i32
            } else {
                StateFrameKind::Update as i32
            },
            schema_hash: entry.schema_hash.clone(),
            catalog_hash: catalog.hash().to_owned(),
            state_generation: generation,
        }))
    }
}

impl BridgeCore {
    /// Open the bridge's Snowball ledger (on its identity sled), restore the
    /// newest verified checkpoint, and reconstruct committed SHM projections
    /// before returning. Startup does not replay the ledger. Never falls
    /// back to memory or to the retired Cozo `bridge-core` store.
    pub fn open(catalog: Catalog, ledger_dir: PathBuf) -> Result<Self> {
        let persistent = PersistentCore::open(&catalog, ledger_dir)?;
        let (notice_tx, _) = broadcast::channel(1024);
        Ok(Self {
            inner: Arc::new(BridgeCoreInner {
                commit: Mutex::new(()),
                catalog,
                fixture: None,
                persistent: Some(Mutex::new(persistent)),
                notice_tx: Some(notice_tx),
            }),
        })
    }

    /// Install the runtime's public-identity view for edges (no secrets).
    pub(crate) fn set_identity_source(&self, source: IdentitySource) -> Result<()> {
        let mut owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.set_identity_source(source);
        Ok(())
    }

    /// Every identity's aggregate row (compliance `cc_entities` shape).
    pub fn identity_rows(&self) -> Result<Vec<edges::IdentityRow>> {
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        Ok(owner.identity_rows())
    }

    /// Vectorization input for one episode (scope) after `after`, in the
    /// compliance `cc_chunks` shape. Text is only what each sealed plugin
    /// schema describes (shared schema filter); the caller applies the
    /// personal/soul exclusion before embedding, as for the sled ledger.
    pub fn export_compliance_chunks(&self, scope: &StateScope, after: u64)
        -> Result<Vec<edges::ComplianceChunk>> {
        validate_scope(scope)?;
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        let catalog = &self.inner.catalog;
        let mut chunks = Vec::new();
        owner.walk_available(|line| {
            let SnowballLine { record, edge } = line;
            if &record.owner != scope || record.event.event_id <= after {
                return Ok(());
            }
            let heading = match &edge.extra.method {
                Some(method) => format!("{}.{method}", edge.extra.plugin_id),
                None => edge.extra.plugin_id.clone(),
            };
            let mut lines = vec![format!("plugin: {}", edge.extra.plugin_id)];
            if let Some(method) = &edge.extra.method {
                lines.push(format!("method: {method}"));
            }
            lines.push(format!("edge: {} {}", edge.kind, edge.to_id));
            for publication in record.action.publications() {
                let (Some(state), Some(sealed)) = (
                    publication.state.as_ref(),
                    catalog.plugin(&publication.plugin_id).and_then(|plugin| plugin.sealed_schema_json.as_deref()),
                ) else { continue };
                let Ok(schema) = serde_json::from_str::<Value>(sealed) else { continue };
                for field in op_state_store::schema_projection::described_fields(&schema, state) {
                    let label = if field.description.is_empty() { field.path } else { format!("{} ({})", field.path, field.description) };
                    lines.push(format!("{label}: {}", field.value));
                }
            }
            let text = lines.join("\n");
            chunks.push(edges::filtered(&edges::ComplianceChunk {
                id: edge.extra.point_id.clone(),
                document_id: edge.source_document_id.clone(),
                version_id: edge.id.clone(),
                parent_chunk_id: edge.to_id.clone(),
                classification: edge.kind.clone(),
                status: "current".into(),
                heading,
                token_estimate: (text.len() as u64).div_ceil(4),
                text,
                citation: edge.from_id.clone(),
                content_hash: record.event.event_hash.clone(),
                source_url: format!("snowball://bridge-ledger/{}", record.event.event_id),
                seq: record.event.event_id,
            })?);
            Ok(())
        })?;
        Ok(chunks)
    }

    /// Vectorization point: seal the ledger tail behind a hash-bound
    /// checkpoint so the next start replays only what follows it.
    pub fn checkpoint_ledger(&self) -> Result<u64> {
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let mut owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        Ok(owner.write_checkpoint()?.last_event_id)
    }

    /// Metadata-only durable wakes. Consumers must filter scope and use the
    /// state_committed bit before emitting state-change doorbells.
    pub fn subscribe_commits(&self) -> broadcast::Receiver<StateNotice> {
        self.notices().subscribe()
    }

    /// Explicit recovery for an admitted domain-recovery method. Reads never
    /// call this. Unknown multi-namespace outcomes require a full reopen, while
    /// a missing durable predecessor is an error rather than an invented tree.
    pub fn recover_projection_from_ledger(
        &self,
        scope: &StateScope,
        plugin_id: &str,
    ) -> Result<()> {
        validate_scope(scope)?;
        ensure!(
            plugin_id != "identity_sled",
            "identity recovery belongs to its paired owner"
        );
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let mut owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        let (event_id, publication) = owner
            .latest
            .get(&(scope.clone(), plugin_id.to_owned()))
            .cloned()
            .context("no durable bridge tree exists for explicit recovery")?;
        owner.pin_projection(&self.inner.catalog, plugin_id, &publication.schema_hash)?;
        let pending = match scope {
            StateScope::Public => {
                projection_shm::pending_projection_publication_in(&owner.state_dir)?
            }
            StateScope::Private { .. } => owner
                .private_directory(scope, false)?
                .map(|directory| directory.pending_document())
                .transpose()?
                .flatten(),
        };
        let outcome = if let Some(pending) = pending {
            ensure!(
                pending.plugin_id == plugin_id
                    && (pending.plugin_ids.is_empty()
                        || (pending.plugin_ids.len() == 1 && pending.plugin_ids[0] == plugin_id)),
                "multi-plugin pending publication requires full durable reopen"
            );
            owner.recover_pending(
                &self.inner.catalog,
                scope,
                &pending,
                &BTreeMap::from([(
                    (scope.clone(), plugin_id.to_owned()),
                    (event_id, publication),
                )]),
            )
        } else {
            let documents = BTreeMap::from([(
                plugin_id.to_owned(),
                publication
                    .state
                    .as_ref()
                    .map(serde_json::to_vec)
                    .transpose()?,
            )]);
            owner.publish_recovered(scope, documents)
        };
        if outcome.is_err() {
            owner.failure = Some("explicit projection recovery did not commit".into());
        }
        outcome
    }

    pub fn committed_snapshot(
        &self,
        scope: &StateScope,
        plugin_id: &str,
        object_path: &str,
    ) -> Result<Option<CommittedStateSnapshot>> {
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.snapshot(&self.inner.catalog, scope, plugin_id, object_path, true)
    }

    /// Native policy evaluation only. Never serialize this raw observation to
    /// a consumer; the caller must first admit the exact target method.
    pub(crate) fn backend_snapshot(
        &self,
        scope: &StateScope,
        plugin_id: &str,
        object_path: &str,
    ) -> Result<Option<CommittedStateSnapshot>> {
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.snapshot(&self.inner.catalog, scope, plugin_id, object_path, false)
    }

    pub fn committed_subscription(
        &self,
        scope: &StateScope,
        include_initial_state: bool,
    ) -> Result<(Vec<StateChange>, broadcast::Receiver<StateNotice>)> {
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        validate_scope(scope)?;
        let receiver = self.notices().subscribe();
        let mut frames = Vec::new();
        if include_initial_state {
            for plugin in self.inner.catalog.plugins() {
                if matches!(scope, StateScope::Private { .. }) && plugin.id == "identity_sled" {
                    continue;
                }
                if let Some(frame) = owner.frame(&self.inner.catalog, scope, &plugin.id, true)? {
                    frames.push(frame);
                }
            }
        }
        Ok((frames, receiver))
    }

    pub fn committed_frame(
        &self,
        scope: &StateScope,
        notice: &StateNotice,
    ) -> Result<Option<StateChange>> {
        if scope != &notice.scope || !notice.state_committed {
            return Ok(None);
        }
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.frame(&self.inner.catalog, scope, &notice.plugin_id, false)
    }

    pub fn journal_events(
        &self,
        scope: &StateScope,
        from: u64,
        to: u64,
    ) -> Result<Vec<JournalEvent>> {
        validate_scope(scope)?;
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .context("durable bridge required")?
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        let mut events = Vec::new();
        owner.walk_available(|line| {
            let record = line.record;
            if &record.owner == scope
                && (from == 0 || record.event.event_id >= from)
                && (to == 0 || record.event.event_id <= to)
            {
                events.push(journal_event(&record.event));
            }
            Ok(())
        })?;
        Ok(events)
    }

    pub fn verify_journal(&self, from: u64, to: u64) -> Result<ChainVerification> {
        if self.inner.persistent.is_none() {
            return Ok(self.journal().verify(from, to));
        }
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| anyhow::anyhow!("bridge commit owner poisoned"))?;
        let owner = self
            .inner
            .persistent
            .as_ref()
            .expect("checked persistent owner")
            .lock()
            .map_err(|_| anyhow::anyhow!("durable bridge owner poisoned"))?;
        owner.require_available()?;
        let mut count = 0;
        owner.walk_available(|line| {
            let record = line.record;
            if (from == 0 || record.event.event_id >= from)
                && (to == 0 || record.event.event_id <= to)
            {
                count += 1;
            }
            Ok(())
        })?;
        Ok(ChainVerification {
            valid: true,
            events_verified: count,
            errors: Vec::new(),
        })
    }

    pub fn commit_backend_state(
        &self,
        mut commit: BackendCommit,
    ) -> std::result::Result<MutationOutcome, CoreRejection> {
        let result = commit.result.take();
        let _boundary = self
            .inner
            .commit
            .lock()
            .map_err(|_| reject(ErrorCode::Internal, "bridge commit owner poisoned"))?;
        let mut owner = self
            .inner
            .persistent
            .as_ref()
            .ok_or_else(|| reject(ErrorCode::Internal, "durable bridge required"))?
            .lock()
            .map_err(|_| reject(ErrorCode::Internal, "durable bridge owner poisoned"))?;
        let state = owner
            .commit(&self.inner.catalog, commit.scope.clone(), commit, None)
            .map_err(|_| {
                reject(
                    ErrorCode::Internal,
                    "authoritative state commit failed; inspect durable recovery before retry",
                )
            })?;
        let event = journal_event(&state.event);
        let change = owner
            .frame(
                &self.inner.catalog,
                &state.scope,
                &state.event.plugin_id,
                false,
            )
            .map_err(|_| {
                reject(
                    ErrorCode::Internal,
                    "committed state projection unavailable",
                )
            })?
            .unwrap_or_else(|| self.metadata_frame(&state));
        self.notify_committed(&state);
        Ok(MutationOutcome {
            event,
            change,
            result,
        })
    }

    pub(super) fn notify_committed(&self, state: &StateCommit) {
        for (scope, plugin_id, _) in &state.published {
            let _ = self.notices().send(StateNotice {
                scope: scope.clone(),
                plugin_id: plugin_id.clone(),
                event_id: state.event.event_id,
                state_committed: true,
            });
        }
    }

    fn metadata_frame(&self, state: &StateCommit) -> StateChange {
        StateChange {
            change_id: uuid::Uuid::new_v4().to_string(),
            event_id: state.event.event_id,
            plugin_id: state.event.plugin_id.clone(),
            object_path: state.object_path.clone(),
            change_type: ChangeType::MethodCall as i32,
            member_name: state.event.method_name.clone().unwrap_or_default(),
            old_value: None,
            new_value: None,
            tags_touched: state.event.tags_touched.clone(),
            event_hash: state.event.event_hash.clone(),
            timestamp: Some(journal_event(&state.event).timestamp),
            actor_id: state.event.actor_id.clone(),
            frame_kind: StateFrameKind::Update as i32,
            schema_hash: self
                .inner
                .catalog
                .plugin(&state.event.plugin_id)
                .map(|plugin| plugin.schema_hash.clone())
                .unwrap_or_default(),
            catalog_hash: self.inner.catalog.hash().to_owned(),
            state_generation: state
                .published
                .iter()
                .find(|(scope, plugin, _)| {
                    scope == &state.scope && plugin == &state.event.plugin_id
                })
                .map_or(0, |(_, _, generation)| *generation),
        }
    }
}
/// Locator relations restored with a checkpoint (all disposable indexes).
const INDEX_RELATIONS: [&str; 5] = [
    "bridge_control_latest",
    "bridge_control_events",
    "bridge_owner_definition_sources",
    "bridge_owner_definition_catalog",
    "bridge_owner_definition_management_catalog",
];

/// Derived state at a checkpoint. Built from the existing ledger types; no
/// separate schema. Written by reference, read owned.
#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct CheckpointState<'a> {
    tip: Option<AuditEvent>,
    heads: Vec<(StateScope, String, &'a ProjectionHead)>,
    identity_head: Option<&'a IdentityProjectionHead>,
    operations: Vec<(StateScope, String, &'a OperationState)>,
    control_stats: Vec<(StateScope, &'a op_execution_tracker::ExecutionStats)>,
    active_controls: Vec<(StateScope, String, &'a op_execution_tracker::ExecutionRecord)>,
    latest: Vec<(u64, &'a Publication)>,
    edge_tip: &'a str,
    episode_heads: Vec<(StateScope, &'a String)>,
    identity_rows: Vec<&'a edges::IdentityRow>,
    index: BTreeMap<String, NamedRows>,
    #[serde(default, skip_serializing_if = "slice_is_empty")]
    omitted: &'a [OmittedSpan],
}

fn slice_is_empty(spans: &[OmittedSpan]) -> bool {
    spans.is_empty()
}

/// Inclusive event ids that stay on the sled and are not in derived state.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct OmittedSpan {
    first_event_id: u64,
    last_event_id: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckpointStateOwned {
    tip: Option<AuditEvent>,
    heads: Vec<(StateScope, String, ProjectionHead)>,
    identity_head: Option<IdentityProjectionHead>,
    operations: Vec<(StateScope, String, OperationState)>,
    control_stats: Vec<(StateScope, op_execution_tracker::ExecutionStats)>,
    active_controls: Vec<(StateScope, String, op_execution_tracker::ExecutionRecord)>,
    latest: Vec<(u64, Publication)>,
    edge_tip: String,
    episode_heads: Vec<(StateScope, String)>,
    identity_rows: Vec<edges::IdentityRow>,
    index: BTreeMap<String, NamedRows>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    omitted: Vec<OmittedSpan>,
}

fn refuse_if_bridge_is_running() -> Result<()> {
    let path = std::env::var_os("OPDBUS_READY_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/run/opdbus/runit-ready/op-grpc-bridge"));
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).context("read bridge ready receipt"),
    };
    let value: Value = serde_json::from_slice(&bytes).context("decode bridge ready receipt")?;
    let Some(pid) = value.get("pid").and_then(|pid| pid.as_u64()) else {
        return Ok(());
    };
    let stat = match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).context("read bridge process identity"),
    };
    if let Some(expected) = value.get("start_time_ticks").and_then(|ticks| ticks.as_u64()) {
        let fields = stat
            .rsplit_once(") ")
            .context("bridge process identity is invalid")?
            .1;
        let actual = fields
            .split_ascii_whitespace()
            .nth(19)
            .and_then(|ticks| ticks.parse::<u64>().ok());
        if actual != Some(expected) {
            return Ok(());
        }
    }
    bail!("op-grpc-bridge is running as pid {pid}; stop it before acknowledge-omitted");
}

/// Record the unapplied tail and checkpoint past it. Does not fold those lines.
pub(super) fn acknowledge_omitted(root: &std::path::Path) -> Result<super::AcknowledgedOmission> {
    refuse_if_bridge_is_running()?;
    ensure!(
        root.join("chain").is_dir(),
        "bridge ledger has no chain directory: {}",
        root.display()
    );
    let (ledger, checkpoint) = SnowballLedger::open(root)?;
    let checkpoint = checkpoint.context("bridge ledger checkpoint is unreadable")?;
    let folded = checkpoint.as_ref().map(|cp| cp.header.last_event_id).unwrap_or(0);
    let mut seen = 0_u64;
    let mut last_seen = folded;
    let mut edge_tip: Option<String> = None;
    let mut episode_heads: BTreeMap<StateScope, String> = BTreeMap::new();
    ledger.visit_after(folded, |text| {
        let line: SnowballLine =
            serde_json::from_str(text).context("bridge ledger line is not JSON")?;
        let id = line.record.event.event_id;
        ensure!(
            !line.edge.extra.edge_hash.is_empty(),
            "bridge ledger line {id} has no edge hash"
        );
        seen += 1;
        last_seen = id;
        edge_tip = Some(line.edge.extra.edge_hash);
        episode_heads.insert(line.record.owner, line.record.event.event_hash);
        Ok(id)
    })?;
    if seen == 0 {
        return Ok(super::AcknowledgedOmission {
            acknowledged: false,
            first_event_id: None,
            last_event_id: None,
            checkpoint_event_id: None,
            dropped_count: None,
        });
    }
    let first = folded.checked_add(1).context("bridge ledger sequence exhausted")?;
    let (durable_id, durable_hash) = ledger
        .durable_tip()?
        .context("bridge ledger tail disappeared during acknowledge")?;
    ensure!(
        durable_id == last_seen,
        "bridge ledger durable tip {durable_id} is not the visited tip {last_seen}"
    );
    let parsed: SnowballLine = serde_json::from_str(&ledger.read_record(last_seen)?)
        .context("durable tip is not a ledger line")?;
    ensure!(
        parsed.record.event.event_id == last_seen,
        "durable tip event id does not match its line"
    );
    ensure!(
        parsed.record.event.event_hash == durable_hash,
        "durable tip event hash does not match its line"
    );
    ensure!(parsed.record.event.verify(), "durable tip event hash does not verify");
    let span = OmittedSpan { first_event_id: first, last_event_id: last_seen };
    let state_bytes = match checkpoint {
        Some(checkpoint) => {
            let mut state: CheckpointStateOwned = serde_json::from_slice(&checkpoint.state)
                .context("decode bridge ledger checkpoint state")?;
            state.tip = Some(parsed.record.event);
            state.edge_tip = edge_tip.context("omitted tail has no edge")?;
            for (owner, hash) in episode_heads {
                if let Some(existing) = state.episode_heads.iter_mut().find(|(scope, _)| scope == &owner)
                {
                    existing.1 = hash;
                } else {
                    state.episode_heads.push((owner, hash));
                }
            }
            state.omitted.push(span);
            serde_json::to_vec(&state)?
        }
        None => {
            let edge_tip = edge_tip.as_deref().context("omitted tail has no edge")?;
            let episode_heads: Vec<(StateScope, &String)> = episode_heads
                .iter()
                .map(|(scope, hash)| (scope.clone(), hash))
                .collect();
            let omitted = [span];
            let state = CheckpointState {
                tip: Some(parsed.record.event),
                heads: Vec::new(),
                identity_head: None,
                operations: Vec::new(),
                control_stats: Vec::new(),
                active_controls: Vec::new(),
                latest: Vec::new(),
                edge_tip,
                episode_heads,
                identity_rows: Vec::new(),
                index: BTreeMap::new(),
                omitted: &omitted,
            };
            serde_json::to_vec(&state)?
        }
    };
    let header = ledger.checkpoint_over_gap(last_seen, &durable_hash, state_bytes)?;
    Ok(super::AcknowledgedOmission {
        acknowledged: true,
        first_event_id: Some(first),
        last_event_id: Some(last_seen),
        checkpoint_event_id: Some(header.last_event_id),
        dropped_count: Some(seen),
    })
}

#[cfg(test)]
mod checkpoint_ledger_encoding_contracts {
    use super::LedgerAction;

    #[test]
    fn legacy_attempt_binding_does_not_gain_optional_attribution() {
        let original = br#"{"kind":"attempt","operation_id":"00000000-0000-0000-0000-000000000001","schema_hash":"schema","arguments_digest":"arguments"}"#;
        let action: LedgerAction = serde_json::from_slice(original).unwrap();
        assert_eq!(serde_json::to_vec(&action).unwrap(), original);
    }

    #[test]
    fn legacy_terminal_binding_does_not_gain_null_result_digest() {
        let original = br#"{"kind":"terminal","operation_id":"00000000-0000-0000-0000-000000000001","status":"completed","code":"completed","publications":[]}"#;
        let action: LedgerAction = serde_json::from_slice(original).unwrap();
        assert_eq!(serde_json::to_vec(&action).unwrap(), original);
    }
}

#[cfg(test)]
#[test]
fn legacy_state_binding_does_not_gain_orchestration_metadata() {
    let original = br#"{"kind":"state","publications":[]}"#;
    let action: LedgerAction = serde_json::from_slice(original).unwrap();
    assert_eq!(serde_json::to_vec(&action).unwrap(), original);
}

#[cfg(test)]
mod snowball_checkpoint_contracts {
    use super::*;
    use op_cozo_store::{DataValue, Num};

    fn bare(dir: &std::path::Path) -> PersistentCore {
        let (ledger, _) = SnowballLedger::open(&dir.join("ledger")).unwrap();
        let private = dir.join("shm/.bridge-private");
        std::fs::create_dir_all(dir.join("shm")).unwrap();
        let owner = PersistentCore {
            ledger,
            index: CozoGraphShuttle::new_in_memory().unwrap(),
            latest: BTreeMap::new(),
            edge_tip: edges::edge_genesis_hash(),
            episode_heads: BTreeMap::new(),
            identity_rows: IdentityRows::new(),
            identity_source: None,
            catalog_dir: dir.join("catalog"),
            state_dir: dir.join("shm").display().to_string(),
            private_root: PrivateProjectionDirectory::prepare(&private).unwrap(),
            tip: None,
            chain_tip: None,
            state_lags: false,
            omitted: Vec::new(),
            heads: BTreeMap::new(),
            identity_head: None,
            operations: BTreeMap::new(),
            failure: None,
            control_stats: BTreeMap::new(),
            active_controls: BTreeMap::new(),
        };
        owner.reset_control_index().unwrap();
        owner.reset_owner_definition_index().unwrap();
        owner
    }

    fn tip(id: u64, prev: String) -> AuditEvent {
        let mut event = AuditEvent::new(id, prev, "actor".into(), "plugin".into(), "1".into(),
            OperationType::PropertySet, "/p:m".into(), Vec::new(), op_state_store::Decision::Allow,
            &simd_json::json!({"record_digest": "x"}));
        event.event_hash = event.compute_hash();
        event
    }

    #[test]
    fn checkpoint_is_rejected_when_the_boundary_record_differs_from_the_tip() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = bare(dir.path());
        let event = tip(1, genesis_hash());
        writer.ledger.append(1, r#"{"placeholder":1}"#).unwrap();
        writer.tip = Some(event.clone());
        writer.heads.insert((StateScope::Public, "plugin".into()), ProjectionHead {
            event_id: 1, event_hash: event.event_hash.clone(), schema_hash: "s".into(), state_hash: "h".into() });
        writer.latest.insert((StateScope::Public, "plugin".into()), (1, Publication {
            scope: StateScope::Public, plugin_id: "plugin".into(), schema_hash: "s".into(),
            object_path: "/p".into(), operation_id: "op".into(), state: Some(serde_json::json!({"a": 1})) }));
        let header = writer.write_checkpoint().unwrap();
        assert_eq!((header.last_event_id, header.head_hash.as_str()), (1, event.event_hash.as_str()));
        drop(writer);

        let (_, checkpoint) = SnowballLedger::open(&dir.path().join("ledger")).unwrap();
        let mut reader = bare(dir.path());
        assert!(reader.restore_checkpoint(checkpoint.unwrap().unwrap()).is_err());
    }

    #[test]
    fn checkpoint_restores_derived_state_and_index_bound_to_the_tip() {
        let dir = tempfile::tempdir().unwrap();
        let mut writer = bare(dir.path());
        let event = tip(1, genesis_hash());
        let record = LedgerRecord { version: 1, owner: StateScope::Public, event: event.clone(),
            action: LedgerAction::State { publications: Vec::new(), orchestration: None } };
        let identity = writer.public_identity(&StateScope::Public, "actor", None);
        let episode = scope_key(&record.owner).unwrap();
        let edge = edges::build_edge(writer.edge_input(&record, &episode, identity)).unwrap();
        let line = SnowballLine { record, edge };
        writer.ledger.append(1, &serde_json::to_string(&line).unwrap()).unwrap();
        writer.accept_line(&line).unwrap();
        assert_eq!(writer.identity_rows().len(), 1);
        writer.tip = Some(event.clone());
        writer.control_stats.insert(StateScope::Public, Default::default());
        writer.latest.insert((StateScope::Public, "plugin".into()), (1, Publication {
            scope: StateScope::Public, plugin_id: "plugin".into(), schema_hash: "s".into(),
            object_path: "/p".into(), operation_id: "op".into(), state: Some(serde_json::json!({"a": 1})) }));
        writer.control_query(
            "?[scope,operation_id,event_id,event_hash] <- [['public','op',1,$hash]] \
             :put bridge_control_latest {scope,operation_id => event_id,event_hash}",
            BTreeMap::from([("hash".into(), DataValue::Str(event.event_hash.as_str().into()))]), true).unwrap();
        let line_edge_hash = writer.edge_tip.clone();
        writer.write_checkpoint().unwrap();
        drop(writer);

        let (_, checkpoint) = SnowballLedger::open(&dir.path().join("ledger")).unwrap();
        let mut reader = bare(dir.path());
        let (after, previous) = reader.restore_checkpoint(checkpoint.unwrap().unwrap()).unwrap();
        assert_eq!((after, previous.as_str()), (1, event.event_hash.as_str()));
        assert_eq!(reader.at_event_id(), 1);
        assert!(reader.control_stats.contains_key(&StateScope::Public));
        assert!(reader.latest.contains_key(&(StateScope::Public, "plugin".to_owned())));
        // Edge chain head and the identity row come back bound to the tip.
        assert_eq!(reader.edge_tip, line_edge_hash);
        let rows = reader.identity_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].extra.edges[0].point_id,
            edges::ledger_event_point_id(
                if event.actor_id.is_empty() { edges::SYSTEM_ACTOR } else { &event.actor_id },
                None, &event.event_hash).to_string());
        let rows = reader.control_query("?[event_id] := *bridge_control_latest[_, 'op', event_id, _]",
            BTreeMap::new(), false).unwrap();
        assert_eq!(rows.rows, vec![vec![DataValue::Num(Num::Int(1))]]);
        // Nothing after the checkpoint: the tail replay visits zero records.
        assert_eq!(PersistentCore::walk_records(&reader.ledger, after, previous, |_| Ok(())).unwrap(), 0);
    }
}
