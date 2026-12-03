//! Shared pinning and dispatch for the Node binaries behind `ai_sdk`, `chat_sdk` and `jev`.
//!
//! As with threetched, a binary's commands are its plugin's methods. The SDK
//! binaries report their surface for `--surface`, generated at their build
//! from the SDK's own TypeScript declarations: every export, and the JSON
//! Schemas of each command. `opblob seal-shm` captures it, seals the exports
//! in the plugin state and turns each command into a method. `jev` declares
//! its one command in Rust. Dispatch re-checks the sealed script digest, then
//! runs `<node> <script> <method> <request-json>`. `run_command` closes
//! stdin, so the request is one argv string.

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
        SideEffect::Mutation,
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
                kind.installed
            )))
        });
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
    /// `schema()` neither runs Node nor reads the live catalog. Never sealed.
    pub fn prepare_build_contract(&self, kind: &SdkCliKind) {
        let _ = self.slot.get_or_init(|| {
            Ok(Pinned {
                state: SdkCliState {
                    node: NODE.to_owned(),
                    script: kind.installed.to_owned(),
                    script_sha256: String::new(),
                    surface: Value::Null,
                },
                commands: match kind.commands {
                    Commands::Declared(methods) => methods(),
                    Commands::Discovered => Vec::new(),
                },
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
                    .subsidiary(|_| false),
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
        let script = dispatch_script(&source, kind.env_var)?;
        let request = serde_json::to_string(&value).context("encode sdk cli request")?;
        let mut command = prepared_command(&source.node, &script, &method, &request)?;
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
    if !Path::new(NODE).is_file() {
        return Err(SlotError::unavailable(anyhow::anyhow!(
            "node 22 is absent at {NODE}"
        )));
    }
    let script = script_path(kind).map_err(SlotError::unavailable)?;
    capture(kind, &script).map_err(SlotError::failed)
}

fn capture(kind: &SdkCliKind, script: &Path) -> Result<Pinned> {
    let mut state = SdkCliState {
        node: NODE.to_owned(),
        script: path_text(script)?,
        script_sha256: sha256_file(script)?,
        surface: Value::Null,
    };
    let commands = match kind.commands {
        Commands::Declared(methods) => methods(),
        Commands::Discovered => {
            let output = Command::new(NODE)
                .arg(script)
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
                sha256_file(script)? == state.script_sha256,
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
                side_effect: SideEffect::Mutation,
                idempotent: false,
                required_capability: Some(capability),
                subid,
                name,
            })
        })
        .collect()
}

fn script_path(kind: &SdkCliKind) -> Result<PathBuf> {
    let path = std::env::var_os(kind.env_var).map_or_else(|| PathBuf::from(kind.installed), PathBuf::from);
    ensure!(path.is_absolute(), "{} must be an absolute path", kind.env_var);
    ensure!(path.is_file(), "{} binary is not installed at {}", kind.plugin_name, path.display());
    Ok(path)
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

fn prepared_command(node: &str, script: &Path, method: &str, request: &str) -> Result<Command> {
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
        .arg(method)
        .arg(request)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin");
    Ok(command)
}

fn plugin_schema(kind: &SdkCliKind, pinned: &Pinned) -> Result<PluginSchema> {
    let root = serde_json::to_value(schemars::schema_for!(SdkCliState))?;
    let mut schema = super::schemars_adapter::plugin_schema_from_json(
        kind.plugin_name,
        VERSION,
        "Commands of a pinned Node binary",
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
    schema.public_state.paths = ["node", "script", "script_sha256", "surface"]
        .map(|name| format!("/{name}"))
        .into();
    // Field defaults stay on the schemars shape. The script path and digest
    // live only in `example`, because a build in the golden chroot cannot see
    // the bundle and must still match a later seal field-for-field.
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
                    "Run {} command {} on the pinned binary.",
                    kind.plugin_name, method.name
                ),
            },
        );
        schema.subids.insert(method.name.clone(), method.subid.clone());
        schema.methods.insert(method.name.clone(), method);
    }
    // A build contract pins no binary, so a discovered surface has no commands yet.
    ensure!(
        !schema.methods.is_empty() || pinned.state.script_sha256.is_empty(),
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
