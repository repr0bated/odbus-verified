//! Shared capture and dispatch for the Node CLIs behind `ai_sdk` and `chat_sdk`.
//!
//! Capture runs `<node> <script> --schema` and pins the script digest.
//! Dispatch re-checks that digest and passes the admitted request as one argv
//! JSON string. `run_command` closes stdin, so the smoke-test pipe is not the
//! dispatch path.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use _3tched_fs::fuse_process::run_command;
use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use op_state::{ApplyResult, Checkpoint, DiffMetadata, PluginCapabilities, StateDiff, StatePlugin};
use op_state_store::{CapabilityDecl, MethodDecl, PluginSchema, SideEffect};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use simd_json::OwnedValue;

pub const NODE: &str = "/usr/local/lib/node-v22.23.5/bin/node";
const VERSION: &str = "1.0.0";

/// Why `prepare_schema_capture` did not pin a script.
#[derive(Debug)]
pub enum PrepareError {
    /// Node or the bundled CLI is not in this environment. The sealer skips
    /// the plugin. A later capture failure is not this case.
    Unavailable(String),
    /// Node and the script were present, and capture still failed.
    Failed(String),
}

struct SlotError {
    unavailable: bool,
    message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SdkCliState {
    pub node: String,
    pub script: String,
    pub script_sha256: String,
}

struct Captured {
    state: SdkCliState,
    input: Value,
    output: Value,
}

#[derive(Clone, Copy)]
pub enum StdoutShape {
    /// A JSON array, returned as `{ chunks }`.
    ChunkArray,
    /// One JSON object, returned as the method result.
    JsonObject,
}

pub struct SdkCliKind {
    pub plugin_name: &'static str,
    pub env_var: &'static str,
    pub fallback_relative: &'static str,
    /// Committed `tools/<cli>/schema.json`. The CLI imports the same file.
    pub schema_json: &'static str,
    /// OSCAL method subid for the one method this plugin exposes.
    pub chat_subid: &'static str,
    /// The only method name. `chat` for the SDK plugins, `judge` for `jev`.
    pub method: &'static str,
    pub stdout: StdoutShape,
}

pub struct CaptureSlot {
    slot: OnceLock<Result<Captured, SlotError>>,
}

impl CaptureSlot {
    pub const fn new() -> Self {
        Self {
            slot: OnceLock::new(),
        }
    }

    /// Keep this plugin out of the catalog this process seals.
    ///
    /// `seal-shm` and `seal-plugins` both call this. The host has Node and
    /// `dist/`, so a real capture would write the plugin into the persisted
    /// catalog. The golden chroot has neither, so its seal omits the plugin,
    /// and `build-receipt.sh` then exits 3 on `removed_from_host_persisted`.
    /// Call `prepare` only in the change that stages Node and the bundle.
    pub fn omit_until_staged(&self, kind: &SdkCliKind) {
        let _ = self.slot.get_or_init(|| {
            Err(SlotError::unavailable(anyhow::anyhow!(
                "{} withheld until Golden stages Node and {}",
                kind.plugin_name,
                kind.fallback_relative
            )))
        });
    }

    /// Pin the real CLI. Does not read `/dev/shm`.
    pub fn prepare(&self, kind: &SdkCliKind) -> std::result::Result<(), PrepareError> {
        let captured = self.slot.get_or_init(|| capture(kind));
        match captured {
            Ok(_) => Ok(()),
            Err(error) if error.unavailable => {
                Err(PrepareError::Unavailable(error.message.clone()))
            }
            Err(error) => Err(PrepareError::Failed(error.message.clone())),
        }
    }

    /// Fill the slot from the committed schema file. Build scripts call this
    /// so `schema()` does not read the live catalog. This does not hash a CLI
    /// and must not be used to seal.
    pub fn prepare_build_contract(&self, kind: &SdkCliKind) -> Result<()> {
        self.slot
            .get_or_init(|| build_contract(kind).map_err(|error| SlotError::failed(error)))
            .as_ref()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("{}", error.message))
    }

    /// Captured contract when this process prepared one. Otherwise the sealed
    /// blob, panicking when it is absent, same as threetched. An unavailable
    /// capture returns `None` so the sealer can skip the plugin.
    pub fn schema(&self, kind: &SdkCliKind) -> Option<PluginSchema> {
        match self.slot.get() {
            Some(Ok(captured)) => Some(sealed_shape(kind, captured)),
            Some(Err(error)) if error.unavailable => None,
            Some(Err(error)) => panic!(
                "{} discovery failed after the CLI was present: {}",
                kind.plugin_name, error.message
            ),
            None => Some(sealed_shape_from_catalog(kind)),
        }
    }

    fn state_value(&self, kind: &SdkCliKind) -> Result<OwnedValue> {
        match self.slot.get() {
            Some(Ok(captured)) => Ok(simd_json::serde::to_owned_value(&captured.state)?),
            Some(Err(error)) => bail!("{}", error.message),
            None => super::threetched::sealed_state(kind.plugin_name),
        }
    }
}

fn sealed_shape(kind: &SdkCliKind, captured: &Captured) -> PluginSchema {
    schema_from_capture(kind, captured)
        .expect("sdk cli contract must be representable")
        .subsidiary(|_| false)
}

fn sealed_shape_from_catalog(kind: &SdkCliKind) -> PluginSchema {
    super::threetched::sealed_schema(kind.plugin_name)
        .unwrap_or_else(|error| panic!("sealed {} schema: {error:#}", kind.plugin_name))
        .subsidiary(|_| false)
}

pub struct SdkCliPlugin {
    pub kind: &'static SdkCliKind,
    pub captured: &'static CaptureSlot,
}

#[async_trait]
impl StatePlugin for SdkCliPlugin {
    fn name(&self) -> &str {
        self.kind.plugin_name
    }
    fn version(&self) -> &str {
        VERSION
    }
    fn schema(&self) -> Option<PluginSchema> {
        self.captured.schema(self.kind)
    }
    async fn calculate_diff(
        &self,
        current: &OwnedValue,
        desired: &OwnedValue,
    ) -> Result<StateDiff> {
        ensure!(
            current == desired && *desired == self.captured.state_value(self.kind)?,
            "{} discovery descriptor is immutable",
            self.kind.plugin_name
        );
        Ok(StateDiff {
            plugin: self.kind.plugin_name.into(),
            actions: vec![],
            metadata: DiffMetadata {
                timestamp: chrono::Utc::now().timestamp(),
                current_hash: String::new(),
                desired_hash: String::new(),
            },
        })
    }
    async fn apply_state(&self, diff: &StateDiff) -> Result<ApplyResult> {
        ensure!(
            diff.plugin == self.kind.plugin_name && diff.actions.is_empty(),
            "{} discovery descriptor is immutable",
            self.kind.plugin_name
        );
        Ok(ApplyResult {
            success: true,
            changes_applied: vec![],
            errors: vec![],
            checkpoint: None,
        })
    }
    async fn verify_state(&self, desired: &OwnedValue) -> Result<bool> {
        Ok(*desired == self.captured.state_value(self.kind)?)
    }
    async fn create_checkpoint(&self) -> Result<Checkpoint> {
        bail!("{} discovery descriptor has no checkpoints", self.kind.plugin_name)
    }
    async fn rollback(&self, _: &Checkpoint) -> Result<()> {
        bail!("{} discovery descriptor has no rollback", self.kind.plugin_name)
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

pub async fn dispatch(
    method: &str,
    value: &Value,
    source: &SdkCliState,
    kind: &'static SdkCliKind,
) -> Result<Value> {
    ensure!(
        method == kind.method,
        "{} only dispatches {}",
        kind.plugin_name,
        kind.method
    );
    let method = method.to_owned();
    let value = value.clone();
    let source = source.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_on_drop = CancelOnDrop(cancelled.clone());
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let _cancel = &cancel_on_drop;
        ensure!(
            method == kind.method,
            "{} only dispatches {}",
            kind.plugin_name,
            kind.method
        );
        let script = dispatch_script(&source, kind.env_var)?;
        let request = serde_json::to_string(&value).context("encode sdk cli request")?;
        let mut command = prepared_command(&source.node, &script, &request)?;
        let output = run_command(&mut command, &cancelled)?;
        ensure!(
            output.exit == 0,
            "sdk cli exited with {}; inspect the method receipt before retrying",
            output.exit
        );
        match kind.stdout {
            StdoutShape::ChunkArray => {
                let chunks: Vec<Value> = serde_json::from_str(output.stdout.trim())
                    .context("sdk cli stdout is not a JSON array")?;
                Ok(serde_json::json!({ "chunks": chunks }))
            }
            StdoutShape::JsonObject => {
                let object: Value = serde_json::from_str(output.stdout.trim())
                    .context("sdk cli stdout is not a JSON object")?;
                ensure!(
                    object.get("model").and_then(Value::as_str).is_some_and(|model| !model.is_empty())
                        && object.get("answers").and_then(Value::as_object).is_some(),
                    "sdk cli object is missing model or answers"
                );
                Ok(object)
            }
        }
    })
    .await
    .context("sdk cli execution worker failed")??;
    Ok(result)
}

struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl SlotError {
    fn unavailable(error: anyhow::Error) -> Self {
        Self {
            unavailable: true,
            message: format!("{error:#}"),
        }
    }

    fn failed(error: anyhow::Error) -> Self {
        Self {
            unavailable: false,
            message: format!("{error:#}"),
        }
    }
}

fn committed_chat_contract(kind: &SdkCliKind) -> Result<(Value, Value)> {
    // `methods.chat.input` is the committed schema.json. A message item is a
    // UI message: `role`, `id`, and `parts`. It has no top-level `type`.
    // `parts[]` requires `type` and may carry `text`. There is no second
    // Rust struct for that object.
    let document: Value = serde_json::from_str(kind.schema_json)
        .with_context(|| format!("{} schema.json is not JSON", kind.plugin_name))?;
    let input = document
        .pointer(&format!("/methods/{}/input", kind.method))
        .cloned()
        .with_context(|| format!("schema.json is missing methods.{}.input", kind.method))?;
    let output = document
        .pointer(&format!("/methods/{}/output", kind.method))
        .cloned()
        .with_context(|| format!("schema.json is missing methods.{}.output", kind.method))?;
    for contract in [&input, &output] {
        op_blob::descriptor::validate_json_schema_field_aliases(contract)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("{} chat schema has ambiguous transport fields", kind.plugin_name))?;
    }
    Ok((input, output))
}

fn build_contract(kind: &SdkCliKind) -> Result<Captured> {
    let (input, output) = committed_chat_contract(kind)?;
    // No script digest. This contract is build compatibility evidence only.
    // Field defaults stay on the schemars shape so they do not depend on a
    // path that the golden chroot does not have.
    Ok(Captured {
        state: SdkCliState {
            node: NODE.to_owned(),
            script: kind.fallback_relative.to_owned(),
            script_sha256: String::new(),
        },
        input,
        output,
    })
}

fn capture(kind: &SdkCliKind) -> std::result::Result<Captured, SlotError> {
    let node = PathBuf::from(NODE);
    if !node.is_file() {
        return Err(SlotError::unavailable(anyhow::anyhow!(
            "node 22 is absent at {NODE}"
        )));
    }
    let script = script_path(kind).map_err(SlotError::unavailable)?;
    capture_present(kind, &node, &script).map_err(SlotError::failed)
}

fn capture_present(kind: &SdkCliKind, node: &Path, script: &Path) -> Result<Captured> {
    let script_sha256 = sha256_file(script)?;
    let output = Command::new(node)
        .arg(&script)
        .arg("--schema")
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .output()
        .with_context(|| format!("run {} --schema", kind.plugin_name))?;
    ensure!(
        output.status.success(),
        "{} --schema exited {}",
        kind.plugin_name,
        output.status
    );
    ensure!(
        sha256_file(&script)? == script_sha256,
        "{} script changed during capture",
        kind.plugin_name
    );
    let document: Value = serde_json::from_slice(&output.stdout)
        .with_context(|| format!("{} --schema did not print JSON", kind.plugin_name))?;
    let (input, output_schema) = committed_chat_contract(kind)?;
    ensure!(
        document.pointer(&format!("/methods/{}/input", kind.method)) == Some(&input)
            && document.pointer(&format!("/methods/{}/output", kind.method)) == Some(&output_schema),
        "{} --schema does not match its committed schema.json",
        kind.plugin_name
    );
    Ok(Captured {
        state: SdkCliState {
            node: NODE.to_owned(),
            script: path_text(&script)?,
            script_sha256,
        },
        input,
        output: output_schema,
    })
}

fn script_path(kind: &SdkCliKind) -> Result<PathBuf> {
    if let Some(value) = std::env::var_os(kind.env_var) {
        let path = PathBuf::from(value);
        ensure!(path.is_file(), "{} is not a file", kind.env_var);
        return Ok(path);
    }
    let compiled = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(kind.fallback_relative);
    if compiled.is_file() {
        return Ok(compiled);
    }
    let relative = PathBuf::from(kind.fallback_relative);
    ensure!(
        relative.is_file(),
        "{} script is absent ({})",
        kind.plugin_name,
        kind.fallback_relative
    );
    Ok(relative)
}

fn dispatch_script(source: &SdkCliState, env_var: &str) -> Result<PathBuf> {
    ensure!(source.node == NODE, "sdk cli node path changed since seal");
    let sealed = PathBuf::from(&source.script);
    if let Some(value) = std::env::var_os(env_var) {
        ensure!(
            PathBuf::from(&value) == sealed,
            "{env_var} changed since seal"
        );
    }
    ensure!(sealed.is_file(), "sealed sdk cli script is absent");
    ensure!(
        sha256_file(&sealed)? == source.script_sha256,
        "sdk cli script digest changed since seal"
    );
    Ok(sealed)
}

fn prepared_command(node: &str, script: &Path, request: &str) -> Result<Command> {
    let mut command = if nix::unistd::geteuid().is_root() {
        let mut command = Command::new("/usr/bin/chpst");
        command.args(["-u", "jeremy:jeremy"]).arg(node);
        command
    } else {
        let owner = nix::unistd::User::from_name("jeremy")?
            .context("sdk cli service owner is absent")?;
        ensure!(
            nix::unistd::geteuid() == owner.uid && nix::unistd::getegid() == owner.gid,
            "sdk cli dispatch must run as its configured service owner"
        );
        Command::new(node)
    };
    command
        .arg(script)
        .arg(request)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin");
    Ok(command)
}

fn schema_from_capture(kind: &SdkCliKind, captured: &Captured) -> Result<PluginSchema> {
    let root = serde_json::to_value(schemars::schema_for!(SdkCliState))?;
    let mut schema = super::schemars_adapter::plugin_schema_from_json(
        kind.plugin_name,
        VERSION,
        &format!("One {} method backed by a pinned Node CLI", kind.method),
        &root,
    );
    schema.category = "software".into();
    schema.display_name = Some(kind.plugin_name.into());
    schema.tags = vec![kind.plugin_name.into(), "binary".into(), "immutable".into()];
    schema.immutable_paths = root["properties"]
        .as_object()
        .context("missing sdk cli descriptor fields")?
        .keys()
        .map(|name| format!("/{name}"))
        .collect();
    schema.public_state.paths = ["node", "script", "script_sha256"]
        .map(|name| format!("/{name}"))
        .into();
    // Field defaults stay on the schemars shape. The script path and digest
    // live only in `example`, because a build in the golden chroot cannot see
    // the bundle and must still match a later seal field-for-field.
    let state = simd_json::serde::to_owned_value(&captured.state)?;
    schema.example = Some(state);
    let capability = command_policy(kind.plugin_name, kind.method);
    schema.capabilities.insert(
        capability.clone(),
        CapabilityDecl {
            id: capability.clone(),
            description: format!(
                "Execute {}.{} through the pinned Node CLI.",
                kind.plugin_name, kind.method
            ),
        },
    );
    schema.methods.insert(
        kind.method.to_owned(),
        MethodDecl {
            name: kind.method.to_owned(),
            args: simd_json::serde::to_owned_value(&captured.input)?,
            returns: Some(simd_json::serde::to_owned_value(&captured.output)?),
            side_effect: SideEffect::Mutation,
            idempotent: false,
            required_capability: Some(capability),
            subid: kind.chat_subid.to_owned(),
        },
    );
    for (method, decl) in &schema.methods {
        schema.subids.insert(method.clone(), decl.subid.clone());
    }
    Ok(schema)
}

fn command_policy(plugin_name: &str, method: &str) -> String {
    let key = format!("c{:x}", Sha256::digest(method.as_bytes()));
    format!("cap.software.{plugin_name}.call.{key}@v1")
}

fn path_text(path: &Path) -> Result<String> {
    Ok(path
        .to_str()
        .context("sdk cli path is not UTF-8")?
        .to_owned())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
