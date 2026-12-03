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

/// Method contract printed by both CLIs for `--schema`. Used only when the
/// binary cannot be executed and no sealed schema exists yet.
const DECLARED_SCHEMA: &str = r#"{
  "methods": {
    "chat": {
      "input": {
        "type": "object",
        "additionalProperties": false,
        "required": ["messages", "model", "provider"],
        "properties": {
          "messages": {
            "type": "array",
            "items": {
              "type": "object",
              "required": ["type"],
              "properties": { "type": { "type": "string" } },
              "additionalProperties": true
            }
          },
          "model": { "type": "string", "minLength": 1 },
          "provider": { "type": "string", "minLength": 1 }
        }
      },
      "output": {
        "type": "object",
        "additionalProperties": false,
        "required": ["chunks"],
        "properties": {
          "chunks": {
            "type": "array",
            "items": {
              "type": "object",
              "required": ["type"],
              "properties": { "type": { "type": "string" } },
              "additionalProperties": true
            }
          }
        }
      }
    }
  }
}"#;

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

pub struct SdkCliKind {
    pub plugin_name: &'static str,
    pub env_var: &'static str,
    pub fallback_relative: &'static str,
}

pub struct CaptureSlot {
    slot: OnceLock<Result<Captured, String>>,
}

impl CaptureSlot {
    pub const fn new() -> Self {
        Self {
            slot: OnceLock::new(),
        }
    }

    pub fn prepare(&self, kind: &SdkCliKind) -> Result<()> {
        self.slot
            .get_or_init(|| capture(kind).map_err(|error| format!("{error:#}")))
            .as_ref()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("{error}"))
    }

    pub fn schema(&self, kind: &SdkCliKind) -> PluginSchema {
        if let Some(captured) = self.slot.get() {
            return schema_from_capture(
                kind,
                captured
                    .as_ref()
                    .expect("sdk cli discovery must succeed before sealing"),
            )
            .expect("sdk cli contract must be representable");
        }
        if let Ok(sealed) = super::threetched::sealed_schema(kind.plugin_name) {
            return sealed;
        }
        // Golden `cargo` runs in a chroot with no Node, and these plugins are
        // not in the sealed catalog yet. The method contract is the same JSON
        // `--schema` prints. `opblob` still refuses to seal without the binary.
        schema_from_capture(
            kind,
            &declared_capture(kind).expect("sdk cli declared contract must parse"),
        )
        .expect("sdk cli contract must be representable")
    }

    fn state_value(&self, kind: &SdkCliKind) -> Result<OwnedValue> {
        if let Some(captured) = self.slot.get() {
            let captured = captured
                .as_ref()
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            return Ok(simd_json::serde::to_owned_value(&captured.state)?);
        }
        if let Ok(state) = super::threetched::sealed_state(kind.plugin_name) {
            return Ok(state);
        }
        Ok(simd_json::serde::to_owned_value(
            &declared_capture(kind)?.state,
        )?)
    }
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
        Some(self.captured.schema(self.kind).subsidiary(|_| false))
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

pub async fn dispatch(method: &str, value: &Value, source: &SdkCliState, env_var: &str) -> Result<Value> {
    ensure!(method == "chat", "sdk cli plugin only dispatches chat");
    let method = method.to_owned();
    let value = value.clone();
    let source = source.clone();
    let env_var = env_var.to_owned();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_on_drop = CancelOnDrop(cancelled.clone());
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let _cancel = &cancel_on_drop;
        ensure!(method == "chat", "sdk cli plugin only dispatches chat");
        let script = dispatch_script(&source, &env_var)?;
        let request = serde_json::to_string(&value).context("encode sdk cli request")?;
        let mut command = prepared_command(&source.node, &script, &request)?;
        let output = run_command(&mut command, &cancelled)?;
        ensure!(
            output.exit == 0,
            "sdk cli exited with {}; inspect the method receipt before retrying",
            output.exit
        );
        let chunks: Vec<Value> =
            serde_json::from_str(output.stdout.trim()).context("sdk cli stdout is not a JSON array")?;
        Ok(serde_json::json!({ "chunks": chunks }))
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

fn declared_capture(kind: &SdkCliKind) -> Result<Captured> {
    let document: Value = serde_json::from_str(DECLARED_SCHEMA)
        .context("declared sdk cli schema is not JSON")?;
    let input = document
        .pointer("/methods/chat/input")
        .cloned()
        .context("declared schema is missing methods.chat.input")?;
    let output = document
        .pointer("/methods/chat/output")
        .cloned()
        .context("declared schema is missing methods.chat.output")?;
    for contract in [&input, &output] {
        op_blob::descriptor::validate_json_schema_field_aliases(contract)
            .map_err(anyhow::Error::msg)
            .context("declared sdk cli schema has ambiguous transport fields")?;
    }
    let (script, script_sha256) = match script_path(kind) {
        Ok(path) => (path_text(&path)?, sha256_file(&path)?),
        Err(_) => (kind.fallback_relative.to_owned(), "unsealed".to_owned()),
    };
    Ok(Captured {
        state: SdkCliState {
            node: NODE.to_owned(),
            script,
            script_sha256,
        },
        input,
        output,
    })
}

fn capture(kind: &SdkCliKind) -> Result<Captured> {
    let node = PathBuf::from(NODE);
    ensure!(node.is_file(), "node 22 is absent at {NODE}");
    let script = script_path(kind)?;
    let script_sha256 = sha256_file(&script)?;
    let output = Command::new(&node)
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
    let input = document
        .pointer("/methods/chat/input")
        .cloned()
        .context("schema is missing methods.chat.input")?;
    let output_schema = document
        .pointer("/methods/chat/output")
        .cloned()
        .context("schema is missing methods.chat.output")?;
    for contract in [&input, &output_schema] {
        op_blob::descriptor::validate_json_schema_field_aliases(contract)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("{} chat schema has ambiguous transport fields", kind.plugin_name))?;
    }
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
        "One chat method backed by a pinned Node CLI",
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
    let state = simd_json::serde::to_owned_value(&captured.state)?;
    super::schemars_adapter::apply_state_defaults(&mut schema, &state);
    schema.example = Some(state);
    let (capability, subid) = command_policy(kind.plugin_name, "chat");
    schema.capabilities.insert(
        capability.clone(),
        CapabilityDecl {
            id: capability.clone(),
            description: format!("Execute {}.chat through the pinned Node CLI.", kind.plugin_name),
        },
    );
    schema.methods.insert(
        "chat".to_owned(),
        MethodDecl {
            name: "chat".to_owned(),
            args: simd_json::serde::to_owned_value(&captured.input)?,
            returns: Some(simd_json::serde::to_owned_value(&captured.output)?),
            side_effect: SideEffect::Mutation,
            idempotent: false,
            required_capability: Some(capability),
            subid,
        },
    );
    Ok(schema)
}

fn command_policy(plugin_name: &str, method: &str) -> (String, String) {
    let key = format!("c{:x}", Sha256::digest(method.as_bytes()));
    (
        format!("cap.software.{plugin_name}.call.{key}@v1"),
        format!("mut.software.{plugin_name}.call.{key}@v1"),
    )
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
