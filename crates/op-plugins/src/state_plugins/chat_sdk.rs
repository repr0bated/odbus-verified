//! `chat_sdk`: the Chat SDK surface of the installed `chat-sdk-cli` binary (built from `tools/chat-sdk-cli`).
//!
//! As with threetched, the binary reports its commands (`--surface`), generated
//! at its build from the Chat SDK's own TypeScript declarations. `opblob seal-shm`
//! captures them; each command is a method, called on the binary directly.

use anyhow::Result;
use serde_json::Value;

use super::sdk_cli::{CaptureSlot, Commands, SdkCliKind, SdkCliPlugin, SdkCliState};

pub const PLUGIN_NAME: &str = "chat_sdk";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "CHAT_SDK_CLI_BIN",
    installed: "/usr/local/libexec/op-dbus/sdk/chat-sdk-cli.mjs",
    commands: Commands::Discovered,
};

static CAPTURED: CaptureSlot = CaptureSlot::new();

pub fn prepare_schema_capture() -> std::result::Result<(), super::sdk_cli::PrepareError> {
    CAPTURED.prepare(&KIND)
}

/// `opblob` calls this from `seal-shm` and `seal-plugins` until Golden stages
/// Node and the binary. Not a capture.
pub fn omit_from_seal() {
    CAPTURED.omit_until_staged(&KIND);
}

/// Build-script only. Does not execute Node and does not read the live catalog.
pub fn prepare_build_contract() {
    CAPTURED.prepare_build_contract(&KIND);
}

pub async fn dispatch(method: &str, value: &Value, source: &SdkCliState) -> Result<Value> {
    super::sdk_cli::dispatch(method, value, source, &KIND).await
}

inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| {
        std::sync::Arc::new(SdkCliPlugin {
            kind: &KIND,
            captured: &CAPTURED,
        })
    })
}
