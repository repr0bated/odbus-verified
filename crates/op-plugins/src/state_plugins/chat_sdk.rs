//! `chat_sdk`: the Chat SDK as an identity-run binary (`chat-sdk`, built in the
//! Kiroween repository's `sdk/`).
//!
//! As with threetched, the binary reports its commands (`--surface`), generated
//! at its build from the Chat SDK's own TypeScript declarations. `opblob
//! seal-shm` captures them; each command is a method. The bridge runs a command
//! inside the caller's own container, which is the identity.
//!
//! `Turn` is the bridge's own method: one chat turn through the ZeroClaw
//! gateway's `/ws/chat` (`op-grpc-bridge` `gateway_chat`).

use op_state_store::{MethodDecl, SideEffect};

use super::project::ChatMode;
use super::sdk_cli::{CaptureSlot, Commands, SdkCliKind, SdkCliPlugin};

pub const PLUGIN_NAME: &str = "chat_sdk";

/// One user message to the caller's own ZeroClaw agent.
pub const TURN_METHOD: &str = "Turn";
pub const TURN_CAPABILITY: &str = "cap.software.chat-sdk.turn@v1";
pub const TURN_SUBID: &str = "obs.service.chat-sdk.turn@v1";

/// `Turn` input. Only the new message is sent; the chat's ZeroClaw session
/// holds the conversation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TurnInput {
    /// The chat's id, a hyphenated UUID. With the caller's identity it selects
    /// the chat's ZeroClaw session.
    #[schemars(length(min = 36, max = 36))]
    pub chat_id: String,
    /// The selected chat mode. With the caller's identity it selects the agent.
    pub mode: ChatMode,
    /// The new user message.
    #[schemars(length(min = 1, max = 65536))]
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    Complete,
    Aborted,
    Refused,
    Error,
}

/// `Turn` output, the turn's receipt result.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TurnOutput {
    /// `complete`: the answer. `aborted`: the answer so far. `error` or
    /// `refused`: a fixed, user-safe reason.
    pub text: String,
    /// The model that answered; empty when none did.
    pub model: String,
    /// The provider profile that answered; empty when none did.
    pub provider: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Tool calls the agent made in this turn.
    pub tool_calls: u32,
    pub status: TurnStatus,
}

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "CHAT_SDK_BIN",
    installed: "/usr/local/libexec/op-dbus/sdk/chat-sdk",
    commands: Commands::Discovered,
    subsidiary: true,
    bridge_methods,
};

/// The turn's effect is provider egress through ZeroClaw. The sealed side
/// effects are only read and mutation, so it is `Read` like the binary's own
/// commands: it changes no plugin state, and its receipt is its record.
fn bridge_methods() -> Vec<MethodDecl> {
    vec![super::plugin_scaffold_helpers::method_decl_from_schemars_with_output::<TurnInput, TurnOutput>(
        TURN_METHOD,
        SideEffect::Read,
        false,
        TURN_CAPABILITY,
        TURN_SUBID,
    )]
}

static CAPTURED: CaptureSlot = CaptureSlot::new();

pub fn prepare_schema_capture() -> std::result::Result<(), super::sdk_cli::PrepareError> {
    CAPTURED.prepare(&KIND)
}

/// Build-script only. Does not run the binary and does not read the live catalog.
pub fn prepare_build_contract() {
    CAPTURED.prepare_build_contract(&KIND);
}

inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| {
        std::sync::Arc::new(SdkCliPlugin {
            kind: &KIND,
            captured: &CAPTURED,
        })
    })
}
