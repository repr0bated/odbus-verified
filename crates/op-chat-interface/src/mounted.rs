//! Container-side access to the base's canonical, identity-bound FUSE client.
//! Every invocation writes once and reads the receipt from the same descriptor.
//! No socket, credential, subprocess, alternate mount, or automatic replay.
use std::{collections::BTreeSet, io, path::Path, sync::Arc, time::Duration};
use _3tched_fs::{
    mounted::{IdentityMode, MountedDiagnostic, MountedNamespace},
    namespace::encode_component,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use crate::{errors::{ErrorKind, TypedError}, guard::SecretGuard};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundIdentity {
    pub principal_id: String,
    pub session_id: String,
    pub genesis: String,
}

pub struct MountedBackend {
    namespace: Arc<MountedNamespace>,
    identity: BoundIdentity,
    guard: Arc<SecretGuard>,
}

impl MountedBackend {
    pub fn open(path: &Path, guard: Arc<SecretGuard>) -> Result<Self, TypedError> {
        // GuestKernel is the kernel-attributed container path. Host-session and
        // credential mounts cannot stand in for a container's own identity.
        let namespace = MountedNamespace::open_for_identity_mode(path, IdentityMode::GuestKernel, None)
            .map_err(|error| {
                let detail = format_anyhow(&error);
                eprintln!(
                    "chat-route mount open failure: mount={} detail={detail}",
                    path.display()
                );
                TypedError::new(ErrorKind::MissingMount, "container 3tchedFS").with_detail(detail)
            })?;
        let receipt = invoke(&namespace, "identity_sled", "get_own_identity", json!({}), false)?;
        let result = &receipt["result"]["result"];
        let field = |value: &Value| value.as_str().filter(|text| !text.is_empty())
            .map(str::to_owned).ok_or_else(|| TypedError::new(ErrorKind::Denial, "mounted identity"));
        let identity = BoundIdentity {
            principal_id: field(&result["principal_id"])?,
            session_id: field(&result["identity"]["session_id"])?,
            genesis: field(&result["identity"]["genesis"])?,
        };
        Ok(Self { namespace: Arc::new(namespace), identity, guard })
    }

    pub fn identity(&self) -> &BoundIdentity { &self.identity }

    pub fn schema(&self, plugin: &str) -> Result<Value, TypedError> {
        let schema = self.namespace.schema(plugin)
            .map_err(|error| {
                TypedError::new(ErrorKind::Schema, format!("mounted plugin declaration: {plugin}"))
                    .with_detail(format_anyhow(&error))
            })?;
        serde_json::to_value(schema).map_err(|error| {
            TypedError::new(ErrorKind::Schema, format!("mounted schema: {plugin}"))
                .with_detail(error.to_string())
        })
    }

    pub fn state(&self, plugin: &str) -> Result<Value, TypedError> {
        self.namespace.state(plugin).map_err(|error| {
            let detail = format_anyhow(&error);
            eprintln!(
                "chat-route authoritative state read-back failure: plugin={plugin} detail={detail}"
            );
            TypedError::new(ErrorKind::UnknownOutcome, format!("authoritative state read-back: {plugin}"))
                .with_detail(detail)
        })
    }

    pub fn describe(&self) -> Result<Value, TypedError> {
        let identity = invoke(&self.namespace, "identity_sled", "get_own_identity", json!({}), false)?;
        let capabilities: BTreeSet<String> = serde_json::from_value(
            identity["result"]["result"]["held_capabilities"].clone())
            .map_err(|error| {
                TypedError::new(ErrorKind::Schema, "held capabilities").with_detail(error.to_string())
            })?;
        let mut description = self.namespace.describe(None)
            .map_err(|error| {
                TypedError::new(ErrorKind::Schema, "mounted operation declarations")
                    .with_detail(format_anyhow(&error))
            })?;
        let methods = description["methods"].as_array_mut()
            .ok_or_else(|| TypedError::new(ErrorKind::Schema, "mounted methods"))?;
        methods.retain(|method| method["declaration"]["required_capability"].as_str()
            .is_none_or(|capability| capabilities.contains(capability)));
        Ok(description)
    }

    /// Open the mount, bind identity, then probe `list_pending_turns` so operators
    /// can tell a FUSE/receipt failure from a responder-identity / pending-registry miss.
    pub async fn diagnose_receipt(path: &Path) -> Result<BoundIdentity, TypedError> {
        let backend = Self::open(path, Arc::new(SecretGuard::new()))?;
        eprintln!(
            "chat-route receipt diagnose ok: mount={} principal_id={} session_id={}",
            path.display(),
            backend.identity.principal_id,
            backend.identity.session_id
        );
        match backend.call("chat_response", "list_pending_turns", json!({}), false).await {
            Ok(receipt) => {
                let pending = &receipt["result"]["result"];
                let count = pending["pending_count"].as_u64().unwrap_or(0);
                let ids: Vec<&str> = pending["pending_turns"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|turn| turn["turn_id"].as_str())
                    .collect();
                eprintln!(
                    "chat-route receipt diagnose pending: principal_id={} pending_count={count} turn_ids={ids:?}",
                    backend.identity.principal_id
                );
            }
            Err(error) => {
                eprintln!(
                    "chat-route receipt diagnose pending failed: principal_id={} error={error}",
                    backend.identity.principal_id
                );
                return Err(error);
            }
        }
        Ok(backend.identity)
    }

    pub async fn call(&self, plugin: &str, method: &str, arguments: Value, confirmed: bool)
        -> Result<Value, TypedError>
    {
        let schema = self.namespace.schema(plugin)
            .map_err(|error| {
                TypedError::new(ErrorKind::Schema, format!("mounted plugin declaration: {plugin}"))
                    .with_detail(format_anyhow(&error))
            })?;
        let declaration = schema.methods.get(method)
            .ok_or_else(|| TypedError::new(ErrorKind::Denial, format!("operation not offered: {plugin}.{method}")))?;
        let capability = declaration.required_capability.clone();
        let bytes = serde_json::to_vec(&arguments)
            .map_err(|error| {
                TypedError::new(ErrorKind::Validation, format!("operation arguments: {plugin}.{method}"))
                    .with_detail(error.to_string())
            })?;
        let namespace = self.namespace.clone();
        let expected = self.identity.clone();
        if !self.guard.check_item(&bytes).is_clean() {
            return Err(TypedError::new(ErrorKind::Denial, "credential-bearing operation arguments"));
        }
        let plugin = plugin.to_owned();
        let method = method.to_owned();
        let labeled = format!("{plugin}.{method}");
        let task_plugin = plugin.clone();
        let task_method = method.clone();
        let task = tokio::task::spawn_blocking(move || {
            let identity = invoke(&namespace, "identity_sled", "get_own_identity", json!({}), false)?;
            let actual = &identity["result"]["result"];
            if actual["principal_id"] != expected.principal_id
                || actual["identity"]["session_id"] != expected.session_id
                || actual["identity"]["genesis"] != expected.genesis {
                return Err(TypedError::new(ErrorKind::Denial, "mounted identity changed"));
            }
            if let Some(capability) = capability.as_deref() {
                let current = actual["held_capabilities"].as_array()
                    .ok_or_else(|| TypedError::new(ErrorKind::Schema, "held capabilities"))?;
                if !current.iter().any(|held| held.as_str() == Some(capability)) {
                    return Err(TypedError::new(
                        ErrorKind::Denial,
                        format!("operation capability: {task_plugin}.{task_method} needs {capability}"),
                    ));
                }
            }
            invoke(&namespace, &task_plugin, &task_method, arguments, confirmed)
        });
        // A timed-out kernel operation may still finish. Never cancel/replay its
        // write and never emit a completed status without its actual receipt.
        tokio::time::timeout(Duration::from_secs(60), task).await
            .map_err(|_| {
                eprintln!("chat-route mounted operation deadline: plugin={plugin} method={method}");
                TypedError::new(ErrorKind::UnknownOutcome, format!("mounted operation deadline: {labeled}"))
            })?
            .map_err(|error| {
                eprintln!("chat-route mounted operation task: plugin={plugin} method={method} detail={error}");
                TypedError::new(ErrorKind::UnknownOutcome, format!("mounted operation task: {labeled}"))
                    .with_detail(error.to_string())
            })?
    }

    pub fn guard(&self) -> &SecretGuard { &self.guard }
}

fn call_path(plugin: &str, method: &str) -> String {
    format!(
        "plugins/{}/operations/{}/call",
        encode_component(plugin),
        encode_component(method)
    )
}

fn invoke(namespace: &MountedNamespace, plugin: &str, method: &str, arguments: Value, confirmed: bool)
    -> Result<Value, TypedError>
{
    let path = call_path(plugin, method);
    namespace.invoke(&path, arguments, confirmed)
        .map_err(|error| map_invoke_error(plugin, method, &path, error))
}

fn format_anyhow(error: &anyhow::Error) -> String {
    let mut parts = Vec::new();
    for (index, cause) in error.chain().enumerate() {
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            parts.push(format!("[{index}] io::{:?}: {io}", io.kind()));
        } else {
            parts.push(format!("[{index}] {cause}"));
        }
    }
    if parts.is_empty() {
        error.to_string()
    } else {
        parts.join("; ")
    }
}

/// The bridge proved the call was refused before it ran. For the pending-turn
/// methods this means the turn is no longer pending (answered, expired after
/// 15 minutes, or dropped by a bridge restart), so retrying cannot succeed.
const BEFORE_EFFECT_NEXT_STEP: &str = "The bridge refused this call before it ran; nothing changed. For a pending turn this means it is no longer pending (answered, expired or lost in a bridge restart). Do not retry it; send a new message.";

/// Preserve typed kinds while attaching plugin/method/path and the FUSE/IO cause.
fn map_invoke_error(plugin: &str, method: &str, path: &str, error: anyhow::Error) -> TypedError {
    let failing_item = format!("mounted operation receipt: {plugin}.{method}");
    if let Some(diagnostic) = error.downcast_ref::<MountedDiagnostic>() {
        let stage = diagnostic.0["stage"].as_str().unwrap_or("unknown");
        let message = diagnostic.0["error"].as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| diagnostic.0.to_string());
        let before_effect = message.contains("method_failed_before_effect");
        let kind = match stage {
            "authorization" | "admission" | "disclosure" => ErrorKind::Denial,
            _ if before_effect => ErrorKind::Validation,
            _ => ErrorKind::UnknownOutcome,
        };
        let detail = format!("path={path}; stage={stage}; fuse_diagnostic={message}");
        eprintln!(
            "chat-route mounted receipt failure: plugin={plugin} method={method} path={path} stage={stage} error={message}"
        );
        let mut typed = TypedError::new(kind, failing_item).with_detail(detail);
        if before_effect {
            typed.next_step = BEFORE_EFFECT_NEXT_STEP.to_string();
        }
        return typed;
    }

    let detail = format!("path={path}; {}", format_anyhow(&error));
    let kind = classify_invoke_detail(&detail);
    eprintln!(
        "chat-route mounted receipt failure: plugin={plugin} method={method} path={path} detail={detail}"
    );
    TypedError::new(kind, failing_item).with_detail(detail)
}

fn classify_invoke_detail(detail: &str) -> ErrorKind {
    if detail.contains("operation requires --confirm-side-effects") {
        ErrorKind::Denial
    } else if detail.contains("sealed argument schema")
        || detail.contains("arguments exceed")
        || detail.contains("missing_result_contract")
    {
        ErrorKind::Validation
    } else if detail.contains("absent from mounted")
        || detail.contains("absent from pinned")
        || detail.contains("declaration changed")
        || detail.contains("argument schema changed")
    {
        ErrorKind::Schema
    } else if detail.contains("io::NotFound")
        || detail.contains("io::PermissionDenied")
        || detail.contains("open mounted")
    {
        ErrorKind::Transport
    } else {
        ErrorKind::UnknownOutcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn map_invoke_error_surfaces_fuse_diagnostic_stage_and_path() {
        let diagnostic = MountedDiagnostic(json!({
            "plugin": "chat_response",
            "method": "get_pending_turn",
            "stage": "authorization",
            "error": "missing chat_response.respond for guest",
            "operation_id": null,
        }));
        let error = map_invoke_error(
            "chat_response",
            "get_pending_turn",
            "plugins/chat_response/operations/get_pending_turn/call",
            anyhow::Error::new(diagnostic),
        );
        assert_eq!(error.kind, ErrorKind::Denial);
        assert_eq!(
            error.failing_item,
            "mounted operation receipt: chat_response.get_pending_turn"
        );
        let detail = error.detail.expect("detail");
        assert!(detail.contains("path=plugins/chat_response/operations/get_pending_turn/call"));
        assert!(detail.contains("stage=authorization"));
        assert!(detail.contains("missing chat_response.respond for guest"));
    }

    #[test]
    fn map_invoke_error_treats_before_effect_refusal_as_terminal() {
        let diagnostic = MountedDiagnostic(json!({
            "plugin": "chat_response",
            "method": "get_pending_turn",
            "stage": "call",
            "error": "org.freedesktop.DBus.Error.NotSupported: method_failed_before_effect; operation_id=00000000-0000-0000-0000-000000000000",
            "operation_id": null,
        }));
        let error = map_invoke_error(
            "chat_response",
            "get_pending_turn",
            "plugins/chat_response/operations/get_pending_turn/call",
            anyhow::Error::new(diagnostic),
        );
        assert_eq!(error.kind, ErrorKind::Validation);
        assert_eq!(error.next_step, BEFORE_EFFECT_NEXT_STEP);
        assert!(error.detail.expect("detail").contains("stage=call"));
    }

    #[test]
    fn map_invoke_error_surfaces_io_kind_for_empty_receipt_chain() {
        let io = io::Error::new(io::ErrorKind::UnexpectedEof, "read operation receipt");
        let error = map_invoke_error(
            "identity_sled",
            "get_own_identity",
            "plugins/identity_sled/operations/get_own_identity/call",
            anyhow!(io).context("missing or malformed terminal operation receipt"),
        );
        assert_eq!(error.kind, ErrorKind::UnknownOutcome);
        assert_eq!(
            error.failing_item,
            "mounted operation receipt: identity_sled.get_own_identity"
        );
        let detail = error.detail.expect("detail");
        assert!(detail.contains("path=plugins/identity_sled/operations/get_own_identity/call"));
        assert!(detail.contains("io::UnexpectedEof"));
        assert!(detail.contains("missing or malformed terminal operation receipt"));
    }

    #[test]
    fn call_path_matches_mounted_namespace_contract() {
        assert_eq!(
            call_path("chat_response", "get_pending_turn"),
            "plugins/chat_response/operations/get_pending_turn/call"
        );
    }
}
