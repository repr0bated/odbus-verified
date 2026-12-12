//! Binary-discovered threetched methods owned by one sealed plugin contract.
//!
//! The binary supplies command words, flags and token schemas. This plugin owns
//! admission policy; help text cannot establish that a command is read-only.
//! opblob is the sole sealer. Filesystem and transport consumers project its
//! sealed declarations and dispatch through the existing MutationEngine gate.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use _3tched_fs::threetched_surface::{SurfaceSnapshot, ThreetchedSurface};
use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use op_state::{ApplyResult, Checkpoint, DiffMetadata, PluginCapabilities, StateDiff, StatePlugin};
use op_state_store::method_receipt::UnsupportedBeforeEffect;
use op_state_store::{CapabilityDecl, MethodDecl, PluginSchema, SideEffect};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use simd_json::OwnedValue;

pub const PLUGIN_NAME: &str = "threetched";
const VERSION: &str = "1.0.0";
const MANIFEST_FORMAT: &str = "opdbus.threetched.v2";

/// Immutable discovery evidence, never a copy of the running configuration.
/// Capture selectors are build/seal inputs; these paths select the installed
/// runtime and stay identical when the candidate is staged into a release.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThreetchedState {
    pub binary: String,
    pub manifest: String,
    pub config_dir: String,
    pub binary_sha256: String,
    pub manifest_sha256: String,
    pub surface: Value,
}

struct Captured {
    state: ThreetchedState,
    surface: ThreetchedSurface,
    version: String,
}

static CAPTURED: OnceLock<std::result::Result<Captured, String>> = OnceLock::new();

/// Explicit authoring entry point for opblob and generated bridge contracts.
/// Each opblob command is a new process: every seal captures fresh bytes, shared
/// by all consumers in that invocation. Runtime never initializes this cache.
pub fn prepare_schema_capture() -> Result<()> {
    CAPTURED
        .get_or_init(|| capture().map_err(|error| format!("{error:#}")))
        .as_ref()
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("{error}"))
}

pub(crate) fn is_schema_capture() -> bool {
    CAPTURED.get().is_some()
}

fn captured() -> Result<&'static Captured> {
    CAPTURED
        .get()
        .context(
            "threetched capture requires explicit schema preparation; runtime uses sealed blobs",
        )?
        .as_ref()
        .map_err(|error| anyhow::anyhow!("{error}"))
}

pub(crate) fn sealed_schema(plugin_id: &str) -> Result<PluginSchema> {
    let directory = std::env::var_os("OP_BLOB_CATALOG_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| op_blob::catalog::DEFAULT_SHM_DIR.into());
    op_blob::catalog::read_plugin_state_store_schema(&directory, plugin_id).with_context(|| {
        format!(
            "missing or invalid sealed {plugin_id} schema in {}",
            directory.display()
        )
    })
}

pub(crate) fn sealed_state(plugin_id: &str) -> Result<OwnedValue> {
    sealed_schema(plugin_id)?
        .example
        .with_context(|| format!("sealed {plugin_id} schema has no discovery descriptor"))
}

pub(crate) fn capture_state() -> Result<&'static ThreetchedState> {
    Ok(&captured()?.state)
}

fn path_text(path: &Path) -> Result<String> {
    Ok(path
        .to_str()
        .context("threetched path is not UTF-8")?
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

fn manifest_version(manifest: &Value, binary_hash: &str) -> Result<String> {
    ensure!(
        manifest["format"] == MANIFEST_FORMAT,
        "unsupported threetched manifest format"
    );
    ensure!(
        manifest.pointer("/source/mode").and_then(Value::as_str) == Some("reviewed-patches"),
        "threetched manifest does not identify reviewed patches"
    );
    let patch = manifest
        .pointer("/patches/native_generation_sha256")
        .and_then(Value::as_str)
        .context("threetched manifest has no native generation patch digest")?;
    ensure!(patch.len() == 64 && patch.bytes().all(|byte|
        byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')),
        "threetched native generation patch digest is invalid");
    ensure!(
        manifest.pointer("/artifact/name").and_then(Value::as_str) == Some("threetched"),
        "manifest is not for the threetched executable"
    );
    ensure!(
        manifest.pointer("/artifact/sha256").and_then(Value::as_str) == Some(binary_hash),
        "threetched executable differs from its manifest"
    );
    let upstream_binary = manifest
        .pointer("/artifact/upstream_binary")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .context("threetched manifest has no upstream binary")?;
    let tag = manifest
        .pointer("/upstream/tag")
        .and_then(Value::as_str)
        .context("threetched manifest has no upstream version")?;
    let version = tag
        .strip_prefix('v')
        .filter(|value| !value.is_empty())
        .context("threetched manifest version must start with v")?;
    Ok(format!("{upstream_binary} {version}"))
}

fn capture() -> Result<Captured> {
    let binary = super::threetched_paths::binary()?;
    let manifest = super::threetched_paths::manifest()?;
    let config_dir = super::threetched_paths::config_dir()?;
    let (capture_binary, capture_manifest) = super::threetched_paths::capture_paths()?;
    let manifest_sha256 = sha256_file(&capture_manifest)?;
    let descriptor: Value = serde_json::from_reader(File::open(&capture_manifest)?)?;
    let binary_sha256 = sha256_file(&capture_binary)?;
    let version = manifest_version(&descriptor, &binary_sha256)?;
    let bare_version = version
        .rsplit_once(' ')
        .map(|(_, bare)| bare.to_owned())
        .filter(|bare| !bare.is_empty())
        .expect("manifest_version ends with the bare version");
    let surface = ThreetchedSurface::capture_with_config(&capture_binary, &config_dir)?;
    ensure!(
        surface.binary_sha256() == binary_sha256,
        "threetched executable changed during capture"
    );
    ensure!(
        surface.version() == Some(version.as_str()),
        "threetched version differs from its manifest"
    );
    ensure!(
        sha256_file(&capture_manifest)? == manifest_sha256,
        "threetched manifest changed during capture"
    );
    let state = ThreetchedState {
        binary: path_text(&binary)?,
        manifest: path_text(&manifest)?,
        config_dir: path_text(&config_dir)?,
        binary_sha256: surface.binary_sha256().to_owned(),
        manifest_sha256,
        surface: serde_json::to_value(surface.snapshot())?,
    };
    Ok(Captured {
        state,
        surface,
        version: bare_version,
    })
}

/// The pinned binary surface captured once at seal.
pub(crate) fn surface() -> Result<&'static ThreetchedSurface> {
    Ok(&captured()?.surface)
}

/// The threetched `config schema` document from the same pinned capture.
pub(crate) fn config_schema() -> Result<&'static Value> {
    Ok(captured()?.surface.schema_json())
}

/// The bare upstream version (e.g. "0.8.4") verified against the manifest.
pub(crate) fn binary_version() -> Result<&'static str> {
    Ok(captured()?.version.as_str())
}

fn command_policy(method: &str) -> (String, String) {
    // Exact method bytes keep dotted/hyphenated CLI names distinct. This is a
    // policy identifier, not an inferred CLI type or a hardcoded method table.
    let key = format!("c{:x}", Sha256::digest(method.as_bytes()));
    (
        format!("cap.software.threetched.call.{key}@v1"),
        format!("mut.software.threetched.call.{key}@v1"),
    )
}

fn schema_from_capture(captured: &Captured) -> Result<PluginSchema> {
    let root = serde_json::to_value(schemars::schema_for!(ThreetchedState))?;
    let mut schema = super::schemars_adapter::plugin_schema_from_json(
        PLUGIN_NAME,
        VERSION,
        "Commands discovered from the pinned threetched binary",
        &root,
    );
    schema.category = "software".into();
    schema.display_name = Some("threetched".into());
    schema.tags = vec!["threetched".into(), "binary".into(), "immutable".into()];
    schema.immutable_paths = root["properties"]
        .as_object()
        .context("missing threetched descriptor fields")?
        .keys()
        .map(|name| format!("/{name}"))
        .collect();
    // Publish closed metadata fields; opaque discovery evidence is sealed in example.
    schema.public_state.paths = [
        "binary",
        "manifest",
        "config_dir",
        "binary_sha256",
        "manifest_sha256",
    ]
    .map(|name| format!("/{name}"))
    .into();
    let state = simd_json::serde::to_owned_value(&captured.state)?;
    super::schemars_adapter::apply_state_defaults(&mut schema, &state);
    schema.example = Some(state);
    for method in captured.surface.commands() {
        let input = captured.surface.input_schema(method)?;
        let output = captured.surface.output_schema(method)?;
        for contract in [&input, &output] {
            op_blob::descriptor::validate_json_schema_field_aliases(contract)
                .map_err(anyhow::Error::msg)
                .with_context(|| {
                    format!("threetched method {method} has ambiguous transport fields")
                })?;
        }
        let (capability, subid) = command_policy(method);
        schema.capabilities.insert(
            capability.clone(),
            CapabilityDecl {
                id: capability.clone(),
                description: format!(
                    "Execute threetched CLI command {method} in the sealed runtime context."
                ),
            },
        );
        schema.methods.insert(
            method.to_owned(),
            MethodDecl {
                name: method.to_owned(),
                args: simd_json::serde::to_owned_value(input)?,
                returns: Some(simd_json::serde::to_owned_value(output)?),
                side_effect: SideEffect::Mutation,
                idempotent: false,
                required_capability: Some(capability),
                subid,
            },
        );
    }
    ensure!(
        !schema.methods.is_empty(),
        "threetched binary supplied no callable commands"
    );
    Ok(schema)
}

pub fn threetched_schema() -> PluginSchema {
    if !is_schema_capture() {
        return sealed_schema(PLUGIN_NAME).expect("threetched runtime requires its sealed schema");
    }
    schema_from_capture(captured().expect("threetched discovery must succeed before sealing"))
        .expect("threetched discovered contract must be representable")
}

pub fn state_value() -> Result<OwnedValue> {
    if !is_schema_capture() {
        return sealed_state(PLUGIN_NAME);
    }
    Ok(simd_json::serde::to_owned_value(&captured()?.state)?)
}

#[derive(Default)]
pub struct ThreetchedPlugin;

#[async_trait]
impl StatePlugin for ThreetchedPlugin {
    fn name(&self) -> &str {
        PLUGIN_NAME
    }
    fn version(&self) -> &str {
        VERSION
    }
    fn schema(&self) -> Option<PluginSchema> {
        // The picker (owner, 2026-12-04): a subsidiary may list the model
        // profiles and read or set its own agent's `model_provider`; the host
        // scopes those calls to the caller's own agent (`runtime_chat`). Every
        // other discovered command stays off the subsidiary purpose; a grant
        // alone cannot admit it.
        let allowed = subsidiary_config_capabilities();
        Some(threetched_schema().subsidiary(move |capability| {
            allowed.iter().any(|item| item == capability)
        }))
    }
    async fn calculate_diff(
        &self,
        current: &OwnedValue,
        desired: &OwnedValue,
    ) -> Result<StateDiff> {
        ensure!(
            current == desired && *desired == state_value()?,
            "threetched discovery descriptor is immutable"
        );
        Ok(StateDiff {
            plugin: PLUGIN_NAME.into(),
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
            diff.plugin == PLUGIN_NAME && diff.actions.is_empty(),
            "threetched discovery descriptor is immutable"
        );
        Ok(ApplyResult {
            success: true,
            changes_applied: vec![],
            errors: vec![],
            checkpoint: None,
        })
    }
    async fn verify_state(&self, desired: &OwnedValue) -> Result<bool> {
        Ok(*desired == state_value()?)
    }
    async fn create_checkpoint(&self) -> Result<Checkpoint> {
        bail!("threetched discovery descriptor has no checkpoints")
    }
    async fn rollback(&self, _: &Checkpoint) -> Result<()> {
        bail!("threetched discovery descriptor has no rollback")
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

struct CancelOnDrop(Arc<AtomicBool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Preserve the sealed service context. The CLI's own config selector remains
/// discoverable, but it cannot redirect an admitted operation to another root.
fn validate_config_selector(value: &Value, config_dir: &Path, spellings: &[&str]) -> Result<()> {
    let expected = path_text(config_dir)?;
    let one = serde_json::json!([expected]);
    let mut selected = false;
    for spelling in spellings {
        if let Some(selector) = value.get(*spelling) {
            ensure!(
                !selected,
                "threetched config selector was supplied through multiple aliases"
            );
            ensure!(
                selector == &one || selector == &serde_json::json!([one.clone()]),
                "threetched config selector must select the sealed runtime context"
            );
            selected = true;
        }
    }
    Ok(())
}

fn validate_noninteractive_command(
    method: &str,
    value: &Value,
    surface: &ThreetchedSurface,
) -> Result<()> {
    // Called only after canonical admission, queued-call rechecks and sealed
    // argument validation. These closed refusals cannot contain caller data.
    if method == "skills.edit" {
        return Err(UnsupportedBeforeEffect::new(
            "threetched_skills_edit_unsupported",
            "skills.edit is unavailable in the noninteractive executor; native content editing is not captured",
        ).into());
    }
    if method == "skills.add" {
        let editor_requested = surface
            .option_spellings(method, "--edit")?
            .iter()
            .any(|spelling| value.get(*spelling).and_then(Value::as_bool) == Some(true));
        if editor_requested {
            return Err(UnsupportedBeforeEffect::new(
                "threetched_skills_add_editor_unsupported",
                "skills.add with an editor is unavailable in the noninteractive executor; omit --edit",
            ).into());
        }
    }
    Ok(())
}

fn prepare_command(method: &str, value: &Value, source: &ThreetchedState) -> Result<Command> {
    let binary = super::threetched_paths::binary()?;
    let manifest = super::threetched_paths::manifest()?;
    let config_dir = super::threetched_paths::config_dir()?;
    ensure!(
        binary == Path::new(&source.binary)
            && manifest == Path::new(&source.manifest)
            && config_dir == Path::new(&source.config_dir),
        "threetched runtime paths changed since seal"
    );
    ensure!(
        sha256_file(&manifest)? == source.manifest_sha256,
        "threetched manifest changed since seal"
    );
    let snapshot: SurfaceSnapshot = serde_json::from_value(source.surface.clone())?;
    let surface = ThreetchedSurface::from_snapshot(&binary, &snapshot)?;
    ensure!(
        surface.binary_sha256() == source.binary_sha256,
        "threetched sealed source digests disagree"
    );
    let descriptor: Value = serde_json::from_reader(File::open(&manifest)?)?;
    manifest_version(&descriptor, surface.binary_sha256())?;
    let config_spellings = surface.option_spellings(method, "--config-dir")?;
    validate_config_selector(value, &config_dir, &config_spellings)?;
    let argv = surface
        .arguments(method, value)
        .context("invalid threetched CLI arguments")?;
    // No interactive terminal/content-input contract exists. Refuse before
    // constructing or spawning a command; never translate runner failures.
    validate_noninteractive_command(method, value, &surface)?;
    // Match the existing chat-router service owner. This backend is a shared
    // service selected by exact capabilities, never a caller-supplied identity
    // or a guessed mapping from SID1 to an operating-system account.
    let mut command = if nix::unistd::geteuid().is_root() {
        let mut command = Command::new("/usr/bin/chpst");
        command
            .args(["-u", "jeremy:jeremy"])
            .arg(surface.binary_path());
        command
    } else {
        let owner = nix::unistd::User::from_name("jeremy")?
            .context("threetched service owner is absent")?;
        ensure!(
            nix::unistd::geteuid() == owner.uid && nix::unistd::getegid() == owner.gid,
            "threetched dispatch must run as its configured service owner"
        );
        Command::new(surface.binary_path())
    };
    // The selected directory is part of the sealed contract, not a caller or
    // environment setting. Supply it explicitly when the request omitted it.
    if !config_spellings
        .iter()
        .any(|spelling| value.get(*spelling).is_some())
    {
        command.arg("--config-dir").arg(&config_dir);
    }
    command
        .args(argv)
        .env_clear()
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .env("HOME", config_dir.join("home"))
        .env("USER", "jeremy")
        .env("LANGUAGE", "en")
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .env("NO_COLOR", "1");
    Ok(command)
}

fn subsidiary_config_capabilities() -> [String; 3] {
    ["config.get", "config.list", "config.set"].map(|method| command_policy(method).0)
}

/// `config.set` and `config.patch` write the file and leave the gateway's
/// in-memory copy unchanged until `POST /admin/reload`. An identity-agent
/// `config.set` does not reach this: it uses `PUT /api/config/prop`.
fn config_write_needs_reload(method: &str) -> bool {
    matches!(method, "config.set" | "config.patch")
}

/// One identity's agent, its `id_<alias>` MCP server, or that server's bundle.
/// `agents.<alias>.…` covers the caller's own mode agent and `subsidiary_<uuid>`.
/// Shared keys (`gateway.*`, `providers.*`, `risk_profiles.*`) stay on the CLI.
fn identity_agent_config_path(path: &str) -> bool {
    let mut parts = path.split('.');
    let root = parts.next().unwrap_or("");
    let alias_ok = |segment: &str| {
        !segment.is_empty()
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    };
    let server_ok = |segment: &str| segment.starts_with("id_") && alias_ok(&segment[3..]);
    let field_ok = |rest: &mut std::str::Split<'_, char>| {
        let mut saw_field = false;
        for part in rest {
            if part.is_empty() {
                return false;
            }
            saw_field = true;
        }
        saw_field
    };
    match root {
        "agents" => alias_ok(parts.next().unwrap_or("")) && field_ok(&mut parts),
        "mcp_bundles" => server_ok(parts.next().unwrap_or("")) && field_ok(&mut parts),
        "mcp" => {
            parts.next() == Some("servers")
                && server_ok(parts.next().unwrap_or(""))
                && field_ok(&mut parts)
        }
        _ => false,
    }
}

/// `config.set` positionals are the property path and the CLI value token.
/// A config-dir selector is allowed; any other flag stays on the CLI path.
fn identity_config_set(value: &Value) -> Option<(String, String)> {
    let object = value.as_object()?;
    if object
        .keys()
        .any(|key| key != "arguments" && key != "--config-dir" && key != "-c")
    {
        return None;
    }
    let arguments = object.get("arguments")?.as_array()?;
    if arguments.len() != 2 {
        return None;
    }
    Some((
        arguments.first()?.as_str()?.to_owned(),
        arguments.get(1)?.as_str()?.to_owned(),
    ))
}

/// The CLI token is a raw string. A JSON array or object is sent typed,
/// because `PUT /api/config/prop` rejects a string for those fields.
fn config_put_value(token: &str) -> Value {
    match serde_json::from_str::<Value>(token) {
        Ok(value @ (Value::Array(_) | Value::Object(_))) => value,
        _ => Value::String(token.to_owned()),
    }
}

fn put_config_prop(path: &str, value: &Value) -> Result<String> {
    let addr = gateway_addr()?;
    let body = serde_json::to_vec(&serde_json::json!({ "path": path, "value": value }))
        .context("threetched gateway config write was not encoded")?;
    let mut stream = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(3))
        .context("threetched gateway config write did not connect")?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .context("threetched gateway config write timeout was not set")?;
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(3)))
        .context("threetched gateway config write timeout was not set")?;
    let host = match addr {
        std::net::SocketAddr::V4(_) => "127.0.0.1".to_owned(),
        std::net::SocketAddr::V6(_) => "[::1]".to_owned(),
    };
    let request = format!(
        "PUT /api/config/prop HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n",
        port = addr.port(),
        len = body.len()
    );
    use std::io::Write;
    stream
        .write_all(request.as_bytes())
        .context("threetched gateway config write was not sent")?;
    stream
        .write_all(&body)
        .context("threetched gateway config write was not sent")?;
    let response = read_reload_response(&mut stream)?;
    let text = std::str::from_utf8(&response).unwrap_or("");
    let status = text.split_whitespace().nth(1).unwrap_or("");
    ensure!(
        status.len() == 3
            && status.starts_with('2')
            && status.bytes().all(|byte| byte.is_ascii_digit()),
        "threetched gateway config write was refused"
    );
    let stdout = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .unwrap_or("")
        .to_owned();
    Ok(stdout)
}

/// Digest of the document the gateway process reads. Absent when the file is
/// not there yet. `config set` prints "updated" and touches mtime even when
/// the bytes are unchanged, so this digest, not the command text, decides
/// whether the shared gateway has to be restarted.
fn config_toml_digest(config_dir: &Path) -> Result<Option<String>> {
    let path = config_dir.join("config.toml");
    let mut file = match File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("open {}", path.display()));
        }
    };
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .with_context(|| format!("read {}", path.display()))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(Some(format!("{:x}", hasher.finalize())))
}

/// `threetched-gateway` is the one listener on 127.0.0.1:844 for every agent.
/// Restart it only when `config.toml` bytes changed.
fn gateway_refresh_required(before: Option<&str>, after: Option<&str>) -> bool {
    before != after
}

/// The bridge's gateway: `THREETCHED_RUNTIME_ENDPOINT`, default
/// `http://127.0.0.1:844`. Config reload and chat turns
/// (`op-grpc-bridge` `gateway_chat`) both use only this address.
pub fn gateway_addr() -> Result<std::net::SocketAddr> {
    let endpoint = std::env::var("THREETCHED_RUNTIME_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:844".to_owned());
    gateway_loopback_addr(&endpoint)
}

/// A literal loopback `http` origin (`http://127.0.0.1:<port>` or
/// `http://[::1]:<port>`). Anything else is refused: the gateway is not a
/// caller-supplied URL and is never reached off loopback.
pub fn gateway_loopback_addr(endpoint: &str) -> Result<std::net::SocketAddr> {
    let rest = endpoint
        .trim()
        .strip_prefix("http://")
        .context("threetched gateway endpoint must be http")?;
    ensure!(
        !rest.is_empty()
            && !rest.contains('@')
            && !rest.contains('/')
            && !rest.contains('?')
            && !rest.contains('#'),
        "threetched gateway endpoint must be an origin"
    );
    let (host, port_text) = if let Some(inner) = rest.strip_prefix('[') {
        let (host, port_text) = inner
            .split_once("]:")
            .context("threetched gateway endpoint must include a port")?;
        ensure!(host == "::1", "threetched gateway endpoint must be loopback");
        (host, port_text)
    } else {
        let (host, port_text) = rest
            .split_once(':')
            .context("threetched gateway endpoint must include a port")?;
        ensure!(host == "127.0.0.1", "threetched gateway endpoint must be loopback");
        (host, port_text)
    };
    let port: u16 = port_text
        .parse()
        .context("threetched gateway endpoint port is invalid")?;
    ensure!(port != 0, "threetched gateway endpoint port is invalid");
    Ok(match host {
        "127.0.0.1" => std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port)),
        _ => std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, port)),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GatewayRefresh {
    /// The running gateway applied the file in place.
    Reloaded,
    /// `gateway start` has no daemon supervisor, so `/admin/reload` returns
    /// 503 and the supervised process has to be restarted to read the file.
    Standalone,
}

/// Security headers on this gateway sit past 512 bytes. Stopping there misses
/// the 503 body and a standalone gateway is reported as a refused reload.
const RELOAD_RESPONSE_CAP: usize = 8192;

fn reload_response_complete(bytes: &[u8]) -> bool {
    let Some(split) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    let header_end = split + 4;
    let headers = std::str::from_utf8(&bytes[..header_end]).unwrap_or("");
    for line in headers.split("\r\n").skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            let Ok(length) = value.trim().parse::<usize>() else {
                return true;
            };
            return bytes.len() >= header_end.saturating_add(length);
        }
    }
    false
}

fn read_reload_response(stream: &mut std::net::TcpStream) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut response = Vec::new();
    let mut chunk = [0u8; 512];
    while response.len() < RELOAD_RESPONSE_CAP {
        let space = RELOAD_RESPONSE_CAP - response.len();
        let take = space.min(chunk.len());
        let read = stream
            .read(&mut chunk[..take])
            .context("threetched gateway reload returned nothing")?;
        if read == 0 {
            break;
        }
        response.extend_from_slice(&chunk[..read]);
        if reload_response_complete(&response) {
            break;
        }
    }
    Ok(response)
}

fn classify_reload_response(bytes: &[u8]) -> Result<GatewayRefresh> {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    let status = text.split_whitespace().nth(1).unwrap_or("");
    if status.len() == 3
        && status.bytes().all(|byte| byte.is_ascii_digit())
        && status.starts_with('2')
    {
        return Ok(GatewayRefresh::Reloaded);
    }
    if status == "503" && text.contains("no daemon supervisor") {
        return Ok(GatewayRefresh::Standalone);
    }
    bail!("threetched gateway reload was refused");
}

fn request_admin_reload() -> Result<GatewayRefresh> {
    let addr = gateway_addr()?;
    let mut stream = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_secs(3))
        .context("threetched gateway reload did not connect")?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .context("threetched gateway reload timeout was not set")?;
    stream
        .set_write_timeout(Some(std::time::Duration::from_secs(3)))
        .context("threetched gateway reload timeout was not set")?;
    let host = match addr {
        std::net::SocketAddr::V4(_) => "127.0.0.1".to_owned(),
        std::net::SocketAddr::V6(_) => "[::1]".to_owned(),
    };
    let request = format!(
        "POST /admin/reload HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        port = addr.port()
    );
    use std::io::Write;
    stream
        .write_all(request.as_bytes())
        .context("threetched gateway reload was not sent")?;
    classify_reload_response(&read_reload_response(&mut stream)?)
}

/// The live unit is `threetched gateway start` under runit. `gateway restart`
/// would start a second process outside that unit, so the unit restarts it.
fn restart_supervised_gateway() -> Result<()> {
    let output = Command::new("/usr/bin/sv")
        .args(["-w", "30", "restart", "threetched-gateway"])
        .output()
        .context("threetched gateway restart did not start")?;
    ensure!(
        output.status.success(),
        "threetched gateway restart failed"
    );
    Ok(())
}

fn reload_gateway_config() -> Result<()> {
    match request_admin_reload()? {
        GatewayRefresh::Reloaded => Ok(()),
        GatewayRefresh::Standalone => restart_supervised_gateway(),
    }
}

/// Called only after canonical method admission and its final queued-call
/// recheck. The bounded runner kills/reaps the whole child group on timeout,
/// cancellation or output exhaustion; it does not retry an uncertain result.
pub async fn dispatch(
    method: &str,
    value: &Value,
    source: &ThreetchedState,
    operation: Arc<tokio::sync::MutexGuard<'static, ()>>,
) -> Result<Value> {
    let method = method.to_owned();
    let value = value.clone();
    let source = source.clone();
    let cancelled = Arc::new(AtomicBool::new(false));
    let _cancel_on_drop = CancelOnDrop(cancelled.clone());
    tokio::task::spawn_blocking(move || -> Result<Value> {
        // A cancelled RPC must not release service serialization before the
        // worker has killed and reaped its child group.
        let _operation = operation;
        if method == "config.set"
            && value
                .get("arguments")
                .and_then(Value::as_array)
                .is_some_and(|arguments| {
                    arguments.len() == 2
                        && arguments
                            .first()
                            .and_then(Value::as_str)
                            .is_some_and(identity_agent_config_path)
                })
        {
            // Extra flags would fall through to the CLI and restart every
            // agent. Refuse instead. A plain set uses the gateway property
            // update, which saves and swaps the live copy.
            let (path, token) = identity_config_set(&value).context(
                "an identity-agent config.set does not take extra flags",
            )?;
            let _command = prepare_command(&method, &value, &source)?;
            ensure!(
                !cancelled.load(Ordering::Acquire),
                "threetched config write was cancelled before it started"
            );
            let stdout = put_config_prop(&path, &config_put_value(&token))?;
            return Ok(serde_json::json!({ "stdout": stdout, "stderr": "", "exit": 0 }));
        }
        let config_dir = Path::new(&source.config_dir);
        let digest_before = if config_write_needs_reload(&method) {
            Some(config_toml_digest(config_dir)?)
        } else {
            None
        };
        let mut command = prepare_command(&method, &value, &source)?;
        let output = _3tched_fs::fuse_process::run_command(&mut command, &cancelled)?;
        ensure!(output.exit == 0, "threetched command exited with {}; inspect the identity-bound method receipt before retrying", output.exit);
        if let Some(before) = digest_before {
            let after = config_toml_digest(config_dir)?;
            if gateway_refresh_required(before.as_deref(), after.as_deref()) {
                reload_gateway_config()?;
            }
        }
        Ok(serde_json::to_value(&output)?)
    }).await.context("threetched execution worker failed")?
}

inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| Arc::new(ThreetchedPlugin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovered_cli_flags_survive_sealing_and_descriptor_transport_with_admission_policy() {
        use prost::Message;
        use prost_reflect::{DescriptorPool, DynamicMessage};
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir().unwrap();
        let binary = directory.path().join("threetched-fixture");
        // Only advertised introspection paths succeed; this fixture cannot
        // execute a feature operation while generating or transporting input.
        std::fs::write(&binary, r#"#!/bin/sh
case "$*" in
  '--version') printf 'threetched 0.0.1\n' ;;
  'config schema') printf '{"type":"object","properties":{}}\n' ;;
  '--help')
    printf 'Usage: threetched <COMMAND>\n\nCommands:\n  config  Configuration\n  widgets  Widget operations\n  skills  Skill operations\n' ;;
  'config --help')
    printf 'Usage: threetched config <COMMAND>\n\nCommands:\n  schema  Export schema\n' ;;
  'config schema --help') printf 'Usage: threetched config schema\n' ;;
  'widgets --help')
    printf 'Usage: threetched widgets <COMMAND>\n\nCommands:\n  publish  Publish a widget\n' ;;
  'widgets publish --help')
    cat <<'HELP'
Usage: threetched widgets publish [OPTIONS] <NAME>

Arguments:
  <NAME>  Widget name

Options:
  -f, --format <FORMAT>  Output format
          [possible values: json, text]
  -n, --count <COUNT>  Literal CLI value
  -v, --verbose  Verbose output
  -c, --config-dir <CONFIG_DIR>  Runtime configuration
HELP
    ;;
  'skills --help')
    printf 'Usage: threetched skills <COMMAND>\n\nCommands:\n  edit  Edit a skill\n  add  Add a skill\n' ;;
  'skills edit --help')
    printf 'Usage: threetched skills edit <NAME>\n\nArguments:\n  <NAME>  Skill name\n' ;;
  'skills add --help')
    printf 'Usage: threetched skills add [OPTIONS] <NAME>\n\nArguments:\n  <NAME>  Skill name\n\nOptions:\n  -e, --edit  Open editor\n' ;;
  *) exit 91 ;;
esac
"#).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        let surface = ThreetchedSurface::capture_with_config(&binary, directory.path()).unwrap();
        let captured = Captured {
            state: ThreetchedState {
                binary: super::super::threetched_paths::DEFAULT_BINARY.into(),
                manifest: super::super::threetched_paths::DEFAULT_MANIFEST.into(),
                config_dir: super::super::threetched_paths::DEFAULT_CONFIG_DIR.into(),
                binary_sha256: surface.binary_sha256().into(),
                manifest_sha256: "a".repeat(64),
                surface: serde_json::to_value(surface.snapshot()).unwrap(),
            },
            surface,
            version: "0.0.1".into(),
        };
        let schema = schema_from_capture(&captured).unwrap();
        let method_name = "widgets.publish";
        let source_input = captured.surface.input_schema(method_name).unwrap();
        let source_output = captured.surface.output_schema(method_name).unwrap();
        let blob = op_blob::blobify_plugin_schema(PLUGIN_NAME, schema);
        let bytes = blob.seal();
        assert!(bytes.len() < 1024 * 1024);
        let pinned =
            op_blob::BlobRef::from_manifest_pinned(&bytes, &blob.manifest.schema_hash).unwrap();
        let sealed = pinned.state_store_schema().unwrap();
        let declaration = &sealed.methods[method_name];
        assert_eq!(
            serde_json::to_value(&declaration.args).unwrap(),
            source_input
        );
        assert_eq!(
            serde_json::to_value(declaration.returns.as_ref().unwrap()).unwrap(),
            source_output
        );
        assert_eq!(declaration.side_effect, SideEffect::Mutation);
        assert!(!declaration.idempotent);
        let (capability, subid) = command_policy(method_name);
        assert_eq!(
            declaration.required_capability.as_deref(),
            Some(capability.as_str())
        );
        assert_eq!(declaration.subid, subid);
        assert!(sealed.capabilities.contains_key(&capability));
        assert!(sealed.validate_capability_closure().missing.is_empty());
        assert!(sealed.capability_grants.is_empty());

        let manifest = pinned.manifest().unwrap();
        let method_manifest = manifest
            .methods
            .iter()
            .find(|method| method.schema_name == method_name)
            .unwrap();
        let pool = DescriptorPool::decode(pinned.descriptor_set()).unwrap();
        let input = pool
            .get_message_by_name(&method_manifest.input_message)
            .unwrap();
        for spelling in [
            "--format",
            "-f",
            "--count",
            "-n",
            "--verbose",
            "-v",
            "--config-dir",
            "-c",
        ] {
            let field = input
                .get_field_by_name(&op_blob::descriptor::proto_field_name(spelling))
                .unwrap();
            assert_eq!(field.json_name(), spelling);
        }
        let validator = jsonschema::validator_for(&source_input).unwrap();
        for (spelling, value) in [
            ("--format", serde_json::json!(["json"])),
            ("-f", serde_json::json!(["text"])),
            ("--count", serde_json::json!(["007"])),
            ("-n", serde_json::json!(["007"])),
            ("--verbose", serde_json::json!(true)),
            ("-v", serde_json::json!(true)),
        ] {
            let arguments = serde_json::json!({(spelling):value,"arguments":["sample"]});
            assert!(validator.is_valid(&arguments));
            let message = DynamicMessage::deserialize(input.clone(), &arguments).unwrap();
            let encoded = message.encode_to_vec();
            let decoded = DynamicMessage::decode(input.clone(), encoded.as_slice()).unwrap();
            let transported = serde_json::to_value(decoded).unwrap();
            assert_eq!(transported, arguments);
            assert!(validator.is_valid(&transported));
            let mut expected = vec![
                "widgets".to_owned(),
                "publish".to_owned(),
                spelling.to_owned(),
            ];
            if let Some(tokens) = value.as_array() {
                expected.extend(
                    tokens
                        .iter()
                        .map(|token| token.as_str().unwrap().to_owned()),
                );
            }
            expected.extend(["--".to_owned(), "sample".to_owned()]);
            assert_eq!(
                captured
                    .surface
                    .arguments(method_name, &transported)
                    .unwrap(),
                expected
            );
        }
        assert!(!validator.is_valid(&serde_json::json!({"--count":[7],"arguments":["sample"]})));
        assert!(!validator.is_valid(&serde_json::json!({"--unknown":true,"arguments":["sample"]})));
        assert!(!validator.is_valid(
            &serde_json::json!({"-f":["json"],"--format":["json"],"arguments":["sample"]})
        ));

        // Context restrictions use aliases from the same sealed snapshot.
        let snapshot: SurfaceSnapshot =
            serde_json::from_value(captured.state.surface.clone()).unwrap();
        let restored = ThreetchedSurface::from_snapshot(&binary, &snapshot).unwrap();
        let spellings = restored
            .option_spellings(method_name, "--config-dir")
            .unwrap();
        assert_eq!(spellings, ["-c", "--config-dir"]);
        assert!(
            validate_config_selector(
                &serde_json::json!({"-c":["/other/identity"]}),
                Path::new(&captured.state.config_dir),
                &spellings
            )
            .is_err()
        );

        let private_name = "private-skill-name";
        let edit = validate_noninteractive_command(
            "skills.edit",
            &serde_json::json!({"arguments":[private_name]}),
            &restored,
        )
        .unwrap_err();
        assert_eq!(
            edit.downcast_ref::<UnsupportedBeforeEffect>()
                .unwrap()
                .code(),
            "threetched_skills_edit_unsupported"
        );
        assert!(!edit.to_string().contains(private_name));
        let edit_spellings = restored.option_spellings("skills.add", "--edit").unwrap();
        assert_eq!(edit_spellings, ["-e", "--edit"]);
        for spelling in edit_spellings {
            let refusal = validate_noninteractive_command(
                "skills.add",
                &serde_json::json!({(spelling):true,"arguments":[private_name]}),
                &restored,
            )
            .unwrap_err();
            assert_eq!(
                refusal
                    .downcast_ref::<UnsupportedBeforeEffect>()
                    .unwrap()
                    .code(),
                "threetched_skills_add_editor_unsupported"
            );
            assert!(refusal.to_string().contains("omit --edit"));
            assert!(!refusal.to_string().contains(private_name));
            validate_noninteractive_command(
                "skills.add",
                &serde_json::json!({(spelling):false,"arguments":[private_name]}),
                &restored,
            )
            .unwrap();
        }
        validate_noninteractive_command(
            "skills.add",
            &serde_json::json!({"arguments":[private_name]}),
            &restored,
        )
        .unwrap();
        validate_noninteractive_command("widgets.publish", &serde_json::json!({}), &restored)
            .unwrap();
    }

    #[test]
    fn subsidiaries_may_list_and_set_zeroclaw_config_only() {
        let allowed = subsidiary_config_capabilities();
        assert!(allowed.contains(&command_policy("config.get").0));
        assert!(allowed.contains(&command_policy("config.list").0));
        assert!(allowed.contains(&command_policy("config.set").0));
        assert!(!allowed.contains(&command_policy("config.patch").0));
        assert!(!allowed.contains(&command_policy("gateway.restart").0));
        assert!(!allowed.contains(&command_policy("plugin.install").0));
        assert!(config_write_needs_reload("config.set"));
        assert!(config_write_needs_reload("config.patch"));
        assert!(!config_write_needs_reload("config.list"));
        assert!(!gateway_refresh_required(Some("same"), Some("same")));
        assert!(!gateway_refresh_required(None, None));
        assert!(gateway_refresh_required(Some("before"), Some("after")));
        assert!(gateway_refresh_required(None, Some("created")));
        assert!(gateway_refresh_required(Some("removed"), None));
    }

    #[test]
    fn identity_agent_keys_update_through_the_gateway_property() {
        assert!(identity_agent_config_path(
            "agents.subsidiary_0123456789abcdef0123456789abcdef.model_provider"
        ));
        assert!(identity_agent_config_path(
            "agents.dashboard.memory.backend"
        ));
        assert!(identity_agent_config_path(
            "mcp_bundles.id_dashboard.servers"
        ));
        assert!(identity_agent_config_path("mcp.servers.id_dashboard.url"));
        assert!(!identity_agent_config_path("agents.dashboard"));
        assert!(!identity_agent_config_path("gateway.port"));
        assert!(!identity_agent_config_path(
            "providers.models.opencode.go_dashboard.model"
        ));
        assert!(!identity_agent_config_path(
            "risk_profiles.identity_mcp_only.allowed_tools"
        ));
        assert!(!identity_agent_config_path("mcp.servers.other.url"));
        assert!(!identity_agent_config_path("mcp_bundles.default.servers"));
        let set = serde_json::json!({
            "arguments": ["agents.dashboard.model_provider", "opencode.go_dashboard"]
        });
        assert_eq!(
            identity_config_set(&set).unwrap().0,
            "agents.dashboard.model_provider"
        );
        assert_eq!(
            config_put_value("opencode.go_dashboard"),
            serde_json::json!("opencode.go_dashboard")
        );
        assert_eq!(config_put_value("[]"), serde_json::json!([]));
        assert!(identity_config_set(&serde_json::json!({
            "arguments": ["agents.dashboard.model_provider", "opencode.go_dashboard"],
            "--json": true
        }))
        .is_none());
    }

    #[test]
    fn standalone_reload_is_recognized_after_a_long_header() {
        let body = br#"{"error":"no daemon supervisor - running as standalone gateway. Restart the process to pick up config changes."}"#;
        let header = format!(
            "HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\nx-pad: {}\r\ncontent-length: {}\r\n\r\n",
            "p".repeat(700),
            body.len()
        );
        let mut raw = header.into_bytes();
        assert!(raw.len() > 512);
        assert!(!reload_response_complete(&raw[..512]));
        assert!(!reload_response_complete(&raw));
        raw.extend_from_slice(body);
        assert!(reload_response_complete(&raw));
        assert_eq!(
            classify_reload_response(&raw).unwrap(),
            GatewayRefresh::Standalone
        );
        assert_eq!(
            classify_reload_response(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n").unwrap(),
            GatewayRefresh::Reloaded
        );
        assert!(classify_reload_response(
            b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 2\r\n\r\n{}"
        )
        .is_err());
    }

    #[test]
    fn gateway_endpoint_accepts_only_a_loopback_http_origin() {
        assert_eq!(
            gateway_loopback_addr("http://127.0.0.1:844").unwrap(),
            std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 844))
        );
        assert_eq!(
            gateway_loopback_addr("http://[::1]:844").unwrap(),
            std::net::SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, 844))
        );
        for refused in [
            "http://localhost:844",
            "http://10.0.0.1:844",
            "https://127.0.0.1:844",
            "http://user@127.0.0.1:844",
            "http://127.0.0.1:844/admin/reload",
            "http://127.0.0.1",
            "http://127.0.0.1:0",
        ] {
            assert!(gateway_loopback_addr(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn command_policy_preserves_distinct_method_identity() {
        let (cap, subid) = command_policy("plugins.install");
        assert_ne!(cap, command_policy("plugins-install").0);
        super::super::common::oscal::validate_subid(&subid).unwrap();
        assert!(cap.starts_with("cap.software.threetched.call."));
    }

    #[test]
    fn config_selector_cannot_escape_sealed_context() {
        let root = Path::new("/var/lib/threetched");
        // Fixture spellings; production obtains this list from captured help.
        let spellings = ["-c", "--config-dir"];
        validate_config_selector(&serde_json::json!({}), root, &spellings).unwrap();
        for spelling in spellings {
            validate_config_selector(
                &serde_json::json!({(spelling):["/var/lib/threetched"]}),
                root,
                &spellings,
            )
            .unwrap();
            validate_config_selector(
                &serde_json::json!({(spelling):[["/var/lib/threetched"]]}),
                root,
                &spellings,
            )
            .unwrap();
            assert!(
                validate_config_selector(
                    &serde_json::json!({(spelling):["/other/identity"]}),
                    root,
                    &spellings
                )
                .is_err()
            );
            assert!(
                validate_config_selector(
                    &serde_json::json!({(spelling):[["/var/lib/threetched"],["/other/identity"]]}),
                    root,
                    &spellings
                )
                .is_err()
            );
        }
        assert!(validate_config_selector(&serde_json::json!({"-c":["/var/lib/threetched"], "--config-dir":["/var/lib/threetched"]}), root, &spellings).is_err());
    }

    #[test]
    fn cancelled_future_signals_the_owned_process_worker() {
        let flag = Arc::new(AtomicBool::new(false));
        {
            let _guard = CancelOnDrop(flag.clone());
        }
        assert!(flag.load(Ordering::Acquire));
    }
}
