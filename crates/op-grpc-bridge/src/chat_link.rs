//! Authenticated ChatLink on the existing TLS door — Node workers retired.
//!
//! Turns are Rust-only: `chat_response.submit_turn` snapshots selection, publishes
//! a content-free wake to `/run/opdbus/lungs/chat-responder.sock`, and the
//! container `op-chat-responder` runs
//! `chat-route --process-pending-turn <UUID>`.
//!
//! `IDENTITY_CHAT_WORKERS_FILE` formerly named per-principal Node executables.
//! That path is removed. If the variable is still set, production binding fails
//! closed with an explicit error (no silent ignore, no Node spawn). When unset,
//! ChatLink remains registered for compatibility but every `Exchange` refuses
//! with `FailedPrecondition` pointing at the Rust responder path.

use std::pin::Pin;

use futures::Stream;
use tonic::{Request, Response, Status};

use crate::{
    proto::{ChatLinkChunk, ChatLinkRequest, chat_link_server::ChatLink},
    service::BridgeService,
};

pub(crate) const MAX_REQUEST_BYTES: usize = 1024 * 1024;
pub(crate) const MAX_CHUNK_BYTES: usize = 16 * 1024 * 1024;
// Bytes-field tag and varint length are outside the JSON size contract.
pub(crate) const MAX_REQUEST_PROTO_BYTES: usize = MAX_REQUEST_BYTES + 5;
pub(crate) const MAX_CHUNK_PROTO_BYTES: usize = MAX_CHUNK_BYTES + 5;

const RETIRED_MESSAGE: &str = "ChatLink Node identity-chat workers are retired; \
turns use chat_response.submit_turn → op-chat-responder → \
chat-route --process-pending-turn";

#[derive(Clone)]
pub(crate) struct ChatLinkService {
    bridge: BridgeService,
}

impl ChatLinkService {
    /// Bind ChatLink without spawning workers. Refuses startup when the retired
    /// Node worker config env is still present.
    pub(crate) async fn from_env(bridge: BridgeService) -> anyhow::Result<Self> {
        if let Some(path) = std::env::var_os("IDENTITY_CHAT_WORKERS_FILE") {
            anyhow::bail!(
                "IDENTITY_CHAT_WORKERS_FILE is set ({}); Node identity-chat workers are retired. \
Unset that env and use chat_response.submit_turn → /run/opdbus/lungs/chat-responder.sock → \
chat-route --process-pending-turn",
                path.to_string_lossy()
            );
        }
        tracing::info!(
            target: "op_grpc_bridge::chat_link",
            "ChatLink Node workers retired; turns route only via Rust chat-route responder wake"
        );
        Ok(Self { bridge })
    }
}

#[tonic::async_trait]
impl ChatLink for ChatLinkService {
    type ExchangeStream = Pin<Box<dyn Stream<Item = Result<ChatLinkChunk, Status>> + Send>>;

    async fn exchange(
        &self,
        request: Request<ChatLinkRequest>,
    ) -> Result<Response<Self::ExchangeStream>, Status> {
        // Still authenticate so unauthenticated callers never get a fixture bypass.
        let caller = self.bridge.authenticate(&request).await?;
        self.bridge.authorize_chat(&caller).await?;
        tracing::warn!(
            target: "op_grpc_bridge::chat_link",
            principal_id = %caller.principal_id,
            "{RETIRED_MESSAGE}"
        );
        Err(Status::failed_precondition(RETIRED_MESSAGE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;
    use tokio::sync::Mutex;

    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    struct EnvGuard {
        key: &'static str,
        previous: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var_os(key);
            // FIXME: Audit that the environment access only happens in single-threaded code.
            unsafe { std::env::set_var(key, value) };
            Self { key, previous }
        }

        fn clear(key: &'static str) -> Self {
            let previous = std::env::var_os(key);
            // FIXME: Audit that the environment access only happens in single-threaded code.
            unsafe { std::env::remove_var(key) };
            Self { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.previous {
                // FIXME: Audit that the environment access only happens in single-threaded code.
                Some(value) => unsafe { std::env::set_var(self.key, value) },
                // FIXME: Audit that the environment access only happens in single-threaded code.
                None => unsafe { std::env::remove_var(self.key) },
            }
        }
    }

    fn production_source() -> &'static str {
        let source = include_str!("chat_link.rs");
        source
            .split("#[cfg(test)]")
            .next()
            .expect("chat_link.rs keeps production code above the test module")
    }

    #[tokio::test]
    async fn chat_link_has_no_unauthenticated_fixture_bypass() {
        let _guard = env_lock().lock().await;
        let _clear = EnvGuard::clear("IDENTITY_CHAT_WORKERS_FILE");
        let core = crate::BridgeCore::new(crate::Catalog::from_entries(Vec::new()).unwrap());
        let service = ChatLinkService::from_env(BridgeService::new(core))
            .await
            .unwrap();
        let result = service
            .exchange(Request::new(ChatLinkRequest {
                json: b"{}".to_vec(),
            }))
            .await;
        assert_eq!(result.err().unwrap().code(), tonic::Code::Unauthenticated);
    }

    #[tokio::test]
    async fn from_env_refuses_retired_node_workers_file() {
        let _guard = env_lock().lock().await;
        let _set = EnvGuard::set("IDENTITY_CHAT_WORKERS_FILE", "/etc/op-dbus/identity-chat-workers.json");
        let core = crate::BridgeCore::new(crate::Catalog::from_entries(Vec::new()).unwrap());
        let error = match ChatLinkService::from_env(BridgeService::new(core)).await {
            Ok(_) => panic!("Node worker config must fail closed"),
            Err(error) => error,
        };
        let message = format!("{error:#}");
        assert!(
            message.contains("IDENTITY_CHAT_WORKERS_FILE"),
            "{message}"
        );
        assert!(
            message.contains("retired") || message.contains("chat-route"),
            "{message}"
        );
    }

    #[tokio::test]
    async fn from_env_binds_without_workers_when_env_unset() {
        let _guard = env_lock().lock().await;
        let _clear = EnvGuard::clear("IDENTITY_CHAT_WORKERS_FILE");
        let core = crate::BridgeCore::new(crate::Catalog::from_entries(Vec::new()).unwrap());
        ChatLinkService::from_env(BridgeService::new(core))
            .await
            .expect("unset workers file must allow bind");
    }

    #[test]
    fn source_never_spawns_node_workers() {
        let source = production_source();
        assert!(
            !source.contains("Command::new("),
            "ChatLink must not spawn Node workers"
        );
        assert!(
            !source.contains("identity-chat-worker/"),
            "ChatLink must not speak the Node worker NDJSON handshake"
        );
        assert!(
            !source.contains("NODE_ENV"),
            "ChatLink must not prepare a Node process environment"
        );
        assert!(
            source.contains("chat-route --process-pending-turn"),
            "retirement message must name the Rust chat-route path"
        );
    }
}
