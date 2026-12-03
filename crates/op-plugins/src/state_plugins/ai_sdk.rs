//! `ai_sdk`: the AI SDK as an identity-run binary (`ai-sdk`, built in the
//! Kiroween repository's `sdk/`).
//!
//! As with threetched, the binary reports its commands (`--surface`), generated
//! at its build from the AI SDK's own TypeScript declarations. `opblob seal-shm`
//! captures them; each command is a method. The bridge runs a command inside the
//! caller's own container, which is the identity. A model the SDK is given as a
//! string is the identity's own native route: the binary stops with each model
//! request, and the bridge answers it in the same operation and runs the
//! command again with the replies.

use op_agents::inference::{CompleteTextOutput, TextMessage};
use op_state_store::MethodDecl;

use super::sdk_cli::{CaptureSlot, Commands, SdkCliKind, SdkCliPlugin, command};

pub const PLUGIN_NAME: &str = "ai_sdk";

/// Sealed bridge method from the earlier mount-callback design. Model requests
/// are now answered inside SDK commands, and the bridge refuses direct calls.
pub const MODEL_METHOD: &str = "complete_text";

/// `complete_text` input: the running parent command's token, which the bridge
/// hands the binary as `OPDBUS_SDK_PARENT`, plus the text turns. Outside a
/// running `ai_sdk` command of the same identity the call is refused.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelCallInput {
    #[schemars(length(min = 1, max = 64))]
    pub parent: String,
    #[schemars(length(min = 1, max = 128))]
    pub messages: Vec<TextMessage>,
    #[schemars(range(min = 1, max = 32768))]
    pub max_output_tokens: u32,
}

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "AI_SDK_BIN",
    installed: "/usr/local/libexec/op-dbus/sdk/ai-sdk",
    commands: Commands::Discovered,
    subsidiary: true,
    bridge_methods,
};

fn bridge_methods() -> Vec<MethodDecl> {
    vec![command::<ModelCallInput, CompleteTextOutput>(PLUGIN_NAME, MODEL_METHOD)]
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
