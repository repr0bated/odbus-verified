//! `chat_sdk`: the Chat SDK as an identity-run binary (`chat-sdk`, built in the
//! Kiroween repository's `sdk/`).
//!
//! As with threetched, the binary reports its commands (`--surface`), generated
//! at its build from the Chat SDK's own TypeScript declarations. `opblob
//! seal-shm` captures them; each command is a method. The bridge runs a command
//! inside the caller's own container, which is the identity.

use op_state_store::MethodDecl;

use super::sdk_cli::{CaptureSlot, Commands, SdkCliKind, SdkCliPlugin};

pub const PLUGIN_NAME: &str = "chat_sdk";

static KIND: SdkCliKind = SdkCliKind {
    plugin_name: PLUGIN_NAME,
    env_var: "CHAT_SDK_BIN",
    installed: "/usr/local/libexec/op-dbus/sdk/chat-sdk",
    commands: Commands::Discovered,
    subsidiary: true,
    bridge_methods: Vec::<MethodDecl>::new,
};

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
