# ZeroClaw gateway client surfaces for inference and tool calling (pinned v0.8.4, no patching)

Provenance: research agent (Claude), 2026-12-06. Primary evidence is the unpacked pinned source v0.8.4, commit `a56c345d51dd8ab562e9351e0d4ab83f6a741db9`. Citations use `P/` = `https://github.com/zeroclaw-labs/zeroclaw/blob/a56c345d51dd8ab562e9351e0d4ab83f6a741db9/`. I also checked upstream `main`, commit `2c852f8527668ce5292b75aeab377eea2d97f536` (2026-12-05), with a sparse shallow clone. Citations use `M/` = `https://github.com/zeroclaw-labs/zeroclaw/blob/2c852f8527668ce5292b75aeab377eea2d97f536/`. Releases after v0.8.4: v0.8.5 (`cb2b20a9`), v0.8.6 (`c4732213`), v0.8.7 (`99bd353c`), v0.9.0 (`6c78ba59`) ([releases](https://github.com/zeroclaw-labs/zeroclaw/releases), `git ls-remote --tags`).

Overall verdict: **no gateway surface in v0.8.4, or on upstream main as of 2026-12-05, lets a client supply tool definitions or execute tool calls itself.** Every inference surface runs ZeroClaw's own agent loop, with server-side tools, on the host. The client sees tool calls only as notifications. The only client voice in tool execution is approve/deny. The one mechanism designed for remote tool execution, `/ws/nodes` with `NodeTool`, is not connected to any agent in v0.8.4 or on main.

## /ws/chat protocol: handshake, auth, frames; can a client send messages, system prompt, tools, or tool results?

### Takeaway
`/ws/chat` is a text-in, event-stream-out agent turn. Each client frame carries one `content` string. The server emits `chunk`, `thinking`, `tool_call`, `tool_result`, `approval_request`, `plan`, `history_trimmed`, `done`, `error` and `aborted` frames. There is no field for a message list, a system prompt or tool definitions. The client can only approve or deny a server-side tool, never return its result.

### Cited Findings
- Route `GET /ws/chat` → `ws::handle_ws_chat` — [P/crates/zeroclaw-gateway/src/lib.rs#L1957](P/crates/zeroclaw-gateway/src/lib.rs#L1957). The sub-protocol constant is `zeroclaw.v1` — [P/.../ws.rs#L63](P/crates/zeroclaw-gateway/src/ws.rs#L63).
- **Query params** (`WsQuery`): `token`, `session_id`, `name`, `agent_alias` (aliases `agentAlias`/`agent`; required, "no default agent exists"), `cwd`, `workspace_dir` — [P/.../ws.rs#L68-L84](P/crates/zeroclaw-gateway/src/ws.rs#L68).
- **Auth**: when `pairing.require_pairing()` is set, the token is read in precedence order from `Authorization: Bearer`, then `Sec-WebSocket-Protocol: bearer.<token>`, then `?token=`. The paired-token hash becomes the approval subject. Otherwise there is no auth identity — [P/.../ws.rs#L86-L120, L129-L140](P/crates/zeroclaw-gateway/src/ws.rs#L86).
- **Handshake**: the server first sends `{"type":"session_start","session_id","resumed","message_count","name"?}` — [P/.../ws.rs#L381-L391](P/crates/zeroclaw-gateway/src/ws.rs#L381). The client may then send an optional `{"type":"connect","session_id"?,"device_name"?,"capabilities":[...],"cwd"?}` (`ConnectParams`, [L45-L60](P/crates/zeroclaw-gateway/src/ws.rs#L45)). The server acks with `{"type":"connected","message":"Connection established"}` ([L419-L423](P/crates/zeroclaw-gateway/src/ws.rs#L419)). `capabilities` is only written to a DEBUG log ([L402](P/crates/zeroclaw-gateway/src/ws.rs#L402)); grep shows no other use. On main it is still log-only ([M/.../ws.rs#L738](M/crates/zeroclaw-gateway/src/ws.rs#L738)).
- The agent is then built server-side: `Agent::from_live_config_with_session_cwd_and_mcp_backchannel(config, &agent_alias, Some(&session_cwd), true /*mcp*/, false, false, ...)`. Its tools come from server config — [P/.../ws.rs#L466-L470](P/crates/zeroclaw-gateway/src/ws.rs#L466). Stored session history is seeded from the session backend — [L504-L508](P/crates/zeroclaw-gateway/src/ws.rs#L504).
- **Client→server frames**: (a) `{"type":"message","content":"..."}`. Only `content` is read; it must be non-empty — [L558-L560, L695-L716](P/crates/zeroclaw-gateway/src/ws.rs#L695). (b) `{"type":"approval_response","request_id","decision":"approve|deny|always"}` — [L654-L690](P/crates/zeroclaw-gateway/src/ws.rs#L654). A SOP-kind approval frame goes to the SOP engine instead — [L224-L310](P/crates/zeroclaw-gateway/src/ws.rs#L224). Any other type returns `UNKNOWN_MESSAGE_TYPE` — [L695-L703](P/crates/zeroclaw-gateway/src/ws.rs#L695). Mid-turn, a `message` becomes a steering message (queue 32) and `approval_response` still resolves — [L1083-L1145](P/crates/zeroclaw-gateway/src/ws.rs#L1083).
- **Server→client turn frames** (mapping of `TurnEvent`) — [L1184-L1222](P/crates/zeroclaw-gateway/src/ws.rs#L1184):
  - `{"type":"chunk","content":delta}`
  - `{"type":"thinking","content":delta}`
  - `{"type":"tool_call","id","name","args"}`
  - `{"type":"tool_result","id","name","output"}`
  - `{"type":"approval_request","request_id","tool","arguments_summary","timeout_secs"}` (auto-deny after 120 s, `WS_APPROVAL_TIMEOUT_SECS` [L30](P/crates/zeroclaw-gateway/src/ws.rs#L30))
  - `{"type":"plan","entries"}`
  - `history_trimmed` `{dropped_messages,kept_turns,reason}` ([L879-L890](P/crates/zeroclaw-gateway/src/ws.rs#L879))
  - `Usage` events are accumulated, not forwarded.
- **`done` frame**: `{"type":"done","full_response","input_tokens","output_tokens","tokens_used","cost_usd","model","provider","max_context_tokens","last_input_tokens"}` — [L1393-L1405](P/crates/zeroclaw-gateway/src/ws.rs#L1393). Cancellation sends `{"type":"aborted"}` ([L1297](P/crates/zeroclaw-gateway/src/ws.rs#L1297)). Errors take the form `{"type":"error","message","code"?}`, with codes such as `INVALID_CWD`, `AGENT_INIT_FAILED`, `EMPTY_CONTENT` and `needs_onboarding` ([L442-L446, L481-L485, L892-L903](P/crates/zeroclaw-gateway/src/ws.rs#L481)).
- Broadcast events scoped to the session (cron/heartbeat/injected messages) are also forwarded; observability telemetry is filtered out — [L742-L750, L906-L923](P/crates/zeroclaw-gateway/src/ws.rs#L906).
- `tool_call`/`tool_result` are emitted **after** server-side execution by the runtime. `tool_result.output` is the output of ZeroClaw's own tool. No client frame type supplies a tool result — [L1193-L1200](P/crates/zeroclaw-gateway/src/ws.rs#L1193).
- Upstream main keeps the same frame set (`chunk`/`tool_call`/`tool_result`/`done`, `approval_response`/`message` only) — [M/.../ws.rs#L2153-L2273](M/crates/zeroclaw-gateway/src/ws.rs#L2153).

### Inferences
- A client cannot send a message list, a system prompt, role-tagged messages or tool schemas over `/ws/chat`. The system prompt and tools are built server-side from the agent alias's config. History comes from ZeroClaw's own session store.
- "Answering" a tool call is limited to approve/deny/always of a ZeroClaw-executed tool. The approval gate cannot redirect execution elsewhere.
- One unpatched workaround is a text-level convention: the model emits a structured request in plain text, and the client executes it in-container and sends the result back as the next `message`. That is a prompt protocol, not native tool calling. It costs one full agent turn per round-trip and can only work with built-in tools disabled.

### Gaps
- `connect.capabilities` has no consumer in v0.8.4 or on main. I found no documented plan for it.

## /webhook, /acp, A2A, /api/sessions: what each accepts and returns; can the client provide tools or execute tool calls?

### Takeaway
All of them call ZeroClaw's server-side agent with a text prompt and return text. ACP does not use the spec's client-side `fs/*` or `terminal/*` capabilities, and it ignores client-supplied `mcpServers`. The only server→client requests are `session/request_permission` and `elicitation/create`. A2A accepts only `message/send` with text parts. `/api/sessions/{id}/messages` POST appends an assistant message without running inference.

### Cited Findings
- **POST /webhook** — [P/.../lib.rs#L1644](P/crates/zeroclaw-gateway/src/lib.rs#L1644):
  - Body: `{"message": String}` only (`WebhookBody`, [L2590-L2592](P/crates/zeroclaw-gateway/src/lib.rs#L2590)).
  - Query: `?agent=` ([L2595-L2603](P/crates/zeroclaw-gateway/src/lib.rs#L2595)).
  - Optional `X-Session-Id` header ([L216](P/crates/zeroclaw-gateway/src/lib.rs#L216)) and `X-Webhook-Secret` ([L2682](P/crates/zeroclaw-gateway/src/lib.rs#L2682)).
  - Dispatches `run_gateway_chat_with_tools(state, message, session_id, agent)` ([L2796](P/crates/zeroclaw-gateway/src/lib.rs#L2796), defined [L2465](P/crates/zeroclaw-gateway/src/lib.rs#L2465)) and returns `{"response","model"}` ([L2804](P/crates/zeroclaw-gateway/src/lib.rs#L2804)). The response is synchronous and non-streaming, with tools executed server-side.
- **GET /acp** (WebSocket, sub-protocol `zeroclaw.acp.v1`, same token sources, `?agent=` default alias) — [P/.../acp.rs#L19-L57](P/crates/zeroclaw-gateway/src/acp.rs#L19). It bridges JSON-RPC lines to `AcpServer` ([L83-L110](P/crates/zeroclaw-gateway/src/acp.rs#L83)).
  - Methods handled: `initialize`, `session/new`, `session/load`, `session/resume`, `session/close`, `session/prompt`, `session/stop`, `session/cancel`, `session/event|session/update` — [P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L491-L499](P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L491).
  - `initialize` reads only `clientCapabilities.elicitation`. `fs` and `terminal` capabilities are not read. It advertises `mcpCapabilities {http:false, sse:false}` — [L542-L594](P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L542).
  - `session/new` reads `cwd` and `agentAlias`. MCP tools come only from the agent's own `mcp_bundles`, and only if `[agents.<alias>].acp_enable_mcp` is set. The client's `mcpServers` param is never read (grep finds only test fixtures passing `"mcpServers": []`) — [L660-L760](P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L660).
  - Server→client requests in the codebase: `session/request_permission` and `elicitation/create` only ([P/crates/zeroclaw-channels/src/acp_channel.rs#L90, L145, L384, L474](P/crates/zeroclaw-channels/src/acp_channel.rs#L90); [P/crates/zeroclaw-runtime/src/rpc/approval_channel.rs#L195](P/crates/zeroclaw-runtime/src/rpc/approval_channel.rs#L195)). No `fs/read_text_file`, `fs/write_text_file` or `terminal/*` call exists anywhere.
  - Tool activity is streamed as `session/update` notifications with `sessionUpdate: tool_call` / `tool_call_update` / `agent_message_chunk` / `agent_thought_chunk` / `plan` — [L2305-L2540](P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L2305).
  - Inbound `session/event`/`session/update` only updates `last_active` and echoes `{status:"processed"}` — [L1995-L2040](P/crates/zeroclaw-channels/src/orchestrator/acp_server.rs#L1995).
- **A2A** (cargo feature `a2a`, on by default [P/crates/zeroclaw-gateway/Cargo.toml#L92-L97](P/crates/zeroclaw-gateway/Cargo.toml#L92)):
  - Discovery routes: `GET /.well-known/agents-card.json`, `/a2a/.well-known/agents-card.json`, `/a2a/{alias}/.well-known/agent-card.json`.
  - Task route: `POST /a2a/{alias}` — [P/.../a2a.rs#L25-L32, L583-L604](P/crates/zeroclaw-gateway/src/a2a.rs#L583).
  - Only JSON-RPC `message/send` is accepted; anything else returns method-not-found ([L495-L501](P/crates/zeroclaw-gateway/src/a2a.rs#L495)).
  - Text parts are joined into a prompt ([L373-L396, L522-L529](P/crates/zeroclaw-gateway/src/a2a.rs#L373)) and passed to `run_gateway_chat_with_tools` ([L544](P/crates/zeroclaw-gateway/src/a2a.rs#L544)).
  - It returns a completed `Task` with one text artifact ([L423-L433, L545-L560](P/crates/zeroclaw-gateway/src/a2a.rs#L545)). It does not stream and has no `input-required` tool hand-off.
- **/api/sessions** routes: `GET /api/sessions`, `/running`, `GET|POST /api/sessions/{id}/messages`, `DELETE|PUT /api/sessions/{id}`, `GET .../state`, `POST .../abort` — [P/.../lib.rs#L1875-L1883](P/crates/zeroclaw-gateway/src/lib.rs#L1875).
  - The POST body is `{"content": String}` ([P/.../api.rs#L224-L226](P/crates/zeroclaw-gateway/src/api.rs#L224)). It appends `ChatMessage::assistant(content)` to the session and broadcasts a `message` event. No inference runs — [P/.../api.rs#L1744-L1830](P/crates/zeroclaw-gateway/src/api.rs#L1744).
  - `abort` cancels a running turn through `cancel_tokens`.
- Other surfaces relevant to monitoring only: `GET /api/events` (SSE) and `/api/events/history` — [P/.../lib.rs#L1952-L1953](P/crates/zeroclaw-gateway/src/lib.rs#L1952). `GET /api/tools` lists the server's tools — [L1835](P/crates/zeroclaw-gateway/src/lib.rs#L1835).

### Inferences
- ACP is the closest standard to "the client executes tools". ZeroClaw implements ACP as an **agent**, but uses none of the client-executed parts of the spec: no fs/terminal, and no client-injected MCP servers. Nothing can be routed to execute in the caller's container through ACP without changing ZeroClaw.
- `POST /api/sessions/{id}/messages` can inject assistant-role text into history before a `/ws/chat` resume. It cannot inject user, system or tool messages.

### Gaps
- I did not trace every `session/prompt` content-block type (`embeddedContext: true` is advertised). Embedded resources are input context, not tools.

## /ws/nodes: are node capabilities turned into agent tools in v0.8.4 or later?

### Takeaway
No. `/ws/nodes` lets a remote node register capabilities and receive `invoke` frames. The adapter that would expose them as agent tools, `NodeTool`, is built only in unit tests in v0.8.4 and on upstream main (2026-12-05). The node registry is used only by the socket handler and `/api/status`. No release notes for v0.8.5 through v0.9.0 announce wiring nodes into the agent loop.

### Cited Findings
- Route `GET /ws/nodes` — [P/.../lib.rs#L1963](P/crates/zeroclaw-gateway/src/lib.rs#L1963). Sub-protocol `zeroclaw.nodes.v1` — [P/.../nodes.rs#L18](P/crates/zeroclaw-gateway/src/nodes.rs#L18).
- Gating: 404 unless `nodes.enabled=true`. It requires `nodes.auth_token` (constant-time compare; 503 if whitespace-only) or `gateway.require_pairing` — [P/.../nodes.rs#L218-L268](P/crates/zeroclaw-gateway/src/nodes.rs#L218).
- `NodesConfig { enabled, max_nodes, auth_token, mdns }` — [P/crates/zeroclaw-config/src/schema.rs#L5130-L5147](P/crates/zeroclaw-config/src/schema.rs#L5130).
- Node→gateway frames:
  - `{"type":"register","node_id","capabilities":[{name,description,parameters}]}`
  - `{"type":"result","call_id","success","output","error"?}`
  - Source: [P/.../nodes.rs#L138-L153](P/crates/zeroclaw-gateway/src/nodes.rs#L138).
- Gateway→node frames:
  - `{"type":"invoke","call_id","capability","args"}`
  - `registered` exists but is "only the test constructs it today"
  - Source: [L155-L170](P/crates/zeroclaw-gateway/src/nodes.rs#L155).
- `NodeTool` wraps a capability as a `Tool` named `node:<node_id>:<capability>`. Its `execute` sends `NodeInvocation` and waits 30 s. Sensitive capabilities require `approved=true` — [P/.../node_tool.rs#L1-L165](P/crates/zeroclaw-gateway/src/node_tool.rs#L1).
- **Every `NodeTool::new` call is in `node_tool.rs` tests (L184, L200, L228, L261, L278).** In production code, `node_registry` is used only in `nodes.rs#L297` (socket handler) and `api.rs#L327` (`"connected": node_ids()` in status), plus construction at `lib.rs#L1476`. Grep found no runtime or tools crate references to `NodeRegistry` (pinned tree grep).
- Upstream main shows the same picture: `NodeTool::new` appears only at `node_tool.rs` L185–L280 (tests), and `node_registry` only at `nodes.rs#L292` — [M/crates/zeroclaw-gateway/src/node_tool.rs](M/crates/zeroclaw-gateway/src/node_tool.rs), [M/crates/zeroclaw-gateway/src/nodes.rs#L292](M/crates/zeroclaw-gateway/src/nodes.rs#L292).
- Release notes: v0.8.5's upgrade notes mention reviewing "legacy node integrations" and "per-node routing" for ZeroRelay. v0.9.0/v0.8.7/v0.8.6 mention no `/ws/nodes` or node-tool change — [releases](https://github.com/zeroclaw-labs/zeroclaw/releases). The fetched page was truncated, so the full notes were not all read.

### Inferences
- Even if nodes were wired in, they would be gateway-global tools. They would not be per-caller or identity-bound: `NodeTool` routes by `node_id` with no binding to the chat session or caller. Using them for "execute in the caller's container" would still need per-session scoping that ZeroClaw does not provide.

### Gaps
- The meaning of v0.8.5's "legacy node integrations" is unclear from the truncated release page. The upstream main source check is the authoritative evidence.

## Per-agent tool configuration: can built-in tools be disabled by config so ZeroClaw is provider + history only?

### Takeaway
Mostly yes, by config only. Each agent alias references a `risk_profile`, which carries `allowed_tools` and `excluded_tools`. Both filter the tool registry before the model sees it. Set `skill_bundles = []` and `mcp_bundles = []` to avoid skill and MCP tools. An empty `allowed_tools` means "no constraint", not "deny all". A deny-all therefore needs either a non-matching allowlist entry or an exhaustive `excluded_tools`.

### Cited Findings
- Agent alias keys: `risk_profile`, `runtime_profile`, `skill_bundles`, `knowledge_bundles`, `mcp_bundles`, `acp_enable_mcp`, `delegates`, … — [P/crates/zeroclaw-config/src/schema.rs#L3540-L3600](P/crates/zeroclaw-config/src/schema.rs#L3540).
- `RiskProfileConfig` (`[risk_profiles.<name>]`, prefix `risk_profile`) — [schema.rs#L11772-L11850](P/crates/zeroclaw-config/src/schema.rs#L11772):
  - `level`, `allowed_commands`, `auto_approve`, `always_ask`
  - `allowed_tools`: "Empty = inherit / no authorization constraint"; MCP `<server>__<tool>` names are auto-admitted when the list is non-empty
  - `excluded_tools`: "excluded from non-CLI channels"
  - `delegation_policy` (default `Forbidden`)
  - `sandbox_*`
- From TOML, empty lists map to `None` (unconstrained) — [P/crates/zeroclaw-config/src/policy.rs#L2215-L2224](P/crates/zeroclaw-config/src/policy.rs#L2215). `is_tool_allowed` uses exact-name matching — [policy.rs#L220-L232](P/crates/zeroclaw-config/src/policy.rs#L220).
- The gateway/ACP agent build path runs `ScopedToolRegistry::assemble`. Step 2 applies `apply_policy_tool_filter` "uniformly (the gateway used to skip it entirely)". After skills are registered, `excluded_tools` is subtracted again — [P/crates/zeroclaw-runtime/src/tools/scoped.rs#L216-L230, L527-L536](P/crates/zeroclaw-runtime/src/tools/scoped.rs#L216); filter at [P/crates/zeroclaw-runtime/src/agent/loop_.rs#L234-L245](P/crates/zeroclaw-runtime/src/agent/loop_.rs#L234).
- MCP is granted only via `mcp_bundles` ("omission is not a grant") and only when `config.mcp.enabled` is set — [scoped.rs#L247-L262](P/crates/zeroclaw-runtime/src/tools/scoped.rs#L247). Skills come from `skill_bundles` — [P/.../agent/agent.rs#L1533](P/crates/zeroclaw-runtime/src/agent/agent.rs#L1533).
- Per the in-code test comment, skill-defined tools survive a restrictive `allowed_tools`; only `excluded_tools` removes them — [P/.../agent/agent.rs#L8108-L8138](P/crates/zeroclaw-runtime/src/agent/agent.rs#L8108).
- `RuntimeProfileConfig` ([schema.rs#L11895](P/crates/zeroclaw-config/src/schema.rs#L11895)) offers `max_tool_iterations`, `tool_dispatcher`, `parallel_tools`, `max_history_messages`, `max_context_tokens`, `tool_filter_groups`, `strict_tool_parsing` and others. Its `agentic` flag is read only in the delegate tool ([P/.../tools/delegate.rs#L872](P/crates/zeroclaw-runtime/src/tools/delegate.rs#L872)), not in the main gateway turn.

### Inferences
- A "provider + history" agent is achievable by config alone:
  - a dedicated risk profile with `allowed_tools = ["<nonexistent-sentinel>"]`, which removes every built-in (exact-match retain), plus an `excluded_tools` list as belt-and-braces;
  - `skill_bundles = []`, `mcp_bundles = []`, `acp_enable_mcp = false`, no `delegates`.
- The system prompt is still assembled by ZeroClaw (identity, skills sections, security summary). With zero tools, the model has no tool-calling path through the gateway at all. Client-side tools would then need the text-convention workaround above.
- I did not verify end to end that an agent with an empty registry builds and runs. `AgentBuilder` requires `tools` to be set (`Some`), not non-empty ([agent.rs#L770-L780](P/crates/zeroclaw-runtime/src/agent/agent.rs#L770)).

### Gaps
- I did not test a live zero-tool alias. I also did not enumerate tools that might be registered outside `assemble` (channel back-channel tools such as `ask_user`/`escalate_to_human`/`poll` are registered as channel handles; whether they appear as tools needs confirmation against `GET /api/tools`).

## Does the gateway expose an OpenAI-compatible endpoint (/v1/chat/completions)?

### Takeaway
No, in v0.8.4 or on upstream main (2026-12-05). In both trees, `/v1/chat/completions` appears in gateway code only as a mock-provider route inside tests. Elsewhere it is ZeroClaw's **outbound** provider protocol. Older ZeroClaw versions and forks had an `openai_compat.rs` handler, but the pinned tree has no such file.

### Cited Findings
- The v0.8.4 gateway route list ([P/.../lib.rs#L1632-L1965](P/crates/zeroclaw-gateway/src/lib.rs#L1632)) has no `/v1/*` route. A grep for `chat/completions` and `/v1/models` in `crates/zeroclaw-gateway/src` returns nothing. `openai_compat` appears only in `zeroclaw-providers` (outbound clients).
- On upstream main, `/v1/chat/completions` in `zeroclaw-gateway/src/lib.rs` appears only at L10902+, inside `mod tests` (starts L6090), as a `ChatCompletionFixture` mock upstream — [M/crates/zeroclaw-gateway/src/lib.rs#L10895-L10905](M/crates/zeroclaw-gateway/src/lib.rs#L10895).
- v0.8.7's note "Honor `native_tools` for every OpenAI-compatible chat-completions family" concerns outbound provider requests — [releases](https://github.com/zeroclaw-labs/zeroclaw/releases).
- Historical/third-party: a mintlify-hosted gateway guide lists `POST /v1/chat/completions` as OpenAI-compatible — [mintlify gateway setup](https://mintlify.wiki/zeroclaw-labs/zeroclaw/guides/gateway-setup). A fork commit states that the then-existing `openai_compat.rs` handler skipped tools and memory, and added a tools-enabled shim — [polymech fork commit](https://git.polymech.info/polymech/zeroclaw/commit/dde8b82ea02ee83224961f841535d9aa999525f9). These sources conflict with the pinned and main source, which have no such route. Treat them as describing older versions or forks.

### Inferences
- Even where it historically existed, the fork notes say the compat endpoint did not run tools, so it never offered client-side tool round-trips. It is absent from the pinned build anyway.
- A host bridge wanting OpenAI-style `tools` / `tool_calls` / `role:"tool"` round-trips cannot get them from this gateway. Without patching, the options are:
  - (a) call the model provider directly, outside ZeroClaw;
  - (b) treat ZeroClaw as a server-side agent whose tools are disabled, with a text-level request/response convention;
  - (c) expose the caller-container tools as an MCP server granted to the agent via `mcp_bundles`. That makes ZeroClaw the tool caller on the host side, so per-caller identity routing has to be enforced inside that MCP server.

### Gaps
- I could not locate the exact upstream commit or release that removed any former `/v1/chat/completions` gateway route. I found no official upstream issue about an OpenAI-compatible server or node-tool wiring in one search pass.
