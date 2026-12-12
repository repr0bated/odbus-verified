//! Cognitive state plugin — GB.Cognitive.
//!
//! Declares the cognitive tools compiled into `op-grpc-bridge`. The bridge owns
//! the runtime and publishes its read-only projection to D-Bus under
//! `/org/opdbus/v1/plugins/cognitive`; there is no separately supervised
//! cognitive service or plugin-owned listener configuration.
//!
//! The canonical schema (every sealed method and request/response field)
//! lives in the `cognitive_schema()` function below.

use anyhow::Result;
use async_trait::async_trait;
use op_state::{ApplyResult, Checkpoint, DiffMetadata, PluginCapabilities, StateDiff, StatePlugin};
use op_state_store::PluginSchema;
use op_state_store::SideEffect;
use serde::{Deserialize, Serialize};
use simd_json::OwnedValue as Value;

pub use super::cognitive_agents::CatalogExecutionOutput;
use super::plugin_scaffold_helpers::method_decl_from_schemars_with_output;

// =============================================================================
// PLUGIN ENTRY: identity and typed schema seed
// =============================================================================

const PLUGIN_NAME: &str = "cognitive";
const PLUGIN_VERSION: &str = "5.0.0";
const PLUGIN_CATEGORY: &str = "service";
const PLUGIN_DESCRIPTION: &str = "Bridge-owned cognitive tools — memory, code context, and grounded query capabilities compiled into op-grpc-bridge. THE PLUGIN IS THE SCHEMA: every method, tool, property, and field is declared here. Downstream inherits.";
const PLUGIN_DISPLAY_NAME: &str = "GB.Cognitive";

// =============================================================================
// PLUGIN BODY: D-Bus-backed behavior only
// =============================================================================

pub struct CognitivePlugin;

impl CognitivePlugin {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CognitivePlugin {
    fn default() -> Self {
        Self::new()
    }
}

// ── StatePlugin impl ─────────────────────────────────────────────────────────

#[async_trait]
impl StatePlugin for CognitivePlugin {
    fn name(&self) -> &str {
        PLUGIN_NAME
    }
    fn version(&self) -> &str {
        PLUGIN_VERSION
    }

    fn schema(&self) -> Option<PluginSchema> {
        let mut schema = cognitive_schema();
        super::common::oscal::ensure_category_metadata_fields(&mut schema);
        Some(schema.subsidiary(|capability| matches!(
            capability,
            "cognitive.code_review_orchestrator"
                | "cognitive.context_manager"
                | "cognitive.invoke"
                | "cognitive.memory.write"
                | "cognitive.python_pro"
                | "cognitive.read"
                | "cognitive.rust_pro"
                | "cognitive.sequential_thinking"
                | "cognitive.typescript_pro"
                | "workflows.read"
                | "workflows.write"
        ) || super::cognitive_agents::agent_methods_are_conversational(capability)))
    }

    /// The cognitive runtime is a compiled component of `op-grpc-bridge`.
    ///
    /// Availability is derived from inventory registration plus the bridge's
    /// compile-time dependency, never from a runit directory. This keeps schema
    /// consumers and reflection activation stable after the standalone service
    /// definition is removed.
    fn is_available(&self) -> bool {
        true
    }

    fn unavailable_reason(&self) -> String {
        "cognitive is compiled into op-grpc-bridge and has no external service dependency".into()
    }

    async fn calculate_diff(&self, current: &Value, desired: &Value) -> Result<StateDiff> {
        // This StatePlugin publishes the bridge-owned projection only. Cognitive
        // mutations are the declared tool methods below and flow through the
        // MutationEngine; there is no declarative service configuration to apply.
        Ok(StateDiff {
            plugin: self.name().into(),
            actions: Vec::new(),
            metadata: DiffMetadata {
                timestamp: chrono::Utc::now().timestamp(),
                current_hash: format!("{:x}", md5::compute(simd_json::to_string(current)?)),
                desired_hash: format!("{:x}", md5::compute(simd_json::to_string(desired)?)),
            },
        })
    }

    async fn apply_state(&self, diff: &StateDiff) -> Result<ApplyResult> {
        let errors = (!diff.actions.is_empty())
            .then(|| {
                "cognitive state is bridge-owned and read-only; invoke a declared cognitive tool method instead"
                    .to_string()
            })
            .into_iter()
            .collect::<Vec<_>>();
        Ok(ApplyResult {
            success: errors.is_empty(),
            changes_applied: Vec::new(),
            errors,
            checkpoint: None,
        })
    }

    async fn verify_state(&self, _desired: &Value) -> Result<bool> {
        Ok(true)
    }

    async fn create_checkpoint(&self) -> Result<Checkpoint> {
        anyhow::bail!("cognitive has no plugin-owned mutable state to checkpoint")
    }

    async fn rollback(&self, _checkpoint: &Checkpoint) -> Result<()> {
        anyhow::bail!("cognitive has no plugin-owned mutable state to roll back")
    }

    fn capabilities(&self) -> PluginCapabilities {
        PluginCapabilities {
            supports_rollback: false,
            supports_checkpoints: false,
            supports_verification: true,
            atomic_operations: false,
        }
    }
}

// ── Schema-derived state for cognitive ─────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AuthStatus {
    None,
    ChromeProfile,
    Cookie,
    ApiKey,
}

impl Default for AuthStatus {
    fn default() -> Self {
        Self::None
    }
}

fn default_auth_status() -> AuthStatus {
    AuthStatus::default()
}

fn example_auth_status() -> AuthStatus {
    AuthStatus::ChromeProfile
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GeminiMode {
    Query,
    DeepResearch,
}

impl Default for GeminiMode {
    fn default() -> Self {
        Self::Query
    }
}

fn default_gemini_mode() -> GeminiMode {
    GeminiMode::default()
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryOperation {
    Store,
    Retrieve,
    Query,
    Delete,
    ListNamespaces,
    Stats,
}

fn example_memory_operation() -> MemoryOperation {
    MemoryOperation::Store
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum NamespaceKind {
    Project,
    Session,
    Database,
    Workflow,
    Agent,
    Cron,
    Custom,
}

fn example_memory_namespace_kind() -> Option<NamespaceKind> {
    Some(NamespaceKind::Project)
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    Url,
    Text,
    File,
}

fn example_source_type() -> SourceType {
    SourceType::Url
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FileType {
    Source,
    Test,
    Config,
    Docs,
    Build,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ActivityType {
    ToolCall,
    Query,
    ContextSwitch,
    Error,
    Idle,
    ReturnFromIdle,
    FileOpened,
    EditApplied,
    BuildError,
    TestFailure,
    DiffViewed,
    SymbolNavigated,
}

impl Default for ActivityType {
    fn default() -> Self {
        Self::Query
    }
}

fn default_activity_type() -> ActivityType {
    ActivityType::default()
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CodeIndexMode {
    /// Index a single in-memory file from the live workspace. (Repomix zip
    /// ingestion is retired from the knowledge loop, 2026-09-19.)
    Source,
}

impl Default for CodeIndexMode {
    fn default() -> Self {
        Self::Source
    }
}

fn default_code_index_mode() -> CodeIndexMode {
    CodeIndexMode::default()
}

// Defaults matching the bridge-owned schema contract
fn default_bridge_owned() -> bool {
    true
}

fn default_true() -> bool {
    true
}

fn default_execution_model() -> String {
    "in_process".to_string()
}

fn default_queries_remaining() -> i64 {
    0
}

fn default_queries_limit() -> i64 {
    50
}

fn default_notebook_count() -> i64 {
    0
}

fn default_depth() -> u8 {
    3
}

fn default_memory_limit() -> i64 {
    50
}

fn default_code_search_limit() -> u8 {
    8
}

fn default_code_context_limit() -> u8 {
    6
}

fn default_session_id() -> String {
    "default".to_string()
}

fn example_memory_namespace() -> Option<String> {
    Some("project:op-dbus".to_string())
}

fn example_code_search_query() -> String {
    "how is wireguard identity verified".to_string()
}

fn example_code_search_language() -> Option<String> {
    Some("rust".to_string())
}

fn example_collection() -> Option<String> {
    // Stored collection name kept for existing deployments.
    Some("repomix_rag".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Citation {
    #[schemars(description = "Cited text passage")]
    pub text: Option<String>,
    #[schemars(description = "Source document identifier")]
    pub source: Option<String>,
    #[schemars(description = "Page or location within source")]
    pub page: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SourceInfo {
    #[schemars(description = "Unique source identifier", extend("readOnly" = true))]
    pub id: String,
    #[schemars(description = "Source title")]
    pub title: Option<String>,
    #[schemars(description = "Source transport type", example = example_source_type())]
    pub source_type: SourceType,
    #[serde(default)]
    #[schemars(description = "Tags attached to this source")]
    pub tags: Vec<String>,
    #[schemars(description = "ISO-8601 creation timestamp", extend("readOnly" = true))]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeminiQueryRequest {
    #[schemars(description = "Natural-language query")]
    pub query: String,
    #[schemars(description = "Optional grounding context")]
    pub context: Option<String>,
    #[serde(default = "default_gemini_mode")]
    #[schemars(description = "Query mode")]
    pub mode: GeminiMode,
    #[serde(default = "default_depth")]
    #[schemars(
        range(min = 1, max = 5),
        description = "Deep-research depth (1-5, default 3)"
    )]
    pub depth: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryToolInput {
    #[schemars(
        description = "Memory operation to perform",
        example = example_memory_operation()
    )]
    pub operation: MemoryOperation,
    #[schemars(
        description = "Namespace name (e.g. project:op-dbus, session:abc)",
        example = example_memory_namespace()
    )]
    pub namespace: Option<String>,
    #[schemars(
        description = "Kind of namespace (used when creating)",
        example = example_memory_namespace_kind()
    )]
    pub namespace_kind: Option<NamespaceKind>,
    #[schemars(description = "Entry key within namespace")]
    pub key: Option<String>,
    #[schemars(description = "Value to store (any JSON)")]
    pub value: Option<serde_json::Value>,
    #[serde(default)]
    #[schemars(description = "Tags for the entry")]
    pub tags: Vec<String>,
    #[schemars(description = "Substring pattern for key search (used in query)")]
    pub key_pattern: Option<String>,
    #[serde(default = "default_memory_limit")]
    #[schemars(description = "Max results (default 50)")]
    pub limit: i64,
}

/// Stable HOT facade for durable memory recall. The operation is fixed by the
/// server and cannot be changed by caller input.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryRecallInput {
    #[schemars(description = "Optional durable memory namespace")]
    pub namespace: Option<String>,
    #[schemars(description = "Optional substring pattern for entry keys")]
    pub key_pattern: Option<String>,
    #[serde(default)]
    #[schemars(description = "Optional exact tag filters")]
    pub tags: Vec<String>,
    #[serde(default = "default_memory_limit")]
    #[schemars(range(min = 1, max = 200), description = "Maximum matches")]
    pub limit: i64,
}

/// Stable HOT facade for durable memory storage. The operation is fixed to
/// `store` after validation.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryStoreInput {
    #[schemars(description = "Durable memory namespace")]
    pub namespace: String,
    #[schemars(description = "Namespace kind, used when creating the namespace")]
    pub namespace_kind: Option<NamespaceKind>,
    #[schemars(description = "Entry key within the namespace")]
    pub key: String,
    #[schemars(description = "JSON value to store")]
    pub value: serde_json::Value,
    #[serde(default)]
    #[schemars(description = "Tags attached to the entry")]
    pub tags: Vec<String>,
}

/// Typed input for `memory_retrieve`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryRetrieveInput {
    #[schemars(description = "Namespace that owns the entry")]
    pub namespace: String,
    #[schemars(description = "Exact entry key")]
    pub key: String,
}

/// Typed input for `memory_query` (Cozo key/tag query within a namespace).
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryQueryInput {
    #[schemars(description = "Namespace to query")]
    pub namespace: String,
    #[schemars(description = "Optional key prefix/pattern filter")]
    pub key_pattern: Option<String>,
    #[serde(default)]
    #[schemars(description = "Only entries carrying every listed tag")]
    pub tags: Vec<String>,
    #[serde(default = "default_memory_limit")]
    #[schemars(description = "Maximum entries to return (default 50)")]
    pub limit: i64,
}

/// Typed input for `memory_semantic_query` (Qdrant semantic recall mirrored
/// from namespace memory; requires the semantic shuttle).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemorySemanticQueryInput {
    #[schemars(description = "Natural-language query text")]
    pub query: String,
    #[schemars(description = "Optional namespace to scope the recall")]
    pub namespace: Option<String>,
    #[schemars(description = "Optional key prefix/pattern filter")]
    pub key_pattern: Option<String>,
    #[schemars(description = "Container (identity) that owns the mirrored vectors")]
    pub container_id: Option<String>,
    #[serde(default = "default_memory_limit")]
    #[schemars(description = "Maximum entries to return (default 50)")]
    pub limit: i64,
}

/// Typed input for `memory_delete`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryDeleteInput {
    #[schemars(description = "Namespace that owns the entry")]
    pub namespace: String,
    #[schemars(description = "Exact entry key to delete")]
    pub key: String,
}

/// Operation-specific inputs for the language executor agents.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum PythonExecutorInput {
    Run {
        code: String,
        args: Vec<String>,
    },
    Test {
        path: String,
        args: Vec<String>,
    },
    Lint {
        path: String,
        #[serde(default)]
        fix: bool,
    },
    Format {
        path: String,
    },
    Typecheck {
        path: String,
    },
    Install {
        packages: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum JavaScriptExecutorInput {
    Run { path: String, script: String },
    Test { path: String },
    Lint { path: String },
    Format { path: String },
    Typecheck { path: String },
    Install { path: String },
}

/// Operation-specific workflow inputs and authenticated child steps.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkflowAgentStep {
    pub agent_type: String,
    pub operation: String,
    pub arguments: serde_json::Value,
    pub condition: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum WorkflowAgentInput {
    RunWorkflow {
        steps: Option<Vec<WorkflowAgentStep>>,
        context: Option<String>,
    },
    ListSteps {
        steps: Option<Vec<WorkflowAgentStep>>,
        context: Option<String>,
    },
    Validate {
        steps: Option<Vec<WorkflowAgentStep>>,
        context: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum WorkflowAgentOutput {
    Run {
        ok: bool,
        workflow_agent: String,
        steps_completed: usize,
        results: Vec<serde_json::Value>,
        context: Option<String>,
    },
    List {
        workflow_agent: String,
        steps: Vec<serde_json::Value>,
    },
    Validate {
        valid: bool,
        workflow_agent: String,
        errors: Vec<serde_json::Value>,
        steps: Vec<serde_json::Value>,
    },
}

/// Operations of the advisor (persona) agents.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdvisorOperation {
    Consult,
    Review,
    Explain,
    Recommend,
    Advise,
    Analyze,
    Help,
}

/// Typed input for `specialist`: a persona assembled per call from the shared
/// piece pool (behaviours, knowledge, examples, executor capabilities) and
/// answered by the selected router model. This replaces static advisor
/// personas; nothing about the specialist is fixed ahead of the call.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpecialistInput {
    #[schemars(description = "Advisory operation to perform")]
    pub operation: AdvisorOperation,
    #[schemars(description = "The question, code, failing output or situation")]
    pub question: String,
    #[schemars(
        description = "Optional path that grounds the task (drives language/domain detection)"
    )]
    pub path: Option<String>,
    #[serde(default)]
    #[schemars(
        description = "Optional explicit domain hints (rust, dbus, network, security, ...)"
    )]
    pub domain_hints: Vec<String>,
}

/// The persona that answered a `specialist` call — kept for audit.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpecialistPersona {
    pub name: String,
    pub domains: Vec<String>,
    pub piece_ids: Vec<String>,
    pub sources: Vec<String>,
}

/// Output of `specialist`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SpecialistOutput {
    pub answer: String,
    pub persona: SpecialistPersona,
    #[schemars(
        description = "Retrieved context lines rendered into the persona (memory, activity, pushes)"
    )]
    pub context_used: usize,
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum RustProInput {
    Check {
        path: String,
    },
    Build {
        path: String,
        #[serde(default)]
        release: bool,
    },
    Test {
        path: String,
    },
    Clippy {
        path: String,
    },
    Format {
        path: String,
    },
    Run {
        path: String,
        #[serde(default)]
        release: bool,
    },
}

// HOT aliases derive from the authoritative workflows plugin contract.
pub use super::workflows_plugin::{
    QueryWorkflowsInput as WorkflowQueryInput, StartWorkflowInput as WorkflowRunInput,
};

/// Read one exact manifest-pinned PluginSchema from the sealed blob store.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SchemaReadInput {
    #[schemars(
        description = "Sealed plugin id, for example openflow, oscal_subid_registry, or snowball"
    )]
    pub plugin_id: String,
}

/// Query OSCAL routing tags across the manifest-pinned sealed schemas.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OscalSubidsInput {
    #[schemars(description = "Optional exact plugin id; omit to inspect every sealed plugin")]
    pub plugin_id: Option<String>,
    #[schemars(
        description = "Optional exact subid prefix, for example obs.service or mut.network"
    )]
    pub prefix: Option<String>,
}

/// Output for `memory_stats`: counts over the namespaces this caller may see.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryStatsOutput {
    pub total_namespaces: i64,
    pub total_entries: i64,
    pub entries_by_kind: Vec<MemoryKindCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryKindCount {
    pub kind: String,
    pub count: i64,
}

/// Semantic search over the `blob_vectors` collection of sealed plugin schemas.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearchBlobVectorsInput {
    #[schemars(description = "Free-text query, embedded for similarity search")]
    pub query: String,
    #[schemars(description = "Maximum number of results (default 10)", range(min = 1, max = 100))]
    pub limit: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearchBlobVectorsOutput {
    pub count: usize,
    pub results: Vec<BlobVectorHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BlobVectorHit {
    pub plugin_id: String,
    pub score: f32,
    pub text: String,
}

/// Output for `refresh_blob_vectors`: one embedding per active plugin schema.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RefreshBlobVectorsOutput {
    pub ok: bool,
    pub embedded: usize,
    pub collection: String,
}

/// Output for `doctor`: diagnostics of the bridge-owned cognitive runtime.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DoctorOutput {
    pub timestamp: String,
    #[schemars(description = "healthy or degraded")]
    pub overall_status: String,
    pub components: Vec<DoctorComponent>,
    pub recommendations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DoctorComponent {
    pub name: String,
    #[schemars(description = "ok, unavailable, exhausted or error")]
    pub status: String,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeSearchInput {
    #[schemars(
        description = "Natural-language or code query",
        example = example_code_search_query()
    )]
    pub query: String,
    #[schemars(description = "Restrict to a repo name")]
    pub repo: Option<String>,
    #[schemars(
        description = "Restrict to a language (e.g. rust, typescript)",
        example = example_code_search_language()
    )]
    pub language: Option<String>,
    #[schemars(description = "Restrict to a file classification")]
    pub file_type: Option<FileType>,
    #[schemars(description = "Only files whose path contains this substring")]
    pub path_contains: Option<String>,
    #[schemars(description = "Only chunks whose symbols/path contain this substring")]
    pub symbol_contains: Option<String>,
    #[serde(default)]
    #[schemars(description = "Drop test files from results")]
    pub exclude_tests: bool,
    #[serde(default = "default_true")]
    #[schemars(description = "Fuse semantic+lexical scoring and dedup to one chunk per file")]
    pub fused: bool,
    #[schemars(
        description = "Override the Qdrant collection (see qdrant plugin collections) for this search",
        example = example_collection()
    )]
    pub collection: Option<String>,
    #[serde(default = "default_code_search_limit")]
    #[schemars(range(min = 1, max = 50), description = "Max results (default 8)")]
    pub limit: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeContextInput {
    #[schemars(description = "Current query / what the agent is working on")]
    pub query: String,
    #[serde(default = "default_session_id")]
    #[schemars(
        description = "Compatibility hint; the bridge always binds this to the verified caller session"
    )]
    pub session_id: String,
    #[serde(default = "default_activity_type")]
    #[schemars(description = "Kind of activity being recorded (default 'query')")]
    pub activity_type: ActivityType,
    #[schemars(description = "Restrict retrieval to a repo")]
    pub repo: Option<String>,
    #[schemars(description = "Restrict retrieval to a language")]
    pub language: Option<String>,
    #[serde(default)]
    #[schemars(description = "Drop test files from results")]
    pub exclude_tests: bool,
    #[schemars(
        description = "Override the Qdrant collection (see qdrant plugin collections) for this context request",
        example = example_collection()
    )]
    pub collection: Option<String>,
    #[serde(default = "default_code_context_limit")]
    #[schemars(range(min = 1, max = 50), description = "Max results (default 6)")]
    pub limit: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeIndexInput {
    #[serde(default = "default_code_index_mode")]
    #[schemars(description = "Indexing mode (default 'source')")]
    pub mode: CodeIndexMode,
    #[schemars(description = "Repo name (source mode)")]
    pub repo: Option<String>,
    #[schemars(description = "File path within the repo (source mode)")]
    pub file_path: Option<String>,
    #[schemars(description = "Raw file content (source mode)")]
    pub content: Option<String>,
    #[schemars(description = "Override target collection")]
    pub collection: Option<String>,
}

/// Typed empty argument set for methods that take no parameters.
///
/// Distinct from `()`, which schemars renders as `{"type":"null"}` and therefore
/// rejects the `{}` that D-Bus/gRPC callers send for a no-argument method. This
/// renders as an object schema, so both a bare `{}` and an absent body validate.
///
/// OSCAL subid: sch.software.cognitive.no-args@v1
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NoArgs {}

/// Input for the generic `invoke_tool` method.
///
/// OSCAL subid: sch.software.cognitive.invoke-tool-input@v1
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InvokeToolInput {
    #[schemars(
        description = "Name of the tool to invoke; must exist in the cognitive ToolRegistry (e.g. cognitive_memory, search_blob_vectors)"
    )]
    pub tool_name: String,
    #[serde(default)]
    #[schemars(
        description = "Tool-specific arguments, passed verbatim to the tool executor. Shape is validated by the tool, not by the bridge arg gate."
    )]
    pub arguments: serde_json::Value,
}

/// Output for the generic `invoke_tool` method.
///
/// OSCAL subid: sch.software.cognitive.invoke-tool-output@v1
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct InvokeToolOutput {
    pub success: bool,
    pub tool_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Output for GetHealth method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetHealthOutput {
    pub bridge_owned: bool,
    pub execution_model: String,
    pub auth_status: String,
    pub queries_remaining: i64,
    pub queries_limit: i64,
}

/// Output for ListTools method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListToolsOutput {
    pub tools: Vec<String>,
}

/// Output for MemoryStore method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryStoreOutput {
    pub ok: bool,
    pub id: String,
    pub namespace: String,
    pub key: String,
    pub semantic_mirrored: bool,
}

/// Output for the memory_recall HOT facade.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryRecallOutput {
    pub entries: Vec<MemoryEntrySummary>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryEntrySummary {
    pub id: String,
    pub namespace_id: String,
    pub key: String,
    pub tags: Vec<String>,
    pub access_count: i64,
    pub updated_at: String,
}

pub use super::workflows_plugin::{
    QueryWorkflowsOutput as WorkflowQueryOutput, StartWorkflowOutput as WorkflowRunOutput,
};

/// Exact sealed schema document returned by the bridge-owned blob reader.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SchemaReadOutput {
    pub plugin_id: String,
    pub uri: String,
    pub schema_hash: String,
    pub oscal_subid_count: usize,
    pub oscal_subids: Vec<String>,
    pub schema: serde_json::Value,
}

/// One sealed schema in which an OSCAL subid occurs.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OscalSubidSource {
    pub plugin_id: String,
    pub schema_hash: String,
}

/// Deduplicated OSCAL routing tag and its sealed-schema provenance.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OscalSubidEntry {
    pub subid: String,
    pub category: String,
    pub sources: Vec<OscalSubidSource>,
}

/// Cross-blob OSCAL routing-tag index.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OscalSubidsOutput {
    pub plugin_count: usize,
    pub subid_count: usize,
    pub subids: Vec<OscalSubidEntry>,
}

/// Result from the always-loaded Rust Pro executor.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RustProOutput {
    pub success: bool,
    pub agent_type: String,
    pub agent_name: String,
    pub operation: String,
    pub data: String,
    pub metadata: serde_json::Value,
}

/// Output of every hot agent method (same shape the agent registry returns).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AgentOperationOutput {
    pub success: bool,
    pub agent_type: String,
    pub agent_name: String,
    pub operation: String,
    pub data: String,
    pub metadata: serde_json::Value,
}

/// Output for MemorySemanticQuery method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemorySemanticQueryOutput {
    pub results: Vec<MemorySemanticResult>,
    pub count: usize,
    pub container_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemorySemanticResult {
    pub id: String,
    pub score: f32,
    pub payload: serde_json::Value,
}

/// Output for MemoryRetrieve method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryRetrieveOutput {
    pub found: bool,
    pub namespace: String,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// Output for MemoryQuery method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryQueryOutput {
    pub entries: Vec<MemoryEntrySummary>,
    pub count: usize,
}

/// Output for MemoryDelete method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryDeleteOutput {
    pub ok: bool,
    pub namespace: String,
    pub key: String,
}

/// Output for MemoryListNamespaces method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryListNamespacesOutput {
    pub namespaces: Vec<MemoryNamespaceSummary>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct MemoryNamespaceSummary {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub description: Option<String>,
    pub linked_task_id: Option<String>,
    pub linked_cron: Option<String>,
}

/// Output for CodeSearch method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeSearchOutput {
    pub results: Vec<CodeRetrievalResult>,
    pub count: usize,
    pub collections: Vec<String>,
    pub retrieval_mode: String,
    pub rerank_enabled: bool,
    pub kiro_lsp_state_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeRetrievalResult {
    pub retrieval_collection: String,
    pub score: f32,
    pub repo: String,
    pub file_path: String,
    pub language: String,
    pub file_type: String,
    pub symbols: Vec<String>,
    pub doc_comments: Vec<String>,
    pub imports: Vec<String>,
    pub tags: Vec<String>,
    pub is_test: bool,
    pub line_start: i64,
    pub line_end: i64,
    pub chunk_index: i64,
    pub total_chunks: i64,
    pub content: String,
}

/// Output for CodeIndex method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeIndexOutput {
    pub ok: bool,
    pub mode: String,
    pub collection: String,
    pub files_parsed: u64,
    pub chunks_created: u64,
    pub chunks_upserted: u64,
    pub chunks_skipped: u64,
    pub errors: u64,
}

/// Output for CodeContext method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CodeContextOutput {
    pub results: Vec<CodeRetrievalResult>,
    pub count: usize,
    pub collections: Vec<String>,
    pub retrieval_mode: String,
    pub rerank_enabled: bool,
    pub kiro_lsp_state_dir: String,
    pub session_id: String,
    pub signals: serde_json::Value,
    pub retrieval_error: Option<String>,
}

/// Output for GeminiQuery method
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeminiQueryOutput {
    pub response: String,
    pub citations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(extend("x-oscal-subid" = "sch.software.plugin.cognitive.schema@v1"))]
#[schemars(extend("x-oscal-category" = "service"))]
pub struct CognitiveState {
    #[serde(default = "default_bridge_owned")]
    #[schemars(description = "True because the cognitive runtime is compiled into and owned by op-grpc-bridge", extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.bridge-owned@v1"))]
    pub bridge_owned: bool,
    #[serde(default = "default_execution_model")]
    #[schemars(description = "Cognitive runtime execution model; always in_process for this plugin", extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.execution-model@v1"))]
    pub execution_model: String,
    #[serde(default = "default_auth_status")]
    #[schemars(description = "Current authentication method", example = example_auth_status(), extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.auth-status@v1"))]
    pub auth_status: AuthStatus,
    #[serde(default = "default_queries_remaining")]
    #[schemars(description = "Queries remaining in current quota period", extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.queries-remaining@v1"))]
    pub queries_remaining: i64,
    #[serde(default = "default_queries_limit")]
    #[schemars(description = "Total queries allowed per quota period", extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.queries-limit@v1"))]
    pub queries_limit: i64,
    #[serde(default = "default_notebook_count")]
    #[schemars(description = "Number of notebooks in the library", extend("readOnly" = true), extend("x-oscal-subid" = "obs.software.plugin.cognitive.notebook-count@v1"))]
    pub notebook_count: i64,
    #[schemars(description = "R12: Gemini fallback query (requires GEMINI_API_KEY)", extend("readOnly" = true), extend("x-oscal-subid" = "exp.software.plugin.cognitive.gemini-query-request@v1"))]
    pub gemini_query_request: Option<GeminiQueryRequest>,
    #[schemars(description = "Key-value memory store with operations store/retrieve/query/delete/list_namespaces/stats", extend("readOnly" = true), extend("x-oscal-subid" = "exp.software.plugin.cognitive.memory-tool@v1"))]
    pub memory_tool: Option<MemoryToolInput>,
    #[schemars(description = "Citation sub-object: text, source, page. Inherited by grounded query responses.", extend("readOnly" = true), extend("x-oscal-subid" = "exp.software.plugin.cognitive.citation@v1"))]
    pub citation: Option<Citation>,
    #[schemars(description = "SourceInfo sub-object: id, title, source_type, tags, created_at. Inherited by source CRUD responses.", extend("readOnly" = true), extend("x-oscal-subid" = "exp.software.plugin.cognitive.source-info@v1"))]
    pub source_info: Option<SourceInfo>,
    #[schemars(description = "CodeSearchTool input: semantic+lexical search over the indexed code corpus.", extend("readOnly" = true), extend("x-oscal-subid" = "obs.service.code-rag.search@v1"))]
    pub code_search: Option<CodeSearchInput>,
    #[schemars(description = "CodeContextTool input: activity-aware context retrieval for the current session.", extend("readOnly" = true), extend("x-oscal-subid" = "exp.service.code-context.render@v1"))]
    pub code_context: Option<CodeContextInput>,
    #[schemars(description = "CodeIndexTool input: live single-file indexing into the code corpus.", extend("readOnly" = true), extend("x-oscal-subid" = "src.software.workspace.index@v1"))]
    pub code_index: Option<CodeIndexInput>,
}

// =============================================================================
// PLUGIN EXIT: publish the single PluginSchema contract
// =============================================================================

// Handler audit — where each method is actually backed:
// get_health              → fresh runtime_cognitive native runtime and quota
// list_tools              → fresh runtime_cognitive sealed method inventory
// memory_store            → embedded op_cognitive::cognitive_tools::MemoryTool::op_store
// memory_retrieve         → embedded op_cognitive::cognitive_tools::MemoryTool::op_retrieve
// memory_query            → embedded op_cognitive::cognitive_tools::MemoryTool::op_query
// memory_delete           → embedded op_cognitive::cognitive_tools::MemoryTool::op_delete
// memory_list_namespaces  → embedded op_cognitive::cognitive_tools::MemoryTool::op_list_namespaces
// code_search             → embedded op_cognitive::code_tools::CodeSearchTool
// code_index              → embedded op_cognitive::code_tools::CodeIndexTool
// code_context            → embedded op_cognitive::code_tools::CodeContextTool
// gemini_query            → embedded op_cognitive::cognitive_tools::GeminiQueryTool
// invoke_tool             → fresh runtime's exact nested method admission
// memory_recall           → cognitive_memory query operation (HOT facade)
// workflow_query          → workflows.query_workflows (HOT facade)
// workflow_run            → workflows.start_workflow (HOT facade)
// rust_pro                → eagerly registered agent_rust_pro_<operation> tool (HOT)
// schema_read             → exact manifest-pinned sealed PluginSchema (HOT)
// oscal_subids            → cross-blob OSCAL routing-tag index (HOT)
// memory_stats            → embedded CognitiveMemoryStore::get_stats_where, scoped to the caller
// search_blob_vectors     → embedded op_cognitive::blob_vectors_tool::SearchBlobVectorsTool
// refresh_blob_vectors    → embedded op_cognitive::blob_vectors_tool::RefreshBlobVectorsTool
// doctor                  → fresh runtime_cognitive diagnostics of the native runtime
pub(crate) fn cognitive_schema() -> PluginSchema {
    let root = serde_json::to_value(schemars::schema_for!(CognitiveState))
        .expect("schemars schema serializes to JSON");
    let mut schema = super::schemars_adapter::plugin_schema_from_json(
        PLUGIN_NAME,
        PLUGIN_VERSION,
        PLUGIN_DESCRIPTION,
        &root,
    );
    schema.category = PLUGIN_CATEGORY.to_string();
    schema.display_name = Some(PLUGIN_DISPLAY_NAME.to_string());

    // Add methods
    use super::plugin_scaffold_helpers::method_decl_from_schemars_with_output;

    schema.methods.insert(
        "get_health".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, GetHealthOutput>(
            "get_health",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.health@v1",
        ),
    );
    schema.methods.insert(
        "list_tools".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, ListToolsOutput>(
            "list_tools",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.tool.list@v1",
        ),
    );
    schema.methods.insert(
        "memory_store".to_string(),
        method_decl_from_schemars_with_output::<MemoryStoreInput, MemoryStoreOutput>(
            "memory_store",
            SideEffect::Mutation,
            false,
            "cognitive.memory.write",
            "mut.service.cognitive.memory.store@v1",
        ),
    );
    schema.methods.insert(
        "memory_recall".to_string(),
        method_decl_from_schemars_with_output::<MemoryRecallInput, MemoryRecallOutput>(
            "memory_recall",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.recall@v1",
        ),
    );
    schema.methods.insert(
        "memory_retrieve".to_string(),
        method_decl_from_schemars_with_output::<MemoryRetrieveInput, MemoryRetrieveOutput>(
            "memory_retrieve",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.retrieve@v1",
        ),
    );
    schema.methods.insert(
        "memory_query".to_string(),
        method_decl_from_schemars_with_output::<MemoryQueryInput, MemoryQueryOutput>(
            "memory_query",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.query@v1",
        ),
    );
    schema.methods.insert(
        "memory_delete".to_string(),
        method_decl_from_schemars_with_output::<MemoryDeleteInput, MemoryDeleteOutput>(
            "memory_delete",
            SideEffect::Mutation,
            true,
            "cognitive.memory.write",
            "mut.service.cognitive.memory.delete@v1",
        ),
    );
    schema.methods.insert(
        "memory_list_namespaces".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, MemoryListNamespacesOutput>(
            "memory_list_namespaces",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.namespace.list@v1",
        ),
    );
    schema.methods.insert(
        "code_search".to_string(),
        method_decl_from_schemars_with_output::<CodeSearchInput, CodeSearchOutput>(
            "code_search",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.code-rag.search@v1",
        ),
    );
    schema.methods.insert(
        "code_index".to_string(),
        method_decl_from_schemars_with_output::<CodeIndexInput, CodeIndexOutput>(
            "code_index",
            SideEffect::Mutation,
            false,
            "cognitive.code.write",
            "mut.service.code-rag.index@v1",
        ),
    );
    schema.methods.insert(
        "code_context".to_string(),
        method_decl_from_schemars_with_output::<CodeContextInput, CodeContextOutput>(
            "code_context",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.code-context.get@v1",
        ),
    );
    schema.methods.insert(
        "rust_pro".to_string(),
        method_decl_from_schemars_with_output::<RustProInput, CatalogExecutionOutput>(
            "rust_pro",
            SideEffect::Mutation,
            false,
            "cognitive.rust_pro",
            "mut.software.rust-pro.execute@v1",
        ),
    );
    schema.methods.insert(
        "memory_semantic_query".to_string(),
        method_decl_from_schemars_with_output::<MemorySemanticQueryInput, MemorySemanticQueryOutput>(
            "memory_semantic_query",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.semantic-query@v1",
        ),
    );
    // Hot agents: every one of these has an in-process executor registered as
    // `agent_<type>_<operation>` by op-cognitive's agent_tools; the bridge
    // maps the method to that tool after validating the operation.
    schema.methods.insert(
        "python_pro".to_string(),
        method_decl_from_schemars_with_output::<PythonExecutorInput, CatalogExecutionOutput>(
            "python_pro",
            SideEffect::Mutation,
            false,
            "cognitive.python_pro",
            "mut.software.python-pro.execute@v1",
        ),
    );
    schema.methods.insert(
        "typescript_pro".to_string(),
        method_decl_from_schemars_with_output::<JavaScriptExecutorInput, CatalogExecutionOutput>(
            "typescript_pro",
            SideEffect::Mutation,
            false,
            "cognitive.typescript_pro",
            "mut.software.typescript-pro.execute@v1",
        ),
    );
    for (method, capability, subid) in [
        (
            "sequential_thinking",
            "cognitive.sequential_thinking",
            "mut.service.sequential-thinking.execute@v1",
        ),
        (
            "context_manager",
            "cognitive.context_manager",
            "mut.service.context-manager.execute@v1",
        ),
        (
            "code_review_orchestrator",
            "cognitive.code_review_orchestrator",
            "mut.service.code-review-orchestrator.execute@v1",
        ),
    ] {
        schema.methods.insert(
            method.to_string(),
            method_decl_from_schemars_with_output::<WorkflowAgentInput, WorkflowAgentOutput>(
                method,
                SideEffect::Mutation,
                false,
                capability,
                subid,
            ),
        );
    }
    // Dynamically assembled specialist: replaces static advisor personas.
    schema.methods.insert(
        "specialist".to_string(),
        method_decl_from_schemars_with_output::<SpecialistInput, SpecialistOutput>(
            "specialist",
            SideEffect::Read,
            false,
            "cognitive.read",
            "obs.service.cognitive.specialist.consult@v1",
        ),
    );
    schema.methods.insert(
        "workflow_query".to_string(),
        method_decl_from_schemars_with_output::<WorkflowQueryInput, WorkflowQueryOutput>(
            "workflow_query",
            SideEffect::Read,
            true,
            "workflows.read",
            "obs.service.cognitive.workflow.query@v1",
        ),
    );
    schema.methods.insert(
        "workflow_run".to_string(),
        method_decl_from_schemars_with_output::<WorkflowRunInput, WorkflowRunOutput>(
            "workflow_run",
            SideEffect::Mutation,
            false,
            "workflows.write",
            "mut.service.cognitive.workflow.run@v1",
        ),
    );
    schema.methods.insert(
        "schema_read".to_string(),
        method_decl_from_schemars_with_output::<SchemaReadInput, SchemaReadOutput>(
            "schema_read",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.schema.read@v1",
        ),
    );
    super::cognitive_agents::append_catalog_methods(&mut schema);
    schema.methods.insert(
        "oscal_subids".to_string(),
        method_decl_from_schemars_with_output::<OscalSubidsInput, OscalSubidsOutput>(
            "oscal_subids",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.standard.oscal-subid-registry.subid.list@v1",
        ),
    );
    schema.methods.insert(
        "gemini_query".to_string(),
        method_decl_from_schemars_with_output::<GeminiQueryRequest, GeminiQueryOutput>(
            "gemini_query",
            SideEffect::Mutation,
            false,
            "cognitive.invoke",
            "mut.service.gemini.query@v1",
        ),
    );
    schema.methods.insert(
        "memory_stats".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, MemoryStatsOutput>(
            "memory_stats",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.memory.stats@v1",
        ),
    );
    schema.methods.insert(
        "search_blob_vectors".to_string(),
        method_decl_from_schemars_with_output::<SearchBlobVectorsInput, SearchBlobVectorsOutput>(
            "search_blob_vectors",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.blob-vectors.search@v1",
        ),
    );
    schema.methods.insert(
        "refresh_blob_vectors".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, RefreshBlobVectorsOutput>(
            "refresh_blob_vectors",
            SideEffect::Mutation,
            false,
            "cognitive.blob_vectors.write",
            "mut.service.cognitive.blob-vectors.refresh@v1",
        ),
    );
    schema.methods.insert(
        "doctor".to_string(),
        method_decl_from_schemars_with_output::<NoArgs, DoctorOutput>(
            "doctor",
            SideEffect::Read,
            true,
            "cognitive.read",
            "obs.service.cognitive.doctor@v1",
        ),
    );
    // Generic tool invocation remains a compatibility surface for provider-owned
    // tools; the sealed agent catalog below declares every built-in agent method
    // individually with its exact capability and typed contract.
    schema.methods.insert(
        "invoke_tool".to_string(),
        method_decl_from_schemars_with_output::<InvokeToolInput, InvokeToolOutput>(
            "invoke_tool",
            SideEffect::Mutation,
            false,
            "cognitive.invoke",
            "mut.service.cognitive.tool.invoke@v1",
        ),
    );

    schema.capabilities.insert(
        "cognitive.read".to_string(),
        op_state_store::CapabilityDecl {
            id: "cognitive.read".to_string(),
            description: "Grants bridge-owned cognitive reads: get_health, list_tools, doctor, memory_retrieve, memory_query, memory_list_namespaces, memory_stats, code_search, code_context, search_blob_vectors, schema_read, oscal_subids.".to_string(),
        },
    );
    schema.capabilities.insert(
        "cognitive.invoke".to_string(),
        op_state_store::CapabilityDecl {
            id: "cognitive.invoke".to_string(),
            description: "Grants generic bridge-owned invocation; target MCP methods use their own exact capabilities and the generic invoke_tool escape hatch remains excluded from the MCP projection.".to_string(),
        },
    );
    for (id, description) in [
        (
            "cognitive.sequential_thinking",
            "Grants the sealed sequential_thinking agent facade.",
        ),
        (
            "cognitive.context_manager",
            "Grants the sealed context_manager agent facade.",
        ),
        (
            "cognitive.code_review_orchestrator",
            "Grants the sealed code_review_orchestrator agent facade.",
        ),
        (
            "cognitive.rust_pro",
            "Grants the sealed rust_pro agent facade.",
        ),
        (
            "cognitive.python_pro",
            "Grants the sealed python_pro agent facade.",
        ),
        (
            "cognitive.typescript_pro",
            "Grants the sealed typescript_pro agent facade.",
        ),
    ] {
        schema.capabilities.insert(
            id.to_string(),
            op_state_store::CapabilityDecl {
                id: id.to_string(),
                description: description.to_string(),
            },
        );
    }
    schema.capabilities.insert(
        "cognitive.memory.write".to_string(),
        op_state_store::CapabilityDecl {
            id: "cognitive.memory.write".to_string(),
            description: "Grants the sealed HOT memory_store and memory_delete methods."
                .to_string(),
        },
    );
    schema.capabilities.insert(
        "cognitive.blob_vectors.write".to_string(),
        op_state_store::CapabilityDecl {
            id: "cognitive.blob_vectors.write".to_string(),
            description: "Grants the user-triggered refresh_blob_vectors rebuild of the plugin-schema vector collection.".to_string(),
        },
    );
    schema.capabilities.insert(
        "cognitive.code.write".to_string(),
        op_state_store::CapabilityDecl {
            id: "cognitive.code.write".to_string(),
            description: "Grants the sealed context-aware code_index method.".to_string(),
        },
    );
    schema.capabilities.insert(
        "workflows.read".to_string(),
        op_state_store::CapabilityDecl {
            id: "workflows.read".to_string(),
            description: "Grants the HOT workflow query facade.".to_string(),
        },
    );
    schema.capabilities.insert(
        "workflows.write".to_string(),
        op_state_store::CapabilityDecl {
            id: "workflows.write".to_string(),
            description: "Grants the HOT workflow enqueue facade.".to_string(),
        },
    );

    schema
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_plugins::cognitive_agents;
    use crate::state_plugins::common::oscal::validate_subid;
    use serde_json::Value as JVal;

    fn collect_subids(node: &JVal, out: &mut Vec<String>) {
        if let Some(subid) = node.get("x-oscal-subid").and_then(JVal::as_str) {
            out.push(subid.to_string());
        }
        if let Some(props) = node.get("properties").and_then(JVal::as_object) {
            for v in props.values() {
                collect_subids(v, out);
            }
        }
        if let Some(defs) = node
            .get("$defs")
            .or_else(|| node.get("definitions"))
            .and_then(JVal::as_object)
        {
            for v in defs.values() {
                collect_subids(v, out);
            }
        }
        if let Some(items) = node.get("items") {
            collect_subids(items, out);
        }
        if let Some(alternatives) = node
            .get("anyOf")
            .or_else(|| node.get("oneOf"))
            .and_then(JVal::as_array)
        {
            for v in alternatives {
                collect_subids(v, out);
            }
        }
    }

    #[test]
    fn all_subids_are_valid() {
        let raw = serde_json::to_value(schemars::schema_for!(CognitiveState)).unwrap();
        let mut subids = Vec::new();
        collect_subids(&raw, &mut subids);
        assert!(
            !subids.is_empty(),
            "expected at least one x-oscal-subid in the derived schema"
        );
        for subid in subids {
            validate_subid(&subid).expect("invalid subid: {subid}");
        }
    }

    #[test]
    fn bridge_owned_plugin_is_available_without_a_service_definition() {
        let plugin = CognitivePlugin::new();
        assert!(plugin.is_available());
        assert!(
            plugin
                .unavailable_reason()
                .contains("compiled into op-grpc-bridge")
        );
    }

    #[test]
    fn schema_excludes_retired_standalone_service_controls() {
        let schema = CognitivePlugin::new()
            .schema()
            .expect("cognitive must publish its bridge-owned schema");
        assert_eq!(schema.name, "cognitive");
        assert_eq!(schema.display_name.as_deref(), Some("GB.Cognitive"));

        for method in ["get_config", "set_config", "restart_service"] {
            assert!(
                !schema.methods.contains_key(method),
                "retired standalone management method {method} leaked into the schema"
            );
        }
        for field in [
            "http",
            "grpc",
            "wg_interface",
            "http_enabled",
            "grpc_enabled",
            "dbus_enabled",
            "running",
        ] {
            assert!(
                !schema.fields.contains_key(field),
                "retired standalone transport field {field} leaked into the schema"
            );
        }

        for retired_static_advisor in [
            "debugger",
            "dbus_expert",
            "network_engineer",
            "security_auditor",
        ] {
            assert!(
                !schema.methods.contains_key(retired_static_advisor),
                "static advisor persona {retired_static_advisor} must not be a schema method"
            );
        }

        let rust_pro = &schema.methods["rust_pro"];
        assert_eq!(
            rust_pro.required_capability.as_deref(),
            Some("cognitive.rust_pro")
        );
        assert_eq!(rust_pro.side_effect, SideEffect::Mutation);

        assert_eq!(
            schema.methods["memory_delete"]
                .required_capability
                .as_deref(),
            Some("cognitive.memory.write")
        );

        for (method, capability) in [
            ("sequential_thinking", "cognitive.sequential_thinking"),
            ("context_manager", "cognitive.context_manager"),
            (
                "code_review_orchestrator",
                "cognitive.code_review_orchestrator",
            ),
            ("rust_pro", "cognitive.rust_pro"),
            ("python_pro", "cognitive.python_pro"),
            ("typescript_pro", "cognitive.typescript_pro"),
        ] {
            let declaration = &schema.methods[method];
            assert_eq!(declaration.required_capability.as_deref(), Some(capability));
            assert_eq!(declaration.side_effect, SideEffect::Mutation);
        }

        for (method, capability, side_effect) in [
            ("memory_stats", "cognitive.read", SideEffect::Read),
            ("search_blob_vectors", "cognitive.read", SideEffect::Read),
            ("doctor", "cognitive.read", SideEffect::Read),
            (
                "refresh_blob_vectors",
                "cognitive.blob_vectors.write",
                SideEffect::Mutation,
            ),
        ] {
            let declaration = &schema.methods[method];
            assert_eq!(declaration.required_capability.as_deref(), Some(capability));
            assert_eq!(declaration.side_effect, side_effect);
            validate_subid(&declaration.subid).unwrap();
            assert!(schema.capabilities.contains_key(capability));
        }

        let schema_read = &schema.methods["schema_read"];
        assert_eq!(
            schema_read.required_capability.as_deref(),
            Some("cognitive.read")
        );
        assert_eq!(schema_read.subid, "obs.service.cognitive.schema.read@v1");

        let oscal_subids = &schema.methods["oscal_subids"];
        assert_eq!(
            oscal_subids.subid,
            "obs.standard.oscal-subid-registry.subid.list@v1"
        );

        let encoded = serde_json::to_string(&schema).expect("schema serializes");
        for retired_signal in ["3003", "50052", "netmaker", "op-cognitive-mcp"] {
            assert!(
                !encoded.contains(retired_signal),
                "retired standalone signal {retired_signal} leaked into the schema"
            );
        }
    }

    #[tokio::test]
    async fn state_plugin_cannot_apply_service_configuration() {
        let plugin = CognitivePlugin::new();
        let diff = plugin
            .calculate_diff(
                &simd_json::json!({"bridge_owned": true}),
                &simd_json::json!({"http": "127.0.0.1:1"}),
            )
            .await
            .expect("read-only diff calculation succeeds");
        assert!(diff.actions.is_empty());

        let forged = StateDiff {
            plugin: PLUGIN_NAME.to_string(),
            actions: vec![op_state::StateAction::Modify {
                resource: "http".to_string(),
                changes: simd_json::json!("127.0.0.1:1"),
            }],
            metadata: diff.metadata,
        };
        let result = plugin
            .apply_state(&forged)
            .await
            .expect("read-only rejection is an ApplyResult");
        assert!(!result.success);
        assert!(result.changes_applied.is_empty());
        assert!(result.errors[0].contains("bridge-owned and read-only"));

        let capabilities = plugin.capabilities();
        assert!(!capabilities.supports_checkpoints);
        assert!(!capabilities.supports_rollback);
    }
}

// Self-registration: the plugin registry discovers this via inventory
// (single source of registered plugins; no central dispatch list).
inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| std::sync::Arc::new(CognitivePlugin::new()))
}
