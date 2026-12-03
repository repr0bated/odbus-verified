//! `chat_sdk.chat`: pinned `tools/chat-sdk-cli` Node process.

use anyhow::Result;
use serde_json::Value;

use super::sdk_cli::{CaptureSlot, SdkCliKind, SdkCliPlugin, SdkCliState, StdoutShape};

pub const PLUGIN_NAME: &str = "chat_sdk";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "CHAT_SDK_CLI_BIN",
    fallback_relative: "tools/chat-sdk-cli/dist/index.mjs",
    schema_json: include_str!("../../../../tools/chat-sdk-cli/schema.json"),
    chat_subid: super::oscal_subid_registry::CHAT_SDK_CHAT_SUBID,
    method: "chat",
    stdout: StdoutShape::ChunkArray,
};

static CAPTURED: CaptureSlot = CaptureSlot::new();

pub fn prepare_schema_capture() -> std::result::Result<(), super::sdk_cli::PrepareError> {
    CAPTURED.prepare(&KIND)
}

/// `opblob` calls this from `seal-shm` and `seal-plugins` until Golden stages
/// Node and the bundle. Not a capture.
pub fn omit_from_seal() {
    CAPTURED.omit_until_staged(&KIND);
}

/// Build-script only. Does not execute Node and does not read the live catalog.
pub fn prepare_build_contract() -> Result<()> {
    CAPTURED.prepare_build_contract(&KIND)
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
