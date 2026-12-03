//! `jev`: TypeSafe System One judgment through `tools/jev-cli`.
//!
//! Each method is one command of the installed `jev-cli` script (`tools/jev-cli/cli.mjs`). The
//! `ai_sdk` and `chat_sdk` arms call `dispatch` in-process to judge generated text; they
//! never `call_nested` into this method. Other callers use the D-Bus method.

use anyhow::Result;
use op_state_store::MethodDecl;
use serde_json::Value;

use super::sdk_cli::{CaptureSlot, Commands, SdkCliKind, SdkCliPlugin, SdkCliState, command};

pub const PLUGIN_NAME: &str = "jev";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "JEV_CLI_BIN",
    installed: "/usr/local/libexec/op-dbus/sdk/jev-cli.mjs",
    commands: Commands::Declared(methods),
};

/// One question. `type` names the question kind (`noul` here).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct JudgeQuestion {
    #[serde(rename = "type")]
    #[schemars(length(min = 1))]
    pub kind: String,
    #[schemars(length(min = 1))]
    pub instructions: String,
    #[serde(flatten)]
    pub fields: serde_json::Map<String, Value>,
}

/// The state to judge and the questions asked about it, all in one call.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JudgeInput {
    pub state: serde_json::Map<String, Value>,
    pub questions: std::collections::BTreeMap<String, JudgeQuestion>,
}

/// One answer per question id.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JudgeOutput {
    #[schemars(length(min = 1))]
    pub model: String,
    pub answers: serde_json::Map<String, Value>,
}

fn methods() -> Vec<MethodDecl> {
    vec![command::<JudgeInput, JudgeOutput>(PLUGIN_NAME, "judge")]
}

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
    let judgment = super::sdk_cli::dispatch(method, value, source, &KIND).await?;
    anyhow::ensure!(
        judgment.get("model").and_then(Value::as_str).is_some_and(|model| !model.is_empty())
            && judgment.get("answers").is_some_and(Value::is_object),
        "jev {method} output is missing model or answers"
    );
    Ok(judgment)
}

inventory::submit! {
    crate::default_registry::PluginReg::new(PLUGIN_NAME, |_ctx| {
        std::sync::Arc::new(SdkCliPlugin {
            kind: &KIND,
            captured: &CAPTURED,
        })
    })
}
