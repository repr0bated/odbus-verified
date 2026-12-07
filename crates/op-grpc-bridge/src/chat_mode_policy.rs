//! One chat-mode rule shared by both mode resolvers (Runtime
//! `runtime_workspace_project.rs` and MutationEngine `project_dispatch.rs`),
//! the exchange point and the tracker -> sled boundary
//! (owner, 2026-11-22; `.kiro/specs/identity-chat-interface` Requirement 34,
//! task 27.1/27.2).
//!
//! * A subsidiary identity exposes Admin (its ControlPlane), Accountability,
//!   Notebook and UiRender (owner, 2026-12-01). Personal and host control
//!   plane are left out: its ControlPlane is guest root, container-scoped
//!   administration combined with personal memory (root for this container,
//!   never host-wide). Default is
//!   ControlPlane when it holds `chat.control_plane`, otherwise UiRender; it
//!   never falls back to an unconfigured Accountability surface or to host
//!   admin. A missing or inadmissible mode never escalates to system-wide
//!   admin. Conversation recording in ControlPlane follows `ctl_plane_chatbot`.
//! * Project is offered to no one until projects are implemented (owner,
//!   2026-12-01); the resolvers keep its code path for when it returns.
//! * The configured control-plane chatbot defaults to ControlPlane.
//! * Every other identity keeps the documented default, Personal.
//! * Personal content never reaches the sled ledger (and so never the
//!   end-of-session vectors): personal-mode calls, chat turns in Personal
//!   mode, writes into `session/<sid>/personal[/...]` and soul writes are
//!   excluded.

use anyhow::{Context, Result, ensure};
use op_plugins::state_plugins::project::{
    ChatAuthorityScope, ChatContextSelection, ChatMode, ResolvedChatContext,
};
use serde_json::Value;
use std::collections::BTreeSet;

pub(crate) const CONTROL_PLANE_GRANT: &str = "chat.control_plane";
pub(crate) const CONTROL_PLANE_RECORDING_PLUGIN: &str = "ctl_plane_chatbot";

/// Capabilities a container-scoped ControlPlane may ever hold. Host-wide
/// admin grants are not in this list and cannot be added later.
pub(crate) const CONTAINER_ADMIN_CAPABILITIES: &[&str] = &[
    "chat.context",
    "cognitive.read",
    "cognitive.memory.write",
    "workflows.read",
    "workflows.execute",
];

/// Every mode, in the order the exchange point lists them.
pub(crate) const ALL_MODES: [ChatMode; 6] = [
    ChatMode::Personal,
    ChatMode::Project,
    ChatMode::ControlPlane,
    ChatMode::Accountability,
    ChatMode::NotebookLm,
    ChatMode::UiRender,
];

/// What the asking session is, as far as mode admission is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionKind {
    /// A human or ordinary identity container.
    Identity,
    /// A container whose native config names a parent principal.
    Subsidiary,
    /// The configured singleton control-plane chatbot.
    ControlPlaneChatbot,
}

/// Classify from the sled record's stored native instance and wireguard key.
/// `instance_json` is the committed `IncusInstance` binding.
pub(crate) fn classify(instance_json: Option<&str>, wireguard_pubkey: Option<&str>) -> SessionKind {
    if let (Some(key), Some(configured)) = (
        wireguard_pubkey,
        crate::identity_binding::configured_chatbot_key(),
    ) && key == configured
    {
        return SessionKind::ControlPlaneChatbot;
    }
    let parent = instance_json
        .and_then(|json| serde_json::from_str::<Value>(json).ok())
        .and_then(|instance| {
            instance["config"]["user.opdbus.parent_principal_id"]
                .as_str()
                .map(str::to_owned)
        });
    if parent.is_some_and(|parent| !parent.trim().is_empty()) {
        SessionKind::Subsidiary
    } else {
        SessionKind::Identity
    }
}

/// Kind and native instance name of `session`, from its committed sled record
/// in the durable identity owner. No record: an ordinary identity.
pub(crate) fn session_identity(
    store: &op_cozo_store::CozoGraphShuttle,
    session: &str,
) -> anyhow::Result<(SessionKind, Option<String>)> {
    Ok(match store.get_identity_sled(session)? {
        None => (SessionKind::Identity, None),
        Some(record) => {
            let name = serde_json::from_str::<Value>(&record.instance_json)
                .ok()
                .and_then(|instance| instance["name"].as_str().map(str::to_owned));
            (
                classify(Some(&record.instance_json), Some(&record.wireguard_pubkey)),
                name,
            )
        }
    })
}

/// Mode-level admission. Per-mode grant/ACL checks stay in the resolvers;
/// this only removes what a kind of session may never select.
pub(crate) fn admissible(mode: ChatMode, grants: &BTreeSet<String>, kind: SessionKind) -> bool {
    if kind == SessionKind::Subsidiary {
        return match mode {
            ChatMode::ControlPlane => grants.contains(CONTROL_PLANE_GRANT),
            ChatMode::Accountability | ChatMode::NotebookLm | ChatMode::UiRender => true,
            ChatMode::Personal | ChatMode::Project => false,
        };
    }
    match mode {
        ChatMode::Personal => true,
        ChatMode::ControlPlane => grants.contains(CONTROL_PLANE_GRANT),
        // Projects are not implemented yet (owner, 2026-12-01).
        ChatMode::Project => false,
        ChatMode::Accountability | ChatMode::NotebookLm | ChatMode::UiRender => true,
    }
}

/// The modes the exchange point may offer this session (same rule).
pub(crate) fn allowed_modes(grants: &BTreeSet<String>, kind: SessionKind) -> Vec<ChatMode> {
    ALL_MODES
        .into_iter()
        .filter(|mode| admissible(*mode, grants, kind))
        .collect()
}

/// Mode used when the session has stored no selection.
pub(crate) fn default_mode(grants: &BTreeSet<String>, kind: SessionKind) -> ChatMode {
    match kind {
        SessionKind::Identity => ChatMode::Personal,
        SessionKind::Subsidiary | SessionKind::ControlPlaneChatbot
            if grants.contains(CONTROL_PLANE_GRANT) =>
        {
            ChatMode::ControlPlane
        }
        SessionKind::Subsidiary => ChatMode::UiRender,
        // The chatbot without the grant has no control plane; fall back to the
        // documented default rather than inventing a mode.
        SessionKind::ControlPlaneChatbot => ChatMode::Personal,
    }
}

/// The effective mode for ledger routing when grants are not at hand: only
/// "is it Personal" matters there, and every non-Identity default is
/// non-personal except the chatbot without its grant (treated as personal,
/// fail closed).
pub(crate) fn effective_mode_is_personal(stored: Option<ChatMode>, kind: SessionKind) -> bool {
    match stored {
        Some(mode) => mode == ChatMode::Personal,
        None => kind == SessionKind::Identity,
    }
}

pub(crate) fn recording_plugin(mode: ChatMode) -> Option<&'static str> {
    match mode {
        ChatMode::ControlPlane => Some(CONTROL_PLANE_RECORDING_PLUGIN),
        _ => None,
    }
}

pub(crate) fn container_admin_capabilities(grants: &BTreeSet<String>) -> BTreeSet<String> {
    grants
        .iter()
        .filter(|capability| CONTAINER_ADMIN_CAPABILITIES.contains(&capability.as_str()))
        .cloned()
        .collect()
}

/// Subsidiary ControlPlane is container-scoped admin combined with personal
/// memory. Every other ControlPlane stays host/identity-scoped.
pub(crate) fn is_container_control_plane(mode: ChatMode, kind: SessionKind) -> bool {
    mode == ChatMode::ControlPlane && kind == SessionKind::Subsidiary
}

/// Fill pick-time binding fields on a context that already has mode, memory
/// and the candidate capability set.
pub(crate) fn bind_at_pick(
    mut context: ResolvedChatContext,
    grants: &BTreeSet<String>,
    kind: SessionKind,
    principal_id: &str,
) -> ResolvedChatContext {
    context.principal_id = principal_id.to_owned();
    context.recording_plugin = recording_plugin(context.mode).map(str::to_owned);
    if is_container_control_plane(context.mode, kind) {
        context.authority_scope = ChatAuthorityScope::Container;
        context.personal_memory_namespace =
            Some(format!("session/{}/personal", context.session_id));
        context.effective_capabilities = container_admin_capabilities(grants);
    } else {
        context.authority_scope = ChatAuthorityScope::Identity;
        context.personal_memory_namespace = None;
    }
    context
}

/// A stored pick-time snapshot may be reused only if it is still admitted and
/// a subsidiary ControlPlane stays container-scoped (never a host-admin bind).
pub(crate) fn bound_still_valid(
    bound: &ResolvedChatContext,
    grants: &BTreeSet<String>,
    kind: SessionKind,
) -> bool {
    if !admissible(bound.mode, grants, kind) {
        return false;
    }
    if is_container_control_plane(bound.mode, kind) {
        return bound.authority_scope == ChatAuthorityScope::Container;
    }
    true
}

/// Intersect a pick-time capability set with current grants. Capabilities may
/// shrink after revocation; they never expand, and a container bind cannot
/// grow into host-wide admin.
pub(crate) fn tighten_bound_capabilities(
    mut bound: ResolvedChatContext,
    grants: &BTreeSet<String>,
) -> ResolvedChatContext {
    let allowlist = if bound.authority_scope == ChatAuthorityScope::Container {
        container_admin_capabilities(grants)
    } else {
        grants.clone()
    };
    bound.effective_capabilities = bound
        .effective_capabilities
        .intersection(&allowlist)
        .cloned()
        .collect();
    bound
}

/// If the stored selection is missing or no longer admitted, use the kind's
/// safe default. This never invents host-wide ControlPlane for a session that
/// cannot admit it.
pub(crate) fn admitted_or_fallback(
    selection: ChatContextSelection,
    grants: &BTreeSet<String>,
    kind: SessionKind,
) -> ChatContextSelection {
    if admissible(selection.mode, grants, kind) {
        selection
    } else {
        ChatContextSelection {
            mode: default_mode(grants, kind),
            project_id: None,
            personal_namespace: None,
            bound: None,
        }
    }
}

pub(crate) fn mode_label(mode: ChatMode, kind: SessionKind) -> &'static str {
    match (mode, kind) {
        (ChatMode::Personal, _) => "Personal",
        (ChatMode::Project, _) => "Project",
        (ChatMode::ControlPlane, SessionKind::Subsidiary) => "Admin",
        (ChatMode::ControlPlane, _) => "Control plane",
        (ChatMode::Accountability, _) => "Accountability",
        (ChatMode::NotebookLm, _) => "Notebook",
        (ChatMode::UiRender, _) => "Render a view",
    }
}

fn names_personal(value: Option<&Value>, personal_root: &str) -> bool {
    value.and_then(Value::as_str).is_some_and(|namespace| {
        namespace == personal_root
            || namespace
                .strip_prefix(personal_root)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// Soul state is personal by definition (`op-cognitive` stores it under key
/// and tag `soul`; the assistant client uses namespace `assistant:soul`).
pub(crate) fn is_soul_write(method: &str, args: &Value) -> bool {
    method.contains("soul")
        || args["key"].as_str() == Some("soul")
        || args["namespace"].as_str() == Some("assistant:soul")
        || args["tags"]
            .as_array()
            .is_some_and(|tags| tags.iter().any(|tag| tag.as_str() == Some("soul")))
}

/// Conversation id written into a ControlPlane episode. Identity and the
/// host chatbot keep the raw id and cannot write a subsidiary prefix;
/// a subsidiary records only under its own `<name>::ctrlplane-chat` prefix.
/// Scope (principal+session) further separates host and container history.
pub(crate) fn recorded_control_plane_conversation_id(
    kind: SessionKind,
    subsidiary_name: Option<&str>,
    conversation_id: &str,
) -> Result<String> {
    use op_plugins::state_plugins::ctl_plane_chatbot_methods::{
        owns_conversation, subsidiary_conversation_prefix,
    };
    match kind {
        SessionKind::Identity | SessionKind::ControlPlaneChatbot => {
            ensure!(
                owns_conversation(None, conversation_id),
                if kind == SessionKind::Identity {
                    "identity cannot write a subsidiary prefix"
                } else {
                    "chatbot cannot write a subsidiary prefix"
                }
            );
            Ok(conversation_id.to_owned())
        }
        SessionKind::Subsidiary => {
            let name = subsidiary_name.context("subsidiary native instance name absent")?;
            let id = format!(
                "{}::{}",
                subsidiary_conversation_prefix(&name)?,
                conversation_id
            );
            ensure!(
                owns_conversation(Some(&name), &id),
                "subsidiary conversation prefix not owned"
            );
            Ok(id)
        }
    }
}

/// Tools recorded on a ControlPlane episode: names plus redacted argument
/// and result summaries. Personal-namespace and soul writes are omitted.
pub(crate) fn recorded_control_plane_tools(evidence: &[Value], session_id: &str) -> Vec<String> {
    use op_plugins::state_plugins::ctl_plane_chatbot_methods::{MAX_TOOLS, recorded_tool_entry};
    let mut tools = Vec::new();
    for item in evidence {
        if tools.len() >= MAX_TOOLS {
            break;
        }
        let Some(plugin) = item.get("plugin").and_then(Value::as_str) else {
            continue;
        };
        let Some(method) = item.get("method").and_then(Value::as_str) else {
            continue;
        };
        if plugin.is_empty() || method.is_empty() {
            continue;
        }
        let arguments = item.get("arguments").cloned().unwrap_or(Value::Null);
        if excluded_from_sled(false, session_id, method, &arguments) {
            continue;
        }
        let result = item.get("result").cloned().unwrap_or(Value::Null);
        tools.push(recorded_tool_entry(plugin, method, &arguments, &result));
    }
    tools
}

/// True when this committed call must not be appended to the sled ledger.
pub(crate) fn excluded_from_sled(
    personal_mode: bool,
    session: &str,
    method: &str,
    args: &Value,
) -> bool {
    if personal_mode {
        return true;
    }
    let personal_root = format!("session/{session}/personal");
    names_personal(args.get("namespace"), &personal_root)
        || names_personal(args.get("container_id"), &personal_root)
        || names_personal(args.get("memory_namespace"), &personal_root)
        || is_soul_write(method, args)
}

/// A `chat_sdk.Turn` in Personal mode. A turn carries its own mode, which its
/// dispatch admits against the session's allowed modes before any effect, so
/// a completed turn's mode is the admitted one. A mode that does not parse
/// counts as Personal.
pub(crate) fn personal_chat_turn(plugin: &str, method: &str, args: &Value) -> bool {
    use op_plugins::state_plugins::chat_sdk;
    plugin == chat_sdk::PLUGIN_NAME
        && method == chat_sdk::TURN_METHOD
        && args
            .get("mode")
            .and_then(|mode| serde_json::from_value::<ChatMode>(mode.clone()).ok())
            .is_none_or(|mode| mode == ChatMode::Personal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn grants(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|grant| (*grant).to_owned()).collect()
    }

    #[test]
    fn subsidiary_has_admin_accountability_notebook_and_render() {
        let cp = grants(&[CONTROL_PLANE_GRANT]);
        assert_eq!(
            allowed_modes(&cp, SessionKind::Subsidiary),
            vec![ChatMode::ControlPlane, ChatMode::Accountability, ChatMode::NotebookLm, ChatMode::UiRender]
        );
        assert_eq!(
            allowed_modes(&grants(&[]), SessionKind::Subsidiary),
            vec![ChatMode::Accountability, ChatMode::NotebookLm, ChatMode::UiRender]
        );
        assert_eq!(mode_label(ChatMode::ControlPlane, SessionKind::Subsidiary), "Admin");
        assert_eq!(
            default_mode(&cp, SessionKind::Subsidiary),
            ChatMode::ControlPlane
        );
        assert_eq!(
            default_mode(&grants(&[]), SessionKind::Subsidiary),
            ChatMode::UiRender
        );
        assert!(!effective_mode_is_personal(None, SessionKind::Subsidiary));
    }

    #[test]
    fn identity_keeps_documented_personal_default() {
        let none = grants(&[]);
        assert_eq!(
            default_mode(&none, SessionKind::Identity),
            ChatMode::Personal
        );
        assert!(admissible(ChatMode::Personal, &none, SessionKind::Identity));
        assert!(!admissible(
            ChatMode::ControlPlane,
            &none,
            SessionKind::Identity
        ));
        assert!(effective_mode_is_personal(None, SessionKind::Identity));
    }

    #[test]
    fn project_is_offered_to_no_one_yet() {
        let all = grants(&[CONTROL_PLANE_GRANT]);
        for kind in [SessionKind::Identity, SessionKind::Subsidiary, SessionKind::ControlPlaneChatbot] {
            assert!(!allowed_modes(&all, kind).contains(&ChatMode::Project), "{kind:?}");
        }
    }

    #[test]
    fn chatbot_defaults_to_control_plane_with_its_grant() {
        let cp = grants(&[CONTROL_PLANE_GRANT]);
        assert_eq!(
            default_mode(&cp, SessionKind::ControlPlaneChatbot),
            ChatMode::ControlPlane
        );
        assert!(!effective_mode_is_personal(
            None,
            SessionKind::ControlPlaneChatbot
        ));
    }

    #[test]
    fn subsidiary_classified_from_native_parent() {
        let instance =
            json!({"name":"kiroween-subsidiary","config":{"user.opdbus.parent_principal_id":"p"}})
                .to_string();
        assert_eq!(classify(Some(&instance), None), SessionKind::Subsidiary);
        let plain = json!({"name":"x","config":{}}).to_string();
        assert_eq!(classify(Some(&plain), None), SessionKind::Identity);
        assert_eq!(classify(None, None), SessionKind::Identity);
    }

    #[test]
    fn personal_content_is_excluded_from_the_sled() {
        let sid = "2a2d9aa8-5468-309c-2db4-342221450de8";
        assert!(excluded_from_sled(
            true,
            sid,
            "chat_conversations.submit_turn",
            &json!({})
        ));
        assert!(excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"namespace": format!("session/{sid}/personal")})
        ));
        assert!(excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"namespace": format!("session/{sid}/personal/notes")})
        ));
        assert!(excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"key":"soul"})
        ));
        assert!(excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"tags":["soul","chatbot"]})
        ));
        assert!(excluded_from_sled(false, sid, "upsert_soul", &json!({})));
        // Not personal: another prefix, or control-plane memory.
        assert!(!excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"namespace": format!("session/{sid}/personalx")})
        ));
        assert!(!excluded_from_sled(
            false,
            sid,
            "memory_store",
            &json!({"namespace": format!("session/{sid}/control_plane")})
        ));
        assert!(!excluded_from_sled(
            false,
            sid,
            "workflows.execute",
            &json!({"name":"x"})
        ));
    }

    #[test]
    fn missing_mode_fallback_never_escalates_to_host_admin() {
        let none = grants(&[]);
        assert_eq!(
            admitted_or_fallback(
                ChatContextSelection {
                    mode: ChatMode::ControlPlane,
                    ..ChatContextSelection::default()
                },
                &none,
                SessionKind::Identity
            )
            .mode,
            ChatMode::Personal
        );
        assert_eq!(
            admitted_or_fallback(
                ChatContextSelection {
                    mode: ChatMode::Personal,
                    ..ChatContextSelection::default()
                },
                &none,
                SessionKind::Subsidiary
            )
            .mode,
            ChatMode::UiRender
        );
        assert_eq!(
            admitted_or_fallback(
                ChatContextSelection {
                    mode: ChatMode::Project,
                    ..ChatContextSelection::default()
                },
                &grants(&[CONTROL_PLANE_GRANT]),
                SessionKind::Subsidiary
            )
            .mode,
            ChatMode::ControlPlane
        );
        assert_eq!(
            default_mode(&none, SessionKind::Subsidiary),
            ChatMode::UiRender
        );
    }

    #[test]
    fn subsidiary_control_plane_binds_container_scope_and_personal_memory() {
        let grants = grants(&[
            CONTROL_PLANE_GRANT,
            "chat.context",
            "cognitive.read",
            "cognitive.memory.write",
            "workflows.read",
            "workflows.execute",
            "incus.admin",
        ]);
        let bound = bind_at_pick(
            ResolvedChatContext {
                mode: ChatMode::ControlPlane,
                session_id: "9f8cb45a-0000-0000-0000-000000000000".into(),
                memory_namespace: "session/9f8cb45a-0000-0000-0000-000000000000/control_plane"
                    .into(),
                ..ResolvedChatContext::default()
            },
            &grants,
            SessionKind::Subsidiary,
            "8e5c6d49",
        );
        assert_eq!(bound.authority_scope, ChatAuthorityScope::Container);
        assert_eq!(bound.principal_id, "8e5c6d49");
        assert_eq!(
            bound.personal_memory_namespace.as_deref(),
            Some("session/9f8cb45a-0000-0000-0000-000000000000/personal")
        );
        assert_eq!(
            bound.recording_plugin.as_deref(),
            Some(CONTROL_PLANE_RECORDING_PLUGIN)
        );
        assert!(!bound.effective_capabilities.contains("incus.admin"));
        assert!(bound.effective_capabilities.contains("workflows.execute"));
        assert!(!bound_still_valid(
            &ResolvedChatContext {
                mode: ChatMode::ControlPlane,
                authority_scope: ChatAuthorityScope::Identity,
                ..bound.clone()
            },
            &grants,
            SessionKind::Subsidiary
        ));
        let inflated = ResolvedChatContext {
            effective_capabilities: ["incus.admin".into(), "workflows.execute".into()]
                .into_iter()
                .collect(),
            ..bound.clone()
        };
        let tight = tighten_bound_capabilities(inflated, &grants);
        assert!(!tight.effective_capabilities.contains("incus.admin"));
        assert!(tight.effective_capabilities.contains("workflows.execute"));
    }

    #[test]
    fn host_control_plane_is_not_combined_with_personal() {
        let grants = grants(&[CONTROL_PLANE_GRANT, "chat.context"]);
        let bound = bind_at_pick(
            ResolvedChatContext {
                mode: ChatMode::ControlPlane,
                session_id: "s".into(),
                memory_namespace: "session/s/control_plane".into(),
                effective_capabilities: ["chat.context".into()].into_iter().collect(),
                ..ResolvedChatContext::default()
            },
            &grants,
            SessionKind::Identity,
            "principal",
        );
        assert_eq!(bound.authority_scope, ChatAuthorityScope::Identity);
        assert!(bound.personal_memory_namespace.is_none());
        assert_eq!(
            bound.recording_plugin.as_deref(),
            Some(CONTROL_PLANE_RECORDING_PLUGIN)
        );
    }

    #[test]
    fn identity_control_plane_conversation_is_recorded_in_its_own_scope() {
        let id = "6d2c1e10-0000-0000-0000-000000000001";
        assert_eq!(
            recorded_control_plane_conversation_id(SessionKind::Identity, None, id).unwrap(),
            id
        );
        assert!(
            recorded_control_plane_conversation_id(
                SessionKind::Identity,
                None,
                "kiroween-subsidiary::ctrlplane-chat::t1"
            )
            .is_err()
        );
        assert_eq!(
            recorded_control_plane_conversation_id(SessionKind::ControlPlaneChatbot, None, id)
                .unwrap(),
            id
        );
        let container = recorded_control_plane_conversation_id(
            SessionKind::Subsidiary,
            Some("kiroween-subsidiary"),
            id,
        )
        .unwrap();
        assert_eq!(
            container,
            "kiroween-subsidiary::ctrlplane-chat::6d2c1e10-0000-0000-0000-000000000001"
        );
        assert_ne!(container, id);
        assert!(recorded_control_plane_conversation_id(SessionKind::Subsidiary, None, id).is_err());
        assert!(
            recorded_control_plane_conversation_id(SessionKind::Subsidiary, Some("not a name"), id)
                .is_err()
        );
    }

    #[test]
    fn recorded_control_plane_tools_include_redacted_summaries_and_omit_personal() {
        let sid = "9f8cb45a-0000-0000-0000-000000000000";
        let tools = recorded_control_plane_tools(
            &[
                serde_json::json!({
                    "plugin": "workflows",
                    "method": "execute",
                    "arguments": {"name": "deploy", "token": "secret-token"},
                    "result": {"ok": true, "api_key": "abcd"}
                }),
                serde_json::json!({
                    "plugin": "cognitive",
                    "method": "memory_write",
                    "arguments": {"namespace": format!("session/{sid}/personal/notes"), "text": "private"},
                    "result": {"ok": true}
                }),
                serde_json::json!({
                    "plugin": "cognitive",
                    "method": "upsert_soul",
                    "arguments": {"key": "soul"},
                    "result": {"ok": true}
                }),
            ],
            sid,
        );
        assert_eq!(tools.len(), 1);
        assert!(tools[0].starts_with("workflows.execute "));
        assert!(tools[0].contains("deploy"));
        assert!(!tools[0].contains("secret-token"));
        assert!(!tools[0].contains("abcd"));
        assert!(tools[0].contains("[redacted]"));
        assert!(
            !tools
                .iter()
                .any(|entry| entry.contains("personal") || entry.contains("soul"))
        );
    }
}
