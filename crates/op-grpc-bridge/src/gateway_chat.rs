//! One chat turn (`chat_sdk.Turn`) through the ZeroClaw gateway's own
//! `/ws/chat`, as an ordinary gateway client (`zeroclaw-gateway-chat` D2.3–D2.5).
//!
//! The agent comes from the verified identity and the admitted mode; the
//! client never names one. The ZeroClaw session comes from the identity and
//! the chat id, so nothing is stored. Only the new user message is sent,
//! because ZeroClaw's session store is the conversation. Each frame becomes a
//! typed AI SDK UI message stream part in the turn's live view
//! (`chat_stream`), and this call's receipt is the turn's only record. The
//! gateway is reached on loopback only, with no token.
//!
//! JEV admission of the user message (D2.3 step 3) arrives with the jev-gate
//! task (spec task 7).

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use futures::{SinkExt, StreamExt};
use op_plugins::state_plugins::chat_sdk::{self, TurnInput, TurnOutput, TurnStatus};
use serde_json::{Value, json};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::{
    self, Message, client::IntoClientRequest, http::HeaderValue, protocol::WebSocketConfig,
};
use uuid::Uuid;

use crate::chat_stream::TurnGuard;
use crate::core::BackendStateUpdate;
use crate::runtime::{BackendContext, BackendOutcome, RuntimeError};

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const WS_PROTOCOL: &str = "zeroclaw.v1";
/// A turn's ZeroClaw session is `op-` + UUIDv5(this, identity ‖ chat id).
const SESSION_NAMESPACE: Uuid = Uuid::from_u128(0xec746f66_3228_4424_b099_594d2a1ef59a);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// The live view's lifetime (`chat_stream`); one MCP tool call may take 600 s.
const TURN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
const MAX_FRAMES: usize = 100_000;
/// Bound on the answer a receipt carries.
const MAX_TEXT_BYTES: usize = 256 * 1024;
/// Bound on one tool input or output in the live view.
const MAX_TOOL_VALUE_BYTES: usize = 32 * 1024;
const MAX_LABEL_BYTES: usize = 256;
const MAX_ALIAS_BYTES: usize = 128;

// User-safe texts. ZeroClaw's own error messages can carry a provider's
// response body, so they never leave the bridge (Req 3.6).
const NOT_LOOPBACK: &str = "The chat gateway is not on loopback, so the message was not sent.";
const NO_AGENT: &str = "No agent is available for this mode, so the message was not sent.";
const UNAVAILABLE: &str = "The chat gateway is unavailable, so the message was not sent.";
const LOST: &str = "The connection to the chat gateway was lost.";
const INVALID_REPLY: &str = "The chat gateway sent a reply the bridge cannot read.";
const TIMED_OUT: &str = "The turn took too long and was stopped.";
const TOO_LONG: &str = "The answer exceeded the size limit and was stopped.";

static HTTP: LazyLock<Result<reqwest::Client, String>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| error.to_string())
});

/// `chat_sdk.Turn`: one user message to the caller's own agent.
pub(crate) async fn turn(ctx: &BackendContext<'_>, args: &Value) -> Result<BackendOutcome, RuntimeError> {
    let input: TurnInput = serde_json::from_value(args.clone()).map_err(|error| {
        RuntimeError::before_effect(anyhow::Error::new(error).context("invalid chat turn arguments"))
    })?;
    let chat = chat_uuid(&input.chat_id)
        .ok_or_else(|| RuntimeError::before_effect(anyhow!("chat_id is not a hyphenated UUID")))?;
    ctx.runtime
        .authorize_nested(ctx.caller, chat_sdk::PLUGIN_NAME, chat_sdk::TURN_METHOD)
        .await?;
    // The mode arrives with the request, so it is admitted here before it
    // chooses the agent. The sled's personal filter reads this admitted mode
    // (`chat_mode_policy::personal_chat_turn`).
    let (allowed, _) = crate::runtime_workspace::project::allowed_modes(ctx)
        .await
        .map_err(RuntimeError::before_effect)?;
    if !allowed.contains(&input.mode) {
        return Err(RuntimeError::before_effect(anyhow!(
            "chat mode is not admitted for this identity"
        )));
    }
    let live = crate::chat_stream::open(ctx.operation_id);
    let mut progress = Progress::default();
    let end = match target(ctx, &input, chat).await {
        Err(reason) => End::Failed(reason.into()),
        Ok((gateway, agent, session)) => {
            ctx.caller
                .authority
                .revalidate()
                .await
                .map_err(RuntimeError::before_effect)?;
            converse(gateway, &agent, &session, &input.message, &live, &mut progress).await
        }
    };
    let output = progress.finish(end, &live);
    Ok(BackendOutcome {
        result: serde_json::to_value(output)?,
        state: BackendStateUpdate::Unchanged,
        scope: ctx.caller.private_scope(),
        additional: Vec::new(),
        guard: None,
    })
}

/// Whether the gateway's live config has `agents.<alias>`. `GET
/// /api/config/prop` answers leaf properties only, so this asks for the
/// entry's `model_provider`, which every agent entry has.
pub(crate) async fn agent_exists(alias: &str) -> Result<bool> {
    ensure!(is_alias(alias), "agent alias is not a config key");
    let gateway = op_plugins::state_plugins::threetched::gateway_addr()?;
    let client = HTTP.as_ref().map_err(|error| anyhow!("gateway HTTP client: {error}"))?;
    let response = client
        .get(format!("http://{gateway}/api/config/prop"))
        .query(&[("path", format!("agents.{alias}.model_provider"))])
        .send()
        .await
        .context("chat gateway is unreachable")?;
    match response.status().as_u16() {
        200 => Ok(true),
        404 => Ok(false),
        401 | 403 => bail!("chat gateway requires pairing; chat needs [gateway] require_pairing = false"),
        status => bail!("chat gateway config read returned HTTP {status}"),
    }
}

/// The loopback gateway, the agent for this identity and mode, and the
/// chat's session.
async fn target(
    ctx: &BackendContext<'_>,
    input: &TurnInput,
    chat: Uuid,
) -> Result<(SocketAddr, String, String), &'static str> {
    let gateway = op_plugins::state_plugins::threetched::gateway_addr().map_err(|error| {
        tracing::error!(
            error = %format!("{error:#}"),
            endpoint = %std::env::var("THREETCHED_RUNTIME_ENDPOINT").unwrap_or_default(),
            "chat turn refused: the gateway endpoint is not a loopback origin"
        );
        NOT_LOOPBACK
    })?;
    let agent = crate::runtime_chat::chat_agent_alias(ctx, input.mode)
        .await
        .map_err(|error| {
            tracing::warn!(error = %format!("{error:#}"), mode = ?input.mode, "chat turn has no agent");
            NO_AGENT
        })?;
    if !is_alias(&agent) {
        tracing::warn!(mode = ?input.mode, "chat agent alias is not a config key");
        return Err(NO_AGENT);
    }
    Ok((gateway, agent, session_id(&ctx.caller.principal_id, chat)))
}

/// Agent aliases are config keys; nothing else is put in a gateway URL.
fn is_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias.len() <= MAX_ALIAS_BYTES
        && alias
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// A hyphenated UUID only, so each chat has exactly one spelling.
fn chat_uuid(text: &str) -> Option<Uuid> {
    (text.len() == uuid::fmt::Hyphenated::LENGTH)
        .then(|| Uuid::try_parse(text).ok())
        .flatten()
}

/// `op-` + UUIDv5 over the identity id, then the chat's canonical UUID (fixed
/// length, so the pair has one reading). Derived on every turn, never stored.
fn session_id(identity: &str, chat: Uuid) -> String {
    let mut name = Vec::with_capacity(identity.len() + uuid::fmt::Hyphenated::LENGTH);
    name.extend_from_slice(identity.as_bytes());
    name.extend_from_slice(chat.hyphenated().encode_lower(&mut Uuid::encode_buffer()).as_bytes());
    format!("op-{}", Uuid::new_v5(&SESSION_NAMESPACE, &name))
}

async fn converse(
    gateway: SocketAddr,
    agent: &str,
    session: &str,
    message: &str,
    live: &TurnGuard,
    progress: &mut Progress,
) -> End {
    let deadline = Instant::now() + TURN_TIMEOUT;
    let Ok(mut request) = format!("ws://{gateway}/ws/chat?agent={agent}&session_id={session}")
        .into_client_request()
    else {
        return End::Failed(UNAVAILABLE.into());
    };
    request
        .headers_mut()
        .insert("Sec-WebSocket-Protocol", HeaderValue::from_static(WS_PROTOCOL));
    let config = WebSocketConfig {
        max_message_size: Some(MAX_FRAME_BYTES),
        max_frame_size: Some(MAX_FRAME_BYTES),
        ..Default::default()
    };
    let connect = tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio_tungstenite::connect_async_with_config(request, Some(config), false),
    );
    let (mut socket, response) = tokio::select! {
        _ = live.cancelled() => return End::Aborted,
        connected = connect => match connected {
            Ok(Ok(connected)) => connected,
            Ok(Err(error)) => return End::Failed(handshake_failure(agent, &error).into()),
            Err(_) => {
                tracing::warn!(agent, "chat gateway handshake timed out");
                return End::Failed(UNAVAILABLE.into());
            }
        },
    };
    let protocol = response
        .headers()
        .get("Sec-WebSocket-Protocol")
        .and_then(|value| value.to_str().ok());
    let end = if protocol == Some(WS_PROTOCOL) {
        exchange(&mut socket, session, message, live, progress, deadline).await
    } else {
        End::Failed(INVALID_REPLY.into())
    };
    // Closing ends ZeroClaw's turn if it still runs (a cancel or a fault).
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
    end
}

async fn exchange(
    socket: &mut Socket,
    session: &str,
    message: &str,
    live: &TurnGuard,
    progress: &mut Progress,
    deadline: Instant,
) -> End {
    match next_frame(socket, live, deadline).await {
        Ok(frame) if frame["type"] == "session_start" && frame["session_id"] == session => {}
        Ok(_) => return End::Failed(INVALID_REPLY.into()),
        Err(end) => return end,
    }
    if let Err(end) = send(socket, json!({ "type": "message", "content": message }), live, deadline).await {
        return end;
    }
    let mut frames = 0usize;
    loop {
        let frame = match next_frame(socket, live, deadline).await {
            Ok(frame) => frame,
            Err(end) => return end,
        };
        frames += 1;
        if frames > MAX_FRAMES {
            return End::Failed(INVALID_REPLY.into());
        }
        match progress.frame(&frame) {
            Step::Part(part) => {
                if let Some(part) = part {
                    live.push(part);
                }
            }
            Step::Deny { request_id, reason } => {
                // Identity agents auto-approve their own tools (Req 2.3), so a
                // request means a misconfigured agent: deny it, end the turn.
                let deny = json!({ "type": "approval_response", "request_id": request_id, "decision": "deny" });
                let _ = send(socket, deny, live, deadline).await;
                return End::Failed(reason);
            }
            Step::End(end) => return end,
        }
    }
}

async fn next_frame(socket: &mut Socket, live: &TurnGuard, deadline: Instant) -> Result<Value, End> {
    loop {
        let message = tokio::select! {
            _ = live.cancelled() => return Err(End::Aborted),
            _ = tokio::time::sleep_until(deadline) => return Err(End::Failed(TIMED_OUT.into())),
            message = socket.next() => message,
        };
        match message {
            Some(Ok(Message::Text(text))) => {
                return serde_json::from_str(&text).map_err(|_| End::Failed(INVALID_REPLY.into()));
            }
            Some(Ok(Message::Close(_))) | None => return Err(End::Failed(LOST.into())),
            // Pings are answered by the socket; binary frames carry nothing here.
            Some(Ok(_)) => {}
            Some(Err(error)) => {
                tracing::warn!(error = %error, "chat gateway connection failed");
                return Err(End::Failed(LOST.into()));
            }
        }
    }
}

async fn send(socket: &mut Socket, frame: Value, live: &TurnGuard, deadline: Instant) -> Result<(), End> {
    tokio::select! {
        _ = live.cancelled() => Err(End::Aborted),
        _ = tokio::time::sleep_until(deadline) => Err(End::Failed(TIMED_OUT.into())),
        sent = socket.send(Message::Text(frame.to_string())) => sent.map_err(|error| {
            tracing::warn!(error = %error, "chat gateway send failed");
            End::Failed(LOST.into())
        }),
    }
}

fn handshake_failure(agent: &str, error: &tungstenite::Error) -> &'static str {
    match error {
        tungstenite::Error::Http(response) => {
            let status = response.status().as_u16();
            tracing::warn!(agent, status, "chat gateway refused the connection");
            // `/ws/chat` answers 400 for an alias with no `[agents.<alias>]`
            // entry, and 401 while it requires pairing.
            if status == 400 { NO_AGENT } else { UNAVAILABLE }
        }
        error => {
            tracing::warn!(agent, error = %error, "chat gateway is unreachable");
            UNAVAILABLE
        }
    }
}

/// How the turn ended.
enum End {
    Done(Done),
    Aborted,
    /// With the user-safe reason.
    Failed(String),
}

struct Done {
    full_response: String,
    model: String,
    provider: String,
    input_tokens: u64,
    output_tokens: u64,
}

/// What one frame means for the turn.
enum Step {
    /// Keep reading; a part, if any, goes to the live view.
    Part(Option<Value>),
    /// Deny this approval request, then end the turn with `reason`.
    Deny { request_id: String, reason: String },
    End(End),
}

/// What the turn has produced so far.
#[derive(Default)]
struct Progress {
    text: String,
    tool_calls: u32,
    tools: HashSet<String>,
}

impl Progress {
    /// One `/ws/chat` frame as a UI message stream part (D2.4).
    fn frame(&mut self, frame: &Value) -> Step {
        let invalid = || Step::End(End::Failed(INVALID_REPLY.into()));
        match frame["type"].as_str().unwrap_or_default() {
            "chunk" => {
                let Some(delta) = frame["content"].as_str() else { return invalid() };
                if self.text.len() + delta.len() > MAX_TEXT_BYTES {
                    return Step::End(End::Failed(TOO_LONG.into()));
                }
                self.text.push_str(delta);
                Step::Part((!delta.is_empty()).then(|| json!({ "type": "text-delta", "delta": delta })))
            }
            "thinking" => {
                let Some(delta) = frame["content"].as_str() else { return invalid() };
                Step::Part((!delta.is_empty()).then(|| json!({ "type": "reasoning-delta", "delta": delta })))
            }
            "tool_call" => {
                let (Some(id), Some(name)) = (label(&frame["id"]), label(&frame["name"])) else {
                    return invalid();
                };
                self.tool_calls = self.tool_calls.saturating_add(1);
                self.tools.insert(id.clone());
                Step::Part(Some(json!({
                    "type": "tool-input-available",
                    "toolCallId": id,
                    "toolName": name,
                    "input": shown(&frame["args"]),
                    "dynamic": true,
                    "providerExecuted": true,
                })))
            }
            "tool_result" => {
                let Some(id) = label(&frame["id"]) else { return invalid() };
                // A UI stream has no output for a call it was never shown.
                if !self.tools.contains(&id) {
                    return Step::Part(None);
                }
                Step::Part(Some(json!({
                    "type": "tool-output-available",
                    "toolCallId": id,
                    "output": shown(&frame["output"]),
                    "dynamic": true,
                    "providerExecuted": true,
                })))
            }
            "approval_request" => {
                let Some(request_id) = label(&frame["request_id"]) else { return invalid() };
                let tool = label(&frame["tool"]).unwrap_or_else(|| "an unnamed tool".into());
                Step::Deny { request_id, reason: format!("unexpected approval request for {tool}") }
            }
            "done" => Step::End(End::Done(Done {
                full_response: frame["full_response"].as_str().unwrap_or_default().to_owned(),
                model: label(&frame["model"]).unwrap_or_default(),
                provider: label(&frame["provider"]).unwrap_or_default(),
                input_tokens: frame["input_tokens"].as_u64().unwrap_or(0),
                output_tokens: frame["output_tokens"].as_u64().unwrap_or(0),
            })),
            "error" => {
                let code = frame["code"].as_str();
                let logged = code
                    .filter(|code| code.len() <= 64 && code.bytes().all(|byte| byte.is_ascii_uppercase() || byte == b'_'))
                    .unwrap_or("other");
                tracing::warn!(code = logged, "chat gateway ended the turn with an error");
                Step::End(End::Failed(error_text(code).into()))
            }
            "aborted" => Step::End(End::Aborted),
            // `plan`, `history_trimmed` and gateway notices carry nothing for the UI.
            _ => Step::Part(None),
        }
    }

    /// The receipt result; the live view gets the matching terminal part.
    fn finish(self, end: End, live: &TurnGuard) -> TurnOutput {
        let mut output = TurnOutput {
            text: self.text,
            model: String::new(),
            provider: String::new(),
            input_tokens: 0,
            output_tokens: 0,
            tool_calls: self.tool_calls,
            status: TurnStatus::Complete,
        };
        let failed = |output: &mut TurnOutput, reason: String| {
            live.push(json!({ "type": "error", "errorText": reason }));
            output.status = TurnStatus::Error;
            output.text = reason;
        };
        match end {
            End::Done(done) => {
                // The chunks are the answer as it streamed, tool-loop text
                // included; `full_response` stands in when nothing streamed.
                if output.text.is_empty() {
                    output.text = done.full_response;
                }
                if output.text.len() > MAX_TEXT_BYTES {
                    failed(&mut output, TOO_LONG.into());
                } else {
                    output.model = done.model;
                    output.provider = done.provider;
                    output.input_tokens = done.input_tokens;
                    output.output_tokens = done.output_tokens;
                    live.push(json!({
                        "type": "finish",
                        "messageMetadata": {
                            "model": output.model,
                            "provider": output.provider,
                            "input_tokens": output.input_tokens,
                            "output_tokens": output.output_tokens,
                        },
                    }));
                }
            }
            End::Aborted => {
                output.status = TurnStatus::Aborted;
                live.push(json!({ "type": "abort" }));
            }
            End::Failed(reason) => failed(&mut output, reason),
        }
        output
    }
}

/// A short single-line string from a frame.
fn label(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= MAX_LABEL_BYTES && !text.chars().any(char::is_control))
        .map(str::to_owned)
}

/// A tool input or output as the live view shows it: whole up to
/// `MAX_TOOL_VALUE_BYTES`, otherwise only its size.
fn shown(value: &Value) -> Value {
    let size = serde_json::to_string(value).map_or(usize::MAX, |text| text.len());
    if size <= MAX_TOOL_VALUE_BYTES {
        value.clone()
    } else {
        Value::String(format!("[{size} bytes, not shown]"))
    }
}

/// A fixed text per gateway error code.
fn error_text(code: Option<&str>) -> &'static str {
    match code {
        Some("AUTH_ERROR") => "The model provider did not accept this agent's credentials.",
        Some("PROVIDER_ERROR") => "The model provider could not answer this message.",
        Some("AGENT_ERROR") => "The agent could not finish this turn.",
        Some("AGENT_INIT_FAILED") => "The agent for this mode could not start.",
        Some("NEEDS_ONBOARDING") => "The chat gateway has no model configured.",
        Some("SESSION_QUEUE_FULL" | "SESSION_QUEUE_TIMEOUT") => {
            "This chat is still answering an earlier message. Try again when it finishes."
        }
        Some("INVALID_CWD") => "The agent's workspace is not available.",
        _ => "The chat gateway could not process this message.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_derived_per_identity_and_chat() {
        let chat = Uuid::parse_str("6f1c2c4e-0a6b-4d8e-9b1f-2a3c4d5e6f70").unwrap();
        let session = session_id("principal-a", chat);
        assert!(session.starts_with("op-"));
        assert_eq!(session, session_id("principal-a", chat));
        assert_ne!(session, session_id("principal-b", chat));
        assert_eq!(chat_uuid(&chat.to_string().to_uppercase()), Some(chat));
        assert_eq!(chat_uuid(&chat.simple().to_string()), None);
    }

    #[test]
    fn frames_become_ui_parts_and_errors_stay_user_safe() {
        let mut progress = Progress::default();
        let Step::Part(Some(text)) = progress.frame(&json!({"type": "chunk", "content": "Hi"})) else { panic!() };
        assert_eq!(text, json!({"type": "text-delta", "delta": "Hi"}));
        let Step::Part(None) = progress.frame(&json!({"type": "tool_result", "id": "t1", "output": "x"})) else {
            panic!("a result without its call is not shown")
        };
        let Step::Part(Some(call)) =
            progress.frame(&json!({"type": "tool_call", "id": "t1", "name": "id_a__jev__dispatch", "args": {"q": 1}}))
        else {
            panic!()
        };
        assert_eq!(call["type"], "tool-input-available");
        assert_eq!(call["dynamic"], true);
        assert_eq!(call["providerExecuted"], true);
        let Step::Part(Some(result)) = progress.frame(&json!({"type": "tool_result", "id": "t1", "output": "ok"})) else {
            panic!()
        };
        assert_eq!(result["type"], "tool-output-available");
        let Step::Part(None) = progress.frame(&json!({"type": "plan", "entries": []})) else { panic!() };
        let Step::End(End::Failed(reason)) = progress.frame(&json!({
            "type": "error", "code": "PROVIDER_ERROR", "message": "upstream 400: {\"error\":\"secret body\"}"
        })) else {
            panic!()
        };
        assert!(!reason.contains("secret"), "{reason}");
        let Step::Deny { request_id, reason } =
            progress.frame(&json!({"type": "approval_request", "request_id": "r1", "tool": "shell"}))
        else {
            panic!()
        };
        assert_eq!(request_id, "r1");
        assert_eq!(reason, "unexpected approval request for shell");
        assert_eq!(progress.text, "Hi");
        assert_eq!(progress.tool_calls, 1);
    }
}
