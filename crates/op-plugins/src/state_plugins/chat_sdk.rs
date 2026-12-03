//! `chat_sdk.chat`: pinned `tools/chat-sdk-cli` Node process.

use anyhow::Result;
use serde_json::Value;

use super::sdk_cli::{CaptureSlot, SdkCliKind, SdkCliPlugin, SdkCliState};

pub const PLUGIN_NAME: &str = "chat_sdk";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "CHAT_SDK_CLI_BIN",
    fallback_relative: "tools/chat-sdk-cli/dist/index.mjs",
};

static CAPTURED: CaptureSlot = CaptureSlot::new();

pub fn prepare_schema_capture() -> Result<()> {
    CAPTURED.prepare(&KIND)
}

pub async fn dispatch(method: &str, value: &Value, source: &SdkCliState) -> Result<Value> {
    super::sdk_cli::dispatch(method, value, source, KIND.env_var).await
}

inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| {
        std::sync::Arc::new(SdkCliPlugin {
            kind: &KIND,
            captured: &CAPTURED,
        })
    })
}
