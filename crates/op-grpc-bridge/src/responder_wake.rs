//! Queue a turn identifier for the designated container's FUSE responder.
//! The datagram carries no message, selection or identity credential.

use serde::{Deserialize, Serialize};

/// A responder wake notification: tells the designated responder that a
/// request awaits their response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ResponderWake {
    /// The request ID the responder should claim.
    pub request_id: String,
    /// Owner key of the requester (for routing the response back).
    pub owner_key: String,
    /// Principal ID of the requester (for response scope).
    pub owner_principal_id: String,
    /// Conversation ID (for chat turns).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
}

/// Notify the provisioned responder after the human turn is committed.
pub(crate) async fn publish_responder_wake(
    wake: ResponderWake,
    responder_principal_id: &str,
) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    let principal = std::env::var("OP_CONTROL_PLANE_CHATBOT_PRINCIPAL_ID")
        .context("designated responder is not configured")?;
    ensure!(
        responder_principal_id == principal,
        "responder is not the provisioned service identity"
    );
    let turn = uuid::Uuid::parse_str(&wake.request_id)?;
    ensure!(turn.to_string() == wake.request_id, "invalid responder turn identifier");

    let socket = tokio::net::UnixDatagram::unbound()?;
    let bytes = wake.request_id.as_bytes();
    let sent = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        socket.send_to(bytes, "/run/opdbus/lungs/chat-responder.sock"),
    )
    .await
    .context("responder queue deadline")?
    .context("container responder queue is unavailable")?;
    ensure!(sent == bytes.len(), "responder queue accepted a partial identifier");
    tracing::info!(
        target: "op_grpc_bridge::responder_wake",
        turn_id = %wake.request_id,
        conversation_id = ?wake.conversation_id,
        responder_principal_id = %responder_principal_id,
        "Rust-only chat turn queued for chat-route --process-pending-turn"
    );
    Ok(())
}

/// Build a ResponderWake for a chat turn.
pub(crate) fn chat_turn_wake(
    turn: &crate::chat_response_turns::PendingTurn,
    _message_preview: Option<&str>,
) -> ResponderWake {
    ResponderWake {
        request_id: turn.turn_id().to_string(),
        owner_key: {
            use sha2::{Digest, Sha256};
            format!("{:x}", Sha256::digest(turn.owner.principal_id.as_bytes()))
        },
        owner_principal_id: turn.owner.principal_id.clone(),
        conversation_id: Some(turn.conversation_id().to_string()),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responder_wake_serializes() {
        let wake = ResponderWake {
            request_id: "turn-123".into(),
            owner_key: "ab".repeat(32),
            owner_principal_id: "human-principal".into(),
            conversation_id: Some("conv-456".into()),
        };
        let json = serde_json::to_string(&wake).unwrap();
        assert!(json.contains("turn-123"));
        assert!(json.contains("conv-456"));

        // Without optional fields
        let wake_minimal = ResponderWake {
            request_id: "req-789".into(),
            owner_key: "cd".repeat(32),
            owner_principal_id: "other-principal".into(),
            conversation_id: None,
        };
        let json_minimal = serde_json::to_string(&wake_minimal).unwrap();
        assert!(!json_minimal.contains("conversation_id"));
        assert!(!json_minimal.contains("preview"));
    }

    /// Turns must wake the Rust chat-route socket path, never ChatLink Node workers.
    #[test]
    fn turn_wake_path_is_rust_chat_route_only() {
        let conversations = include_str!("runtime_chat_conversations.rs");
        let chat_link = include_str!("chat_link.rs")
            .split("#[cfg(test)]")
            .next()
            .expect("chat_link.rs keeps production code above the test module");
        assert!(
            conversations.contains("publish_responder_wake("),
            "submit_turn must publish the Rust responder wake"
        );
        assert!(
            conversations.contains("current_exact_selection()"),
            "submit_turn must pin the exact native selection for chat-route"
        );
        assert!(
            !chat_link.contains("Command::new("),
            "ChatLink must not spawn Node workers for turns"
        );
        assert!(
            !chat_link.contains("IDENTITY_CHAT_WORKERS_FILE")
                || chat_link.contains("retired"),
            "workers file must only appear as a retired/fail-closed guard"
        );
        let wake_source = include_str!("responder_wake.rs")
            .split("#[cfg(test)]")
            .next()
            .expect("responder_wake.rs keeps production code above the test module");
        assert!(
            wake_source.contains("/run/opdbus/lungs/chat-responder.sock"),
            "wake must target the chat-responder socket that runs chat-route"
        );
        assert!(
            wake_source.contains("chat-route --process-pending-turn"),
            "wake log must name the Rust chat-route process path"
        );
    }
}
