//! Push browser sockets to the identity's own lungs connection.
//!
//! The container's lungs client exports `org.opdbus.v1.BrowserV1` and says so
//! once with `RegisterBrowserReceiver`. The host pushes each accepted socket
//! with `ReceiveBrowser(h)` on that connection. Nothing waits or polls: the
//! entry exists while the connection is open and goes when it closes.
//!
//! Optional plain-port alias: the same registration may claim
//! `OP_BROWSER_ALIAS_PORT` (default 8085). First identity to claim a port wins;
//! a different identity's claim is rejected; the same identity may refresh.
//! Alias miss refuses the socket. The SNI-label path does not use this table.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

const RECEIVER_PATH: &str = "/org/opdbus/v1/browser";
const RECEIVER_INTERFACE: &str = "org.opdbus.v1.BrowserV1";
const MAX_RECEIVERS: usize = 64;
const PUSH_TIMEOUT: Duration = Duration::from_secs(5);
/// Default plain-port alias claimed at `RegisterBrowserReceiver` when the host
/// alias listener is enabled. Overridable with `OP_BROWSER_ALIAS_PORT`.
pub(crate) const DEFAULT_ALIAS_PORT: u16 = 8085;

struct Receiver {
    connection_id: u64,
    connection: zbus::Connection,
}

struct AliasClaim {
    session_id: String,
    connection_id: u64,
}

/// The index of identities whose container can receive a browser socket now,
/// keyed by `session_id`, plus an optional plain-port alias table
/// (`listen_port` → identity). Written only by the identity's own registration
/// and by its connection closing.
#[derive(Default)]
pub(crate) struct BrowserReceivers {
    by_session: Mutex<HashMap<String, Receiver>>,
    by_alias_port: Mutex<HashMap<u16, AliasClaim>>,
}

impl BrowserReceivers {
    pub(crate) fn register(&self, session_id: String, connection_id: u64, connection: zbus::Connection) -> Result<()> {
        let mut receivers = self.by_session.lock().map_err(|_| anyhow::anyhow!("browser receivers poisoned"))?;
        ensure!(
            receivers.len() < MAX_RECEIVERS || receivers.contains_key(&session_id),
            "browser receiver bound reached"
        );
        // A newer connection of the same identity replaces the older one.
        receivers.insert(session_id, Receiver { connection_id, connection });
        Ok(())
    }

    /// Claim the plain-port alias for this identity.
    ///
    /// Claim semantics (deterministic):
    /// - port free → claim succeeds
    /// - port held by the same `session_id` → refresh to this connection
    /// - port held by another `session_id` → `Err` (first wins; no steal)
    pub(crate) fn claim_alias(&self, port: u16, session_id: &str, connection_id: u64) -> Result<()> {
        ensure!(port != 0, "browser alias port must be non-zero");
        let mut aliases = self.by_alias_port.lock().map_err(|_| anyhow::anyhow!("browser aliases poisoned"))?;
        match aliases.get(&port) {
            Some(claim) if claim.session_id == session_id => {
                aliases.insert(
                    port,
                    AliasClaim {
                        session_id: session_id.to_owned(),
                        connection_id,
                    },
                );
                Ok(())
            }
            Some(claim) => bail!(
                "browser alias port {port} is already claimed by session {}",
                claim.session_id
            ),
            None => {
                aliases.insert(
                    port,
                    AliasClaim {
                        session_id: session_id.to_owned(),
                        connection_id,
                    },
                );
                Ok(())
            }
        }
    }

    /// The `session_id` that currently owns `port`, if any.
    pub(crate) fn session_for_alias(&self, port: u16) -> Option<String> {
        self.by_alias_port
            .lock()
            .ok()?
            .get(&port)
            .map(|claim| claim.session_id.clone())
    }

    pub(crate) fn forget_connection(&self, connection_id: u64) {
        if let Ok(mut receivers) = self.by_session.lock() {
            receivers.retain(|_, receiver| receiver.connection_id != connection_id);
        }
        if let Ok(mut aliases) = self.by_alias_port.lock() {
            aliases.retain(|_, claim| claim.connection_id != connection_id);
        }
    }

    /// Push one accepted socket to the identity. No receiver, a failed call,
    /// or a refusal closes the socket; it never goes anywhere else.
    pub(crate) async fn push(&self, session_id: &str, fd: OwnedFd) -> Result<()> {
        let connection = self.by_session.lock()
            .map_err(|_| anyhow::anyhow!("browser receivers poisoned"))?
            .get(session_id)
            .map(|receiver| receiver.connection.clone())
            .context("identity has no browser receiver")?;
        let fd = zbus::zvariant::OwnedFd::from(fd);
        let reply = tokio::time::timeout(
            PUSH_TIMEOUT,
            connection.call_method(None::<&str>, RECEIVER_PATH, Some(RECEIVER_INTERFACE), "ReceiveBrowser", &(fd,)),
        )
        .await
        .context("browser push timed out")?
        .context("browser push failed")?;
        let accepted: bool = reply.body().deserialize().context("browser push reply is malformed")?;
        ensure!(accepted, "identity refused the browser socket");
        Ok(())
    }

    /// Push by plain-port alias. Unknown or released ports refuse the socket.
    pub(crate) async fn push_alias(&self, port: u16, fd: OwnedFd) -> Result<()> {
        let session_id = self
            .session_for_alias(port)
            .with_context(|| format!("browser alias port {port} has no receiver"))?;
        self.push(&session_id, fd).await
    }

    /// Configured alias port number (`OP_BROWSER_ALIAS_PORT`, default 8085).
    pub(crate) fn alias_port_from_env() -> Result<u16> {
        match std::env::var("OP_BROWSER_ALIAS_PORT") {
            Ok(value) if !value.trim().is_empty() => value
                .trim()
                .parse()
                .context("OP_BROWSER_ALIAS_PORT is not a TCP port"),
            _ => Ok(DEFAULT_ALIAS_PORT),
        }
    }

    /// Port actually claimed at `RegisterBrowserReceiver`: the port of
    /// `OP_BROWSER_ALIAS_LISTEN` when set, else `alias_port_from_env()` when the
    /// SNI ingress is enabled (derived `<ingress-ip>:<alias-port>`). `None`
    /// when the host will not bind an alias listener.
    pub(crate) fn alias_claim_port_from_env() -> Result<Option<u16>> {
        match std::env::var("OP_BROWSER_ALIAS_LISTEN") {
            Ok(value) if !value.trim().is_empty() => {
                let addr: std::net::SocketAddr = value
                    .trim()
                    .parse()
                    .context("OP_BROWSER_ALIAS_LISTEN is not host:port")?;
                ensure!(addr.port() != 0, "OP_BROWSER_ALIAS_LISTEN port must be non-zero");
                Ok(Some(addr.port()))
            }
            _ => match std::env::var("OP_BROWSER_INGRESS_LISTEN") {
                Ok(value) if !value.trim().is_empty() => Ok(Some(Self::alias_port_from_env()?)),
                _ => Ok(None),
            },
        }
    }

    #[cfg(test)]
    pub(crate) fn receiver_count(&self) -> usize {
        self.by_session.lock().map(|receivers| receivers.len()).unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn alias_count(&self) -> usize {
        self.by_alias_port.lock().map(|aliases| aliases.len()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    struct Sink(tokio::sync::mpsc::Sender<OwnedFd>);

    #[zbus::interface(name = "org.opdbus.v1.BrowserV1")]
    impl Sink {
        async fn receive_browser(&self, fd: zbus::zvariant::OwnedFd) -> bool {
            self.0.send(fd.into()).await.is_ok()
        }
    }

    async fn pair() -> (zbus::Connection, zbus::Connection, tokio::sync::mpsc::Receiver<OwnedFd>) {
        let (host, container) = tokio::net::UnixStream::pair().unwrap();
        let (sender, received) = tokio::sync::mpsc::channel(4);
        let host = zbus::connection::Builder::unix_stream(host)
            .server(zbus::Guid::generate()).unwrap().p2p()
            .auth_mechanism(zbus::connection::AuthMechanism::Anonymous)
            .build();
        let container = zbus::connection::Builder::unix_stream(container).p2p()
            .auth_mechanism(zbus::connection::AuthMechanism::Anonymous)
            .serve_at(RECEIVER_PATH, Sink(sender)).unwrap()
            .build();
        let (host, container) = tokio::try_join!(host, container).unwrap();
        (host, container, received)
    }

    fn socket() -> (std::os::unix::net::UnixStream, OwnedFd) {
        let (kept, pushed) = std::os::unix::net::UnixStream::pair().unwrap();
        (kept, pushed.into())
    }

    #[tokio::test]
    async fn each_push_reaches_only_its_own_identity() {
        let receivers = BrowserReceivers::default();
        let (host_a, _container_a, mut received_a) = pair().await;
        let (host_b, _container_b, mut received_b) = pair().await;
        receivers.register("session-a".into(), 1, host_a).unwrap();
        receivers.register("session-b".into(), 2, host_b).unwrap();

        let (mut kept, pushed) = socket();
        receivers.push("session-a", pushed).await.unwrap();
        let delivered = received_a.recv().await.unwrap();
        assert!(received_b.try_recv().is_err());

        let mut delivered = std::os::unix::net::UnixStream::from(delivered);
        kept.write_all(b"hello").unwrap();
        let mut bytes = [0u8; 5];
        delivered.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"hello");
    }

    #[tokio::test]
    async fn no_receiver_or_a_closed_one_delivers_nothing() {
        let receivers = BrowserReceivers::default();
        let (_, pushed) = socket();
        assert!(receivers.push("unknown", pushed).await.is_err());

        let (host, _container, _received) = pair().await;
        receivers.register("session-a".into(), 7, host).unwrap();
        assert_eq!(receivers.receiver_count(), 1);
        receivers.forget_connection(7);
        assert_eq!(receivers.receiver_count(), 0);
        let (_, pushed) = socket();
        assert!(receivers.push("session-a", pushed).await.is_err());
    }

    #[tokio::test]
    async fn alias_hit_pushes_to_the_claiming_identity() {
        let receivers = BrowserReceivers::default();
        let (host_a, _container_a, mut received_a) = pair().await;
        let (host_b, _container_b, mut received_b) = pair().await;
        receivers.register("session-a".into(), 1, host_a).unwrap();
        receivers.register("session-b".into(), 2, host_b).unwrap();
        receivers.claim_alias(8085, "session-a", 1).unwrap();

        let (mut kept, pushed) = socket();
        receivers.push_alias(8085, pushed).await.unwrap();
        let delivered = received_a.recv().await.unwrap();
        assert!(received_b.try_recv().is_err());

        let mut delivered = std::os::unix::net::UnixStream::from(delivered);
        kept.write_all(b"alias").unwrap();
        let mut bytes = [0u8; 5];
        delivered.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"alias");
    }

    #[test]
    fn alias_miss_and_conflict_are_deterministic() {
        let receivers = BrowserReceivers::default();
        assert!(receivers.session_for_alias(8085).is_none());
        receivers.claim_alias(8085, "session-a", 1).unwrap();
        assert_eq!(receivers.session_for_alias(8085).as_deref(), Some("session-a"));
        // Same identity may refresh.
        receivers.claim_alias(8085, "session-a", 9).unwrap();
        assert_eq!(receivers.session_for_alias(8085).as_deref(), Some("session-a"));
        // First wins: another identity is refused.
        let err = receivers.claim_alias(8085, "session-b", 2).unwrap_err().to_string();
        assert!(err.contains("already claimed"));
        assert_eq!(receivers.session_for_alias(8085).as_deref(), Some("session-a"));
        receivers.forget_connection(9);
        assert!(receivers.session_for_alias(8085).is_none());
        assert_eq!(receivers.alias_count(), 0);
    }

    #[tokio::test]
    async fn alias_miss_refuses_without_touching_other_receivers() {
        let receivers = BrowserReceivers::default();
        let (host, _container, mut received) = pair().await;
        receivers.register("session-a".into(), 1, host).unwrap();
        receivers.claim_alias(8085, "session-a", 1).unwrap();
        let (_, pushed) = socket();
        assert!(receivers.push_alias(9999, pushed).await.is_err());
        assert!(received.try_recv().is_err());
    }
}
