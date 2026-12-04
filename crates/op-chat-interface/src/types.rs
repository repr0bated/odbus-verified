//! Shared types for the identity chat interface (spec task 2.2).
//! Rust adaptation of the design's TypeScript data models: branded string
//! types become newtypes, string unions become enums.

use serde::{Deserialize, Serialize};

macro_rules! branded {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);
        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

branded!(PrincipalId);
branded!(ChatSessionId);
// Identifies one tool by its plugin method (`plugin/method`).
// A tool IS a plug-in: this is a plugin identifier, not a registry
// key. There is no tool registry and no registry pattern (owner,
// 2026-11-09); `RegistryEntry`/`RegistrySnapshot` were removed with
// the Tool_Registry retirement. When tools are needed, each is a
// one-file plugin (one .rs + one schema JSON).
branded!(ToolKey);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    AwaitingConfirmation,
    Pending,
    Unknown,
    Unconfirmed,
    Completed,
    Rejected,
    Denied,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PendingToolCall {
    pub tool_call_id: String,
    pub tool_key: ToolKey,
    pub plugin_id: String,
    pub method: String,
    pub status: ToolCallStatus,
    pub arguments: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_bytes: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    pub held_at_unix: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CredentialClass {
    #[serde(rename = "sid1")]
    Sid1,
    #[serde(rename = "oia1")]
    Oia1,
    #[serde(rename = "provider-credential")]
    ProviderCredential,
    #[serde(rename = "identity-key")]
    IdentityKey,
    #[serde(rename = "w3-key")]
    W3Key,
    #[serde(rename = "declared-secret-field")]
    DeclaredSecretField,
}
