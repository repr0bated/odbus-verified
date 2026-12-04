//! 3tchedFS host view mount owner: mount/unmount/start/stop/status.
//!
//! Every path, the view selection and the FUSE options come from the plugin's
//! declared [`MountDeclaration`] (part of the sealed `FilesystemProtocol`).
//! Mounting is delegated to the existing `3tched-fs` binary entry points
//! (`capture --schema-only` then `mount`), exactly as `mount-3tchedfs` does;
//! this module never speaks the FUSE protocol itself.
//!
//! `threetched` (threetchedFS) remains its own plugin and mount; this owner
//! only mounts the 3tchedFS view, which excludes `threetched`.

use std::{
    fs,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt},
        process::CommandExt,
    },
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use super::{FilesystemProtocol, MountDeclaration, PluginSelectionMode};

/// `mount` / `start`: mount the declared view if absent. No caller-chosen
/// paths or options; the declaration is the only authority.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MountInput {}

/// `unmount` / `stop`: idempotent clean unmount of the declared target.
#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnmountInput {
    /// Fall back to a lazy detach (`fusermount3 -u -z`) if a clean unmount is busy.
    #[serde(default)]
    pub lazy: bool,
}

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatusInput {}

/// Observed kernel mount state for the declared target. Never fabricated.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MountStatus {
    pub view: String,
    pub target: String,
    pub mounted: bool,
    /// Mounted with the declared filesystem type and source label.
    pub healthy: bool,
    pub filesystem_type: Option<String>,
    pub source: Option<String>,
    /// Detached daemon started by `mount`, if its pid file is still live.
    pub daemon_pid: Option<u32>,
}

fn declaration() -> (String, MountDeclaration) {
    let protocol = FilesystemProtocol::default();
    (protocol.filesystem_type, protocol.mount)
}

/// (fstype, source) of the mount whose mountpoint is exactly `target`.
fn mountinfo(target: &str) -> Result<Option<(String, String)>> {
    let table = fs::read_to_string("/proc/self/mountinfo").context("read mountinfo")?;
    let mut found = None;
    for line in table.lines() {
        let Some((pre, post)) = line.split_once(" - ") else {
            continue;
        };
        let fields: Vec<&str> = pre.split(' ').collect();
        if fields.get(4).map(|m| unescape(m)) != Some(target.to_string()) {
            continue;
        }
        let mut post = post.split(' ');
        let fstype = post.next().unwrap_or_default().to_string();
        let source = unescape(post.next().unwrap_or_default());
        // Later entries stack over earlier ones; the last one is visible.
        found = Some((fstype, source));
    }
    Ok(found)
}

fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            if let Ok(code) = u8::from_str_radix(&field[i + 1..i + 4], 8) {
                out.push(code);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn daemon_pid(decl: &MountDeclaration) -> Option<u32> {
    let pid: u32 = fs::read_to_string(Path::new(&decl.runtime_dir).join("daemon.pid"))
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Path::new(&format!("/proc/{pid}")).exists().then_some(pid)
}

pub fn status() -> Result<MountStatus> {
    let (filesystem_type, decl) = declaration();
    let observed = mountinfo(&decl.target)?;
    let healthy = observed
        .as_ref()
        .is_some_and(|(fstype, source)| *fstype == filesystem_type && *source == decl.view);
    Ok(MountStatus {
        mounted: observed.is_some(),
        healthy,
        filesystem_type: observed.as_ref().map(|(fstype, _)| fstype.clone()),
        source: observed.map(|(_, source)| source),
        daemon_pid: daemon_pid(&decl),
        view: decl.view,
        target: decl.target,
    })
}

/// Root-owned real directory with the declared mode; created if missing.
fn ensure_dir(path: &str, mode: u32) -> Result<()> {
    let path = Path::new(path);
    if fs::symlink_metadata(path).is_err() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(mode)
            .create(path)
            .with_context(|| format!("create {}", path.display()))?;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.file_type().is_dir() && meta.mode() & 0o7777 == mode,
        "unsafe directory (expected real dir mode {mode:o}): {}",
        path.display()
    );
    Ok(())
}

fn read_protected(path: &str) -> Result<String> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("missing {path}"))?;
    ensure!(
        meta.file_type().is_file() && meta.uid() == 0 && meta.mode() & 0o077 == 0,
        "unsafe host identity file: {path}"
    );
    Ok(fs::read_to_string(path)?.split_whitespace().collect())
}

/// Host identity the view breathes for (session UUID, local call owner UID).
fn identity(decl: &MountDeclaration) -> Result<(String, u32)> {
    let session = read_protected(&decl.identity.session_file)?;
    let shape = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = session.split('-').collect();
    ensure!(
        parts.len() == shape.len()
            && parts.iter().zip(shape).all(|(part, len)| {
                part.len() == len && part.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            }),
        "invalid lungs session in {}",
        decl.identity.session_file
    );
    let owner_uid = read_protected(&decl.identity.call_owner_uid_file)?
        .parse()
        .with_context(|| {
            format!(
                "invalid call owner UID in {}",
                decl.identity.call_owner_uid_file
            )
        })?;
    Ok((session, owner_uid))
}

/// Translate the declared options into `3tched-fs mount` flags. The binary
/// always applies default_permissions,nodev,nosuid,noexec,noatime and is rw
/// for a lungs-backed mount; a declaration that asks otherwise is rejected
/// rather than silently ignored.
fn option_flags(decl: &MountDeclaration) -> Result<Vec<String>> {
    let o = &decl.options;
    ensure!(
        o.default_permissions && o.nodev && o.nosuid && o.noexec && o.noatime,
        "3tched-fs always mounts default_permissions,nodev,nosuid,noexec,noatime"
    );
    ensure!(
        !o.read_only,
        "a lungs-backed 3tchedFS view is always rw (call files are written)"
    );
    let mut flags = Vec::new();
    if o.allow_other {
        flags.push("--allow-other".to_string());
    }
    if o.auto_unmount {
        flags.push("--auto-unmount".to_string());
    }
    Ok(flags)
}

/// Shared preflight + capture; returns the ready-to-run `3tched-fs mount` command.
fn prepare(filesystem_type: &str, decl: &MountDeclaration) -> Result<Option<Command>> {
    if let Some((fstype, source)) = mountinfo(&decl.target)? {
        ensure!(
            fstype == filesystem_type && source == decl.view,
            "{} is already mounted as {fstype} from {source}, not the declared {} view",
            decl.target,
            decl.view
        );
        return Ok(None);
    }
    let b = &decl.backing;
    let binary = Path::new(&b.binary);
    ensure!(
        binary
            .metadata()
            .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0),
        "missing mount binary {}",
        b.binary
    );
    ensure!(
        fs::metadata("/dev/fuse").is_ok_and(|m| m.file_type().is_char_device()),
        "missing /dev/fuse"
    );
    ensure!(
        Path::new(&b.capture_catalog)
            .join(".manifest.json")
            .is_file(),
        "sealed release catalog is unavailable: {}",
        b.capture_catalog
    );
    let (session, owner_uid) = identity(decl)?;
    let flags = option_flags(decl)?;
    ensure_dir(&decl.runtime_dir, 0o700)?;
    ensure_dir(&decl.target, decl.target_mode)?;
    ensure!(
        fs::read_dir(&decl.target)?.next().is_none(),
        "mountpoint is not empty: {}",
        decl.target
    );
    ensure_dir(&b.store, 0o700)?;

    let selection = match decl.plugin_selection.mode {
        PluginSelectionMode::Exclude => "--exclude-plugin",
        PluginSelectionMode::Include => "--include-plugin",
    };
    let plugins = decl.plugin_selection.plugins.join(",");
    let capture_log = fs::File::create(Path::new(&decl.runtime_dir).join("capture.json"))?;
    let captured = Command::new(binary)
        .args(["--store", &b.store, "capture", "--schema-only"])
        .args(["--catalog", &b.capture_catalog, "--state", &b.state])
        .args([selection, &plugins])
        .stdin(Stdio::null())
        .stdout(capture_log)
        .status()
        .context("run 3tched-fs capture")?;
    ensure!(captured.success(), "3tched-fs capture failed: {captured}");

    let mut mount = Command::new(binary);
    mount
        .args(["--store", &b.store, "mount"])
        .args(["--fs-name", &decl.view, "--surface", &decl.surface])
        .args(["--catalog", &b.catalog, "--state", &b.state])
        .args(flags)
        .args(["--call-owner-uid", &owner_uid.to_string()])
        .args([
            "--lungs-socket",
            &b.lungs_socket,
            "--lungs-session",
            &session,
        ])
        .arg(&decl.target)
        .stdin(Stdio::null());
    Ok(Some(mount))
}

/// Detached mount: start the daemon in its own session, wait for the declared
/// mount to appear. Idempotent when the declared view is already mounted.
pub fn mount(_: MountInput) -> Result<MountStatus> {
    let (filesystem_type, decl) = declaration();
    let Some(mut command) = prepare(&filesystem_type, &decl)? else {
        return status();
    };
    let log = fs::File::create(Path::new(&decl.runtime_dir).join("daemon.log"))?;
    let mut child = command
        .stdout(log.try_clone()?)
        .stderr(log)
        .process_group(0)
        .spawn()
        .context("spawn 3tched-fs mount")?;
    fs::write(
        Path::new(&decl.runtime_dir).join("daemon.pid"),
        format!("{}\n", child.id()),
    )?;
    let deadline = Instant::now() + Duration::from_millis(decl.ready_timeout_ms);
    while Instant::now() < deadline {
        let current = status()?;
        if current.healthy {
            return Ok(current);
        }
        if let Some(exit) = child.try_wait()? {
            bail!(
                "3tched-fs mount exited {exit}; see {}/daemon.log",
                decl.runtime_dir
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    bail!(
        "mount did not become ready; see {}/daemon.log",
        decl.runtime_dir
    )
}

/// Foreground mount for a supervisor (runit `run`): same declaration and
/// preflight, then exec the FUSE daemon so the supervisor owns its pid.
/// Returns only on error. If the view is already mounted by someone else this
/// refuses rather than exiting 0 (which would make runit respawn-loop).
pub fn run_foreground() -> Result<std::convert::Infallible> {
    let (filesystem_type, decl) = declaration();
    let Some(mut command) = prepare(&filesystem_type, &decl)? else {
        bail!(
            "{} is already mounted outside this supervisor; stop it first",
            decl.target
        );
    };
    Err(command.exec()).context("exec 3tched-fs mount")
}

/// Clean, idempotent unmount of the declared target (`fusermount3 -u`).
pub fn unmount(input: UnmountInput) -> Result<MountStatus> {
    let (filesystem_type, decl) = declaration();
    let Some((fstype, source)) = mountinfo(&decl.target)? else {
        let _ = fs::remove_file(Path::new(&decl.runtime_dir).join("daemon.pid"));
        return status();
    };
    ensure!(
        fstype == filesystem_type && source == decl.view,
        "refusing to unmount {}: mounted as {fstype} from {source}, not the declared view",
        decl.target
    );
    let clean = Command::new(&decl.unmount_command)
        .args(["-u", &decl.target])
        .stdin(Stdio::null())
        .status()
        .with_context(|| format!("run {}", decl.unmount_command))?;
    if !clean.success() {
        ensure!(
            input.lazy,
            "{} -u {} failed: {clean}",
            decl.unmount_command,
            decl.target
        );
        let detached = Command::new(&decl.unmount_command)
            .args(["-u", "-z", &decl.target])
            .stdin(Stdio::null())
            .status()?;
        ensure!(
            detached.success(),
            "lazy unmount of {} failed: {detached}",
            decl.target
        );
    }
    // --auto-unmount daemons exit once the kernel mount is gone.
    let _ = fs::remove_file(Path::new(&decl.runtime_dir).join("daemon.pid"));
    status()
}
