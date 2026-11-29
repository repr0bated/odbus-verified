//! Receive browser sockets the host pushes over this identity's lungs
//! connection and serve each one with the container UI door's TLS router.
//!
//! Replaces the `op-tunnel-door` splice to `127.0.0.1:8443`. Nothing waits:
//! the host calls `ReceiveBrowser(h)` after SNI-label lookup.

use std::os::fd::OwnedFd;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use zbus::Proxy;

use crate::tls_door::UpgradeableDoor;

const LUNGS_OBJECT_PATH: &str = "/org/opdbus/v1/lungs";
const LUNGS_INTERFACE: &str = "org.opdbus.v1.LungsV1";
const LUNGS_BUS_NAME: &str = "org.opdbus.v1";
const RECEIVER_PATH: &str = "/org/opdbus/v1/browser";
const MAX_ACTIVE: usize = 64;
/// Where the identity records its own UI URI (same path as the former splice door).
pub const UI_URI_FILE: &str = "/run/opdbus/browser/ui-uri";

struct Receiver {
    door: UpgradeableDoor,
    active: Arc<Semaphore>,
}

#[zbus::interface(name = "org.opdbus.v1.BrowserV1")]
impl Receiver {
    /// Take one browser socket. `false` closes it on the host side.
    async fn receive_browser(&self, fd: zbus::zvariant::OwnedFd) -> bool {
        let Ok(permit) = self.active.clone().try_acquire_owned() else {
            return false;
        };
        let browser = match adopt(fd.into()) {
            Ok(browser) => browser,
            Err(error) => {
                tracing::warn!(%error, "pushed browser socket refused");
                return false;
            }
        };
        let accepted = self.door.take(browser);
        drop(permit);
        accepted
    }
}

fn adopt(fd: OwnedFd) -> Result<TcpStream> {
    let stream = std::net::TcpStream::from(fd);
    stream.set_nonblocking(true)?;
    TcpStream::from_std(stream).context("adopt pushed browser socket")
}

fn write_ui_uri(uri: &str) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = Path::new(UI_URI_FILE);
    let parent = path.parent().context("UI URI file has no parent")?;
    std::fs::create_dir_all(parent)?;
    let staged = path.with_extension("tmp");
    std::fs::write(&staged, format!("{uri}\n"))?;
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o644))?;
    std::fs::rename(&staged, path)?;
    Ok(())
}

/// Host lungs socket this identity connects to for browser pushes.
pub(crate) fn host_lungs_socket() -> PathBuf {
    if let Ok(path) = std::env::var("OP_BROWSER_LUNGS_SOCKET") {
        let path = path.trim();
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    for candidate in [
        "/run/mounts/opdbus/lungs/lungs.sock",
        "/run/opdbus/lungs/lungs.sock",
    ] {
        if Path::new(candidate).is_socket() {
            return PathBuf::from(candidate);
        }
    }
    PathBuf::from("/run/mounts/opdbus/lungs/lungs.sock")
}

trait PathIsSocket {
    fn is_socket(&self) -> bool;
}

impl PathIsSocket for Path {
    fn is_socket(&self) -> bool {
        std::fs::metadata(self)
            .map(|metadata| metadata.file_type().is_socket())
            .unwrap_or(false)
    }
}

/// Export `BrowserV1` on the host lungs connection and serve pushed sockets
/// with `door` until the connection ends.
pub(crate) async fn run(door: UpgradeableDoor) -> Result<()> {
    let socket = host_lungs_socket();
    ensure!(
        socket.is_socket(),
        "host lungs socket for browser push is absent: {}",
        socket.display()
    );
    let stream = tokio::net::UnixStream::connect(&socket)
        .await
        .with_context(|| format!("connect identity lungs {}", socket.display()))?;
    let connection = zbus::connection::Builder::unix_stream(stream)
        .p2p()
        .auth_mechanism(zbus::connection::AuthMechanism::Anonymous)
        .serve_at(
            RECEIVER_PATH,
            Receiver {
                door,
                active: Arc::new(Semaphore::new(MAX_ACTIVE)),
            },
        )?
        .build()
        .await
        .context("negotiate identity lungs for browser push")?;
    let lungs = Proxy::new(&connection, LUNGS_BUS_NAME, LUNGS_OBJECT_PATH, LUNGS_INTERFACE).await?;
    let bound: bool = lungs.call("BindCurrentContainer", &()).await?;
    ensure!(bound, "lungs refused the current container binding");
    let registered: bool = lungs.call("RegisterBrowserReceiver", &()).await?;
    ensure!(registered, "lungs refused the browser receiver");
    match lungs.call::<_, _, String>("BrowserUri", &()).await {
        Ok(uri) => {
            if let Err(error) = write_ui_uri(&uri) {
                tracing::warn!(%error, "UI URI file unavailable");
            }
        }
        Err(error) => tracing::warn!(%error, "UI URI unavailable"),
    }
    tracing::info!(lungs = %socket.display(), "browser push receiver registered on lungs");
    connection.closed().await;
    anyhow::bail!("identity lungs connection closed")
}
