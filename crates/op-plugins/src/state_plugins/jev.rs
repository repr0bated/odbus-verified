//! `jev.judge`: pinned `tools/jev-cli` Node process.
//!
//! One D-Bus method. The script posts to the TypeSafe System One API.
//! `ai_sdk.chat` and `chat_sdk.chat` call `dispatch` in-process after chunks
//! exist. They must not `call_nested` into this method. Other callers use the
//! D-Bus method.

use anyhow::Result;
use serde_json::Value;

use super::sdk_cli::{CaptureSlot, SdkCliKind, SdkCliPlugin, SdkCliState, StdoutShape};

pub const PLUGIN_NAME: &str = "jev";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "JEV_CLI_BIN",
    fallback_relative: "tools/jev-cli/index.mjs",
    schema_json: include_str!("../../../../tools/jev-cli/schema.json"),
    chat_subid: super::oscal_subid_registry::JEV_JUDGE_SUBID,
    method: "judge",
    stdout: StdoutShape::JsonObject,
};

static CAPTURED: CaptureSlot = CaptureSlot::new();

pub fn prepare_schema_capture() -> std::result::Result<(), super::sdk_cli::PrepareError> {
    CAPTURED.prepare(&KIND)
}

/// `opblob` calls this from `seal-shm` and `seal-plugins` until Golden stages
/// Node. Not a capture. The script is committed; it has no bundle.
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
