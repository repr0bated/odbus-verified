//! Shared pinning and command shaping for the binaries behind `ai_sdk`, `chat_sdk` and `jev`.
//!
//! As with threetched, a binary's commands are its plugin's methods. The SDK
//! binaries report their surface for `--surface`, generated at their build
//! from the SDK's own TypeScript declarations: every export, and the JSON
//! Schemas of each command. `opblob seal-shm` captures it, seals the exports
//! in the plugin state and turns each command into a method. `jev` declares
//! its one command in Rust. A plugin may also declare methods the bridge
//! serves itself (`bridge_methods`). The bridge runs an SDK command inside the
//! caller's own container (`guest_command`); `jev` runs where the bridge runs
//! (`dispatch`), after re-checking the sealed binary digest.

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

const VERSION: &str = "1.0.0";

/// Why `prepare_schema_capture` did not pin a script.
#[derive(Debug)]
pub enum PrepareError {
    /// The binary is not installed here. The sealer skips the plugin. A later
    /// capture failure is not this case.
    Unavailable(String),
    /// The binary was present, and capture still failed.
    Failed(String),
}

struct SlotError {
    unavailable: bool,
    message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SdkCliState {
    pub binary: String,
    pub binary_sha256: String,
    /// The binary's surface without the command schemas, which are the
    /// methods: the SDK package, its version and every export. `null` when
    /// the plugin declares its commands in Rust.
    #[serde(default)]
    pub surface: Value,
}

pub struct SdkCliKind {
    pub plugin_name: &'static str,
    pub env_var: &'static str,
    /// The installed binary, like threetched's `/usr/bin/threetched`. `env_var`
    /// overrides it with another absolute path.
    pub installed: &'static str,
    pub commands: Commands,
    /// Whether a subsidiary's own container may call the methods.
    pub subsidiary: bool,
    /// Methods the bridge serves itself, not binary commands.
    pub bridge_methods: fn() -> Vec<MethodDecl>,
}

/// Where a plugin's methods come from. Each method name is a binary command.
#[derive(Clone, Copy)]
pub enum Commands {
    /// Declared in Rust by the plugin.
    Declared(fn() -> Vec<MethodDecl>),
    /// Reported by the binary's `--surface` and captured at seal.
    Discovered,
}

const SURFACE_FORMAT: &str = "opdbus.sdk-surface.v1";

/// The capability and subid of one command, keyed by its exact name.
fn policy(plugin_name: &str, name: &str) -> (String, String) {
    let key = format!("c{:x}", Sha256::digest(name.as_bytes()));
    (
        format!("cap.software.{plugin_name}.call.{key}@v1"),
        format!("exp.service.{}.{key}@v1", plugin_name.replace('_', "-")),
    )
}

/// One declared command as a sealed method: typed input and output.
pub fn command<Input: JsonSchema, Output: JsonSchema>(plugin_name: &str, name: &str) -> MethodDecl {
    let (capability, subid) = policy(plugin_name, name);
    super::plugin_scaffold_helpers::method_decl_from_schemars_with_output::<Input, Output>(
        name,
        // Verification, not mutation: chat history reaches storage once, when
        // the session ledger is vectorized at the end of the chat.
        SideEffect::Read,
        false,
        &capability,
        &subid,
    )
}

/// The rule a command name meets at seal and at dispatch, so a name never
/// reaches the binary as a flag.
fn is_command_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The pinned binary and its commands as methods.
struct Pinned {
    state: SdkCliState,
    commands: Vec<MethodDecl>,
}

pub struct CaptureSlot {
    slot: OnceLock<Result<Pinned, SlotError>>,
}

impl CaptureSlot {
    pub const fn new() -> Self {
        Self {
            slot: OnceLock::new(),
        }
    }

    /// Pin the real binary. Does not read `/dev/shm`.
    pub fn prepare(&self, kind: &SdkCliKind) -> std::result::Result<(), PrepareError> {
        match self.slot.get_or_init(|| pin(kind)) {
            Ok(_) => Ok(()),
            Err(error) if error.unavailable => {
                Err(PrepareError::Unavailable(error.message.clone()))
            }
            Err(error) => Err(PrepareError::Failed(error.message.clone())),
        }
    }

    /// Build scripts only: no pinned digest and no discovered commands, so
    /// `schema()` neither runs the binary nor reads the live catalog. Never sealed.
    pub fn prepare_build_contract(&self, kind: &SdkCliKind) {
        let _ = self.slot.get_or_init(|| {
            let mut commands = match kind.commands {
                Commands::Declared(methods) => methods(),
                Commands::Discovered => Vec::new(),
            };
            commands.extend((kind.bridge_methods)());
            Ok(Pinned {
                state: SdkCliState {
                    binary: kind.installed.to_owned(),
                    binary_sha256: String::new(),
                    surface: Value::Null,
                },
                commands,
            })
        });
    }

    /// The pinned binary's methods when this process pinned it. Otherwise
    /// the sealed blob, panicking when it is absent, same as threetched. An
    /// unavailable binary returns `None` so the sealer skips it.
    pub fn schema(&self, kind: &SdkCliKind) -> Option<PluginSchema> {
        match self.slot.get() {
            Some(Ok(pinned)) => Some(
                plugin_schema(kind, pinned)
                    .expect("sdk cli contract must be representable")
                    .subsidiary(|_| kind.subsidiary),
            ),
            Some(Err(error)) if error.unavailable => None,
            Some(Err(error)) => panic!(
                "{} pinning failed after the binary was present: {}",
                kind.plugin_name, error.message
            ),
            None => Some(sealed_shape_from_catalog(kind)),
        }
    }

    fn state_value(&self, kind: &SdkCliKind) -> Result<OwnedValue> {
        match self.slot.get() {
            Some(Ok(pinned)) => Ok(simd_json::serde::to_owned_value(&pinned.state)?),
            Some(Err(error)) => bail!("{}", error.message),
            None => super::threetched::sealed_state(kind.plugin_name),
        }
    }
}

fn sealed_shape_from_catalog(kind: &SdkCliKind) -> PluginSchema {
    super::threetched::sealed_schema(kind.plugin_name)
        .unwrap_or_else(|error| panic!("sealed {} schema: {error:#}", kind.plugin_name))
        .subsidiary(|_| kind.subsidiary)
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
    // The runtime dispatches only sealed methods; this keeps a name from
    // reaching the binary as a flag.
    ensure!(
        is_command_name(method),
        "{} has no command {method:?}",
        kind.plugin_name
    );
    let method = method.to_owned();
    let value = value.clone();
    let source = source.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancel_on_drop = CancelOnDrop(cancelled.clone());
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let _cancel = &cancel_on_drop;
        let binary = pinned_binary(&source, kind.env_var)?;
        let request = serde_json::to_string(&value).context("encode sdk cli request")?;
        let mut command = prepared_command(&binary, &method, &request);
        let output = run_command(&mut command, &cancelled)?;
        ensure!(
            output.exit == 0,
            "{} {method} exited with {}; inspect the method receipt before retrying",
            kind.plugin_name,
            output.exit
        );
        let result: Value = serde_json::from_str(output.stdout.trim())
            .with_context(|| format!("{} {method} did not print JSON", kind.plugin_name))?;
        Ok(result)
    })
    .await
    .context("sdk cli execution worker failed")??;
    Ok(result)
}

/// Exec's per-argument and whole-argv bounds (`identity_sled.execute_in_owned_container`).
const GUEST_ARG_BYTES: usize = 16_000;
const GUEST_ARGV_JSON_BYTES: usize = 60_000;
const GUEST_ARGS: usize = 128;

/// The environment variable carrying the running parent command's token to the
/// binary, which sends it back with each model call.
pub const SDK_PARENT_ENV: &str = "OPDBUS_SDK_PARENT";

/// The argv that runs one SDK command inside the caller's own container: the
/// sealed binary path, the command, then the request JSON split at character
/// boundaries into exec-sized arguments, which the binary joins in order. A
/// parent token is set in the binary's environment through `/usr/bin/env`.
pub fn guest_command(
    plugin_name: &str,
    method: &str,
    value: &Value,
    source: &SdkCliState,
    parent: Option<&str>,
) -> Result<Vec<String>> {
    ensure!(is_command_name(method), "{plugin_name} has no command {method:?}");
    ensure!(Path::new(&source.binary).is_absolute(), "{plugin_name} sealed binary path is not absolute");
    let request = serde_json::to_string(value).context("encode sdk command request")?;
    let mut argv = match parent {
        Some(token) => vec!["/usr/bin/env".to_owned(), format!("{SDK_PARENT_ENV}={token}")],
        None => Vec::new(),
    };
    argv.push(source.binary.clone());
    argv.push(method.to_owned());
    let mut rest = request.as_str();
    while !rest.is_empty() {
        let mut end = rest.len().min(GUEST_ARG_BYTES);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        argv.push(rest[..end].to_owned());
        rest = &rest[end..];
    }
    ensure!(
        argv.len() <= GUEST_ARGS && serde_json::to_vec(&argv)?.len() <= GUEST_ARGV_JSON_BYTES,
        "{plugin_name} {method} request exceeds the container exec bound; shorten the conversation"
    );
    Ok(argv)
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

fn pin(kind: &SdkCliKind) -> std::result::Result<Pinned, SlotError> {
    let binary = binary_path(kind).map_err(SlotError::unavailable)?;
    capture(kind, &binary).map_err(SlotError::failed)
}

fn capture(kind: &SdkCliKind, binary: &Path) -> Result<Pinned> {
    let mut state = SdkCliState {
        binary: path_text(binary)?,
        binary_sha256: sha256_file(binary)?,
        surface: Value::Null,
    };
    let mut commands = match kind.commands {
        Commands::Declared(methods) => methods(),
        Commands::Discovered => {
            let output = Command::new(binary)
                .arg("--surface")
                .env_clear()
                .env("PATH", "/usr/local/bin:/usr/bin:/bin")
                .output()
                .with_context(|| format!("run {} --surface", kind.plugin_name))?;
            ensure!(
                output.status.success(),
                "{} --surface exited {}",
                kind.plugin_name,
                output.status
            );
            ensure!(
                sha256_file(binary)? == state.binary_sha256,
                "{} binary changed during capture",
                kind.plugin_name
            );
            let mut surface: Value = serde_json::from_slice(&output.stdout)
                .with_context(|| format!("{} --surface did not print JSON", kind.plugin_name))?;
            ensure!(
                surface["format"] == SURFACE_FORMAT,
                "{} --surface is not {SURFACE_FORMAT}",
                kind.plugin_name
            );
            let commands = surface
                .as_object_mut()
                .and_then(|fields| fields.remove("commands"))
                .with_context(|| format!("{} surface has no commands", kind.plugin_name))?;
            state.surface = surface;
            discovered_commands(kind, commands)?
        }
    };
    for method in (kind.bridge_methods)() {
        ensure!(
            commands.iter().all(|command| command.name != method.name),
            "{} bridge method {} collides with a binary command",
            kind.plugin_name,
            method.name
        );
        commands.push(method);
    }
    Ok(Pinned { state, commands })
}

/// Each surface command as a method, with the schemas the binary reported.
fn discovered_commands(kind: &SdkCliKind, commands: Value) -> Result<Vec<MethodDecl>> {
    let Value::Object(commands) = commands else {
        bail!("{} surface commands are not an object", kind.plugin_name);
    };
    commands
        .into_iter()
        .map(|(name, spec)| {
            ensure!(
                is_command_name(&name),
                "{} surface command {name:?} is not a command word",
                kind.plugin_name
            );
            let input = spec
                .get("input")
                .with_context(|| format!("{} command {name} has no input schema", kind.plugin_name))?;
            let output = spec
                .get("output")
                .with_context(|| format!("{} command {name} has no output schema", kind.plugin_name))?;
            for contract in [input, output] {
                op_blob::descriptor::validate_json_schema_field_aliases(contract)
                    .map_err(anyhow::Error::msg)
                    .with_context(|| {
                        format!("{} command {name} has ambiguous transport fields", kind.plugin_name)
                    })?;
            }
            let (capability, subid) = policy(kind.plugin_name, &name);
            Ok(MethodDecl {
                args: simd_json::serde::to_owned_value(input)?,
                returns: Some(simd_json::serde::to_owned_value(output)?),
                side_effect: SideEffect::Read,
                idempotent: false,
                required_capability: Some(capability),
                subid,
                name,
            })
        })
        .collect()
}

fn binary_path(kind: &SdkCliKind) -> Result<PathBuf> {
    let path = std::env::var_os(kind.env_var).map_or_else(|| PathBuf::from(kind.installed), PathBuf::from);
    ensure!(path.is_absolute(), "{} must be an absolute path", kind.env_var);
    ensure!(path.is_file(), "{} binary is not installed at {}", kind.plugin_name, path.display());
    Ok(path)
}

fn pinned_binary(source: &SdkCliState, env_var: &str) -> Result<PathBuf> {
    let sealed = PathBuf::from(&source.binary);
    if let Some(value) = std::env::var_os(env_var) {
        ensure!(PathBuf::from(&value) == sealed, "{env_var} changed since seal");
    }
    ensure!(sealed.is_file(), "sealed binary is absent");
    ensure!(
        sha256_file(&sealed)? == source.binary_sha256,
        "binary digest changed since seal"
    );
    Ok(sealed)
}

fn prepared_command(binary: &Path, method: &str, request: &str) -> Command {
    let mut command = Command::new(binary);
    command
        .arg(method)
        .arg(request)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin");
    command
}

fn plugin_schema(kind: &SdkCliKind, pinned: &Pinned) -> Result<PluginSchema> {
    let root = serde_json::to_value(schemars::schema_for!(SdkCliState))?;
    let mut schema = super::schemars_adapter::plugin_schema_from_json(
        kind.plugin_name,
        VERSION,
        "Commands of a pinned binary",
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
    // `surface` is untyped JSON, which a public-state policy cannot name, so
    // only the pinned binary is public.
    schema.public_state.paths = ["binary", "binary_sha256"]
        .map(|name| format!("/{name}"))
        .into();
    // Field defaults stay on the schemars shape. The binary path and digest
    // live only in `example`, because a build without the binary must still
    // match a later seal field-for-field.
    schema.example = Some(simd_json::serde::to_owned_value(&pinned.state)?);
    for method in pinned.commands.iter().cloned() {
        let capability = method
            .required_capability
            .clone()
            .with_context(|| format!("{} command {} has no capability", kind.plugin_name, method.name))?;
        schema.capabilities.insert(
            capability.clone(),
            CapabilityDecl {
                id: capability,
                description: format!(
                    "Run {} command {}.",
                    kind.plugin_name, method.name
                ),
            },
        );
        schema.subids.insert(method.name.clone(), method.subid.clone());
        schema.methods.insert(method.name.clone(), method);
    }
    // A build contract pins no binary, so a discovered surface has no commands yet.
    ensure!(
        !schema.methods.is_empty() || pinned.state.binary_sha256.is_empty(),
        "{} has no commands",
        kind.plugin_name
    );
    Ok(schema)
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
