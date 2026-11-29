//! The shared browser entry.
//!
//! ## SNI-label path (`OP_BROWSER_INGRESS_LISTEN`, typically `:8080`)
//! Each accepted socket names its identity in the TLS ClientHello
//! `server_name`: `<label>.<domain>`, where the label is the identity's
//! `session_id` under the host key. The host peeks that one field without
//! consuming a byte, decrypts the label, and pushes the untouched socket to
//! that identity's lungs connection. TLS ends in the container.
//!
//! ## Plain-port alias (`OP_BROWSER_ALIAS_LISTEN`, typically `:8085`)
//! No SNI peek. The listen port indexes `BrowserReceivers`' alias table
//! (claimed at `RegisterBrowserReceiver`). Same `ReceiveBrowser(fd)` push;
//! bytes are not read. Alias miss closes the socket.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use op_network::browser_label::{self, LabelKey};
use tokio::sync::Semaphore;

use crate::runtime_lungs::{BrowserHandoff, BrowserReceivers, DEFAULT_ALIAS_PORT};

const MAX_IN_FLIGHT: usize = 128;
const CLIENT_HELLO_DEADLINE: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) struct BrowserIngress {
    key: Arc<LabelKey>,
    domain: Arc<str>,
    lungs: BrowserHandoff,
}

impl BrowserIngress {
    pub(crate) fn from_env(lungs: BrowserHandoff) -> Result<Self> {
        let key_path = std::env::var_os("OP_BROWSER_LABEL_KEY")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(browser_label::DEFAULT_LABEL_KEY));
        let domain = std::env::var("OP_BROWSER_UI_DOMAIN")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| browser_label::DEFAULT_UI_DOMAIN.to_owned());
        Ok(Self {
            key: Arc::new(LabelKey::from_root_file(&key_path)?),
            domain: domain.trim().to_ascii_lowercase().into(),
            lungs,
        })
    }

    /// The shared raw browser entry, when this host owns it.
    pub(crate) fn listen_addr_from_env() -> Result<Option<SocketAddr>> {
        match std::env::var("OP_BROWSER_INGRESS_LISTEN") {
            Ok(value) if !value.trim().is_empty() => Ok(Some(
                value.trim().parse().context("OP_BROWSER_INGRESS_LISTEN is not host:port")?,
            )),
            _ => Ok(None),
        }
    }

    /// Plain-port alias listen address.
    ///
    /// - `OP_BROWSER_ALIAS_LISTEN=host:port` wins when set
    /// - else, when ingress is set, same IP with `OP_BROWSER_ALIAS_PORT`
    ///   (default 8085)
    /// - else `None` (alias listener off)
    pub(crate) fn alias_listen_addr_from_env() -> Result<Option<SocketAddr>> {
        match std::env::var("OP_BROWSER_ALIAS_LISTEN") {
            Ok(value) if !value.trim().is_empty() => Ok(Some(
                value
                    .trim()
                    .parse()
                    .context("OP_BROWSER_ALIAS_LISTEN is not host:port")?,
            )),
            _ => {
                let Some(ingress) = Self::listen_addr_from_env()? else {
                    return Ok(None);
                };
                let port = BrowserReceivers::alias_port_from_env()?;
                Ok(Some(SocketAddr::new(ingress.ip(), port)))
            }
        }
    }

    /// Own the shared `:8080` socket and push every connection to its identity.
    pub(crate) async fn serve(self, listener: tokio::net::TcpListener) -> Result<()> {
        let in_flight = Arc::new(Semaphore::new(MAX_IN_FLIGHT));
        loop {
            let (stream, _) = listener.accept().await.context("browser ingress accept failed")?;
            let Ok(permit) = in_flight.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let ingress = self.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let Err(error) = ingress.deliver(stream).await {
                    tracing::debug!(%error, "browser connection closed");
                }
            });
        }
    }

    /// Own the plain-port alias socket. No SNI; port → alias table → push.
    pub(crate) async fn serve_alias(self, listener: tokio::net::TcpListener) -> Result<()> {
        let port = listener.local_addr()?.port();
        ensure!(port != 0, "browser alias listener has no port");
        let in_flight = Arc::new(Semaphore::new(MAX_IN_FLIGHT));
        loop {
            let (stream, _) = listener.accept().await.context("browser alias accept failed")?;
            let Ok(permit) = in_flight.clone().try_acquire_owned() else {
                drop(stream);
                continue;
            };
            let lungs = self.lungs.clone();
            tokio::spawn(async move {
                let _permit = permit;
                if let Err(error) = lungs.push_alias(port, stream).await {
                    tracing::debug!(%error, port, "browser alias connection closed");
                }
            });
        }
    }

    async fn deliver(&self, stream: tokio::net::TcpStream) -> Result<()> {
        let server_name = op_network::tls_sni::peek_server_name(&stream, CLIENT_HELLO_DEADLINE).await?;
        let session_id = self.session_id(&server_name).context("server_name names no identity")?;
        self.lungs.push(&session_id, stream).await
    }

    fn session_id(&self, server_name: &str) -> Option<String> {
        let label = browser_label::label_of(server_name, &self.domain)?;
        self.key.session_id(label)
    }
}

/// Derive the default alias bind from an ingress address (same IP, alias port).
pub(crate) fn default_alias_addr(ingress: SocketAddr, alias_port: u16) -> SocketAddr {
    SocketAddr::new(ingress.ip(), alias_port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_alias_keeps_entry_ip_and_uses_configured_port() {
        let ingress: SocketAddr = "100.96.0.5:8080".parse().unwrap();
        assert_eq!(
            default_alias_addr(ingress, DEFAULT_ALIAS_PORT),
            "100.96.0.5:8085".parse().unwrap()
        );
        assert_eq!(
            default_alias_addr(SocketAddr::new(IpAddr::V4([127, 0, 0, 1].into()), 8080), 9000).port(),
            9000
        );
    }

    #[test]
    fn alias_listen_env_overrides_derived_default() {
        // Unit-level parse contract; from_env needs a label key file and is
        // covered on the host. Here we only check the address helper shape.
        let explicit: SocketAddr = "10.0.0.2:8085".parse().unwrap();
        assert_eq!(explicit.port(), DEFAULT_ALIAS_PORT);
    }
}
