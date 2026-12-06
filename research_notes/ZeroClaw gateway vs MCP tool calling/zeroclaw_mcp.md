# ZeroClaw MCP support as a channel for per-identity, out-of-process tools (pinned v0.8.4)

Scope and provenance: researched 2026-12-06 by a Claude research subagent. "Pinned" means the
v0.8.4 tree (commit a56c345d51dd8ab562e9351e0d4ab83f6a741db9, `Cargo.toml:6` `version = "0.8.4"`)
unpacked at `<scratchpad>/zc`; `file:line` citations are relative to that tree unless prefixed with
`odbus:` (this repository). Upstream release/issue facts come from `gh` against
`github.com/zeroclaw-labs/zeroclaw`. No code was run; nothing here is verified at runtime.

Project tension (must be stated up front): this repository's owner retired the project's own MCP
interface on 2026-10-28 ("MCP retired — initial setup error", `odbus:AGENTS.md:382`): identities
call sealed methods only through their mounted 3tchedFS namespace, admitted and receipted by the
bridge, and agents must not "build on ... router MCP bundles" or point external clients at MCP.
The vendored threetched notes also record that the gateway "neither mints an identity nor calls
the retired MCP door" (`odbus:vendor/threetched/README.md:37-42`). The live runtime config has no
`[mcp]` section (`odbus:deploy/config/threetched-runtime.toml`, grep found none). The analysis below
evaluates ZeroClaw's MCP client on technical merit only, as the owner requested; using it would
reintroduce a tool path that bypasses `Runtime::call`/the execution tracker unless the MCP server
itself forwards into that door (see Inferences under Security).

## Is ZeroClaw an MCP client in v0.8.4; transports, config keys, scope, exposure, reload?

### Takeaway
Yes. v0.8.4 is an MCP client with stdio, Streamable-HTTP ("http") and legacy HTTP+SSE ("sse")
transports. Servers are defined globally in `[[mcp.servers]]` but granted per agent via
`[mcp_bundles.<alias>]` + `agents.<alias>.mcp_bundles` (deny-by-default). MCP tools are registered
as ordinary tools named `<server>__<tool>` and sent to the model through the normal tool path
(native function calling when the provider supports it). Config changes take effect only for new
sessions/agent constructions, not live sessions.

### Cited Findings
- Docs: "ZeroClaw is an MCP client: it connects to external Model Context Protocol servers and exposes their tools to the agent. Each MCP tool is namespaced as `<server>__<tool>`" — [docs/book/src/tools/mcp.md:3](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Transport enum: `Stdio` (default, "Spawn a local process and communicate over stdin/stdout"), `Http` ("Connect via HTTP POST"), `Sse` ("HTTP + Server-Sent Events"); `stdio` requires `command`, `http`/`sse` require `url` — [crates/zeroclaw-config/src/schema.rs:4854-4890](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs)
- `McpServerConfig` fields: `name` (tool prefix), `transport`, `url`, `command`, `args`, `env` (secret), `headers` (secret; "commonly carry Bearer tokens"), `tool_timeout_secs`, `pinned_resources` — [schema.rs:4943-4983](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs). Docs: `tool_timeout_secs` must be >0, capped at 600 s — [mcp.md:67](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- `[mcp]` top level: `enabled` (default `true`), `deferred_loading` (default `false`), `servers` (alias `mcpServers`, keyed by natural key `name`) — [schema.rs:4989-5038](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs)
- Global server list, per-agent grant: `Config.mcp_bundles: HashMap<String, McpBundleConfig>` [schema.rs:481-484]; per agent `mcp_bundles: Vec<String>` documented "Secure by default ... An agent with no `mcp_bundles` receives no MCP servers (omission is not a grant)" [schema.rs:3576-3583]; `McpBundleConfig { servers, exclude }` [schema.rs:12056-12062] — [schema.rs](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs)
- Resolver `mcp_servers_for_agent` → `mcp_servers_for_bundles`: empty list grants nothing; union of bundle servers; any `exclude` in any referenced bundle wins; unknown bundle alias or unknown server name grants nothing (fail closed) — [schema.rs:4318-4371](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs); same rules in [mcp.md:15-37](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Connection site: `ScopedToolRegistry::assemble` calls `config.mcp_servers_for_agent(agent_alias)` only when `connect_mcp && config.mcp.enabled`, then `McpRegistry::connect_all(&agent_mcp_servers)` (or reuses a caller-supplied registry); connect failure is non-fatal ("assembly proceeds without MCP") — [crates/zeroclaw-runtime/src/tools/scoped.rs:250-305](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-runtime/src/tools/scoped.rs)
- Gateway WebSocket turn: each WS connection builds an `Agent` via `from_live_config_with_session_cwd_and_mcp_backchannel(state.config, &agent_alias, ..., true /* initialize_mcp */ ...)`, which clones the live config at construction (`live_config.read().clone()`) — [crates/zeroclaw-gateway/src/ws.rs:457-469](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-gateway/src/ws.rs), [crates/zeroclaw-runtime/src/agent/agent.rs:1290-1317](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-runtime/src/agent/agent.rs). Gateway tool-listing paths also connect per call (`connect_mcp: true, mcp_registry: None`, "short-lived, no cross-turn reuse") — [crates/zeroclaw-gateway/src/lib.rs:807-829, 945-967](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-gateway/src/lib.rs)
- Reload: "Bundle changes take effect on session restart ... editing `[mcp_bundles.*]` or `agents.<alias>.mcp_bundles` while a session is live does not change that session's connected servers" — [mcp.md:35](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md). Only the daemon heartbeat worker keeps a long-lived registry and reconciles dead/new servers per tick — [crates/zeroclaw-runtime/src/daemon/mod.rs:1020-1100, 1265-1290](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-runtime/src/daemon/mod.rs)
- Upstream open RFC #10346 "Gateway and channels don't share the heartbeat worker's MCP-registry-caching pattern" (state: open) — [issue #10346](https://github.com/zeroclaw-labs/zeroclaw/issues/10346)
- Each MCP tool is wrapped as a `Tool` whose `name()`/`spec().name` is the prefixed name and whose `execute` calls `registry.call_tool(prefixed_name, args)` — [crates/zeroclaw-tools/src/mcp_tool.rs:13-17, 43-80](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_tool.rs)
- Deferred mode: with `mcp.deferred_loading = true` only names go in the system prompt and the model calls built-in `tool_search` to fetch schemas — [mcp.md:73-75](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Also exposes MCP resources/prompts via built-in `mcp_resources` / `mcp_prompts` tools and `pinned_resources` (read once, labelled `trust="untrusted-external"`) — [mcp.md:129-166](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Handshake advertises `protocolVersion: MCP_PROTOCOL_VERSION` = `"2024-11-05"`, client capabilities `{resources, prompts}`, `clientInfo.name = "zeroclaw"` — [crates/zeroclaw-tools/src/mcp_client.rs:40-94](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_client.rs), [crates/zeroclaw-tools/src/mcp_protocol.rs:9](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_protocol.rs)

### Inferences
- Because the server list is global but grants are per agent alias, per-identity scoping is achievable without patching: one `[[mcp.servers]]` entry per identity (e.g. `id_<name>` with that container's URL and token) plus one bundle per identity referenced only by that identity's agent. Tool names become `id_<name>__<tool>`, so collisions are avoided.
- For a shared gateway, every new WS session reconnects (handshake + `tools/list`) to that agent's servers; there is no cross-session connection pool on the gateway path in v0.8.4. Adding an identity or bundle requires a config write; existing sessions keep their old grant until restarted.
- The client advertises `2024-11-05` while also speaking Streamable-HTTP mechanics (see next section); a strict 2025-06-18 server that requires `MCP-Protocol-Version` on subsequent requests could reject it (grep found no `MCP-Protocol-Version` header in `mcp_transport.rs`). Version negotiation via `initialize` should normally make such servers fall back, but this is untested here.

### Gaps
- Whether `tools/list` pagination (`nextCursor`) and `notifications/tools/list_changed` are honoured was not traced; a quick grep of `mcp_client.rs` found no `list_changed` handling, so dynamic tool-set changes likely need a new session.
- Whether a config write through the gateway API (`PUT /api/config/mcp.servers.<name>...`) is reflected for the *next* WS session without a gateway restart is implied by `live_config.read().clone()` but not tested.

## Where would the tools execute: stdio vs HTTP MCP servers, reachability, auth/headers

### Takeaway
stdio servers are child processes of the ZeroClaw gateway (host-side, gateway UID, `kill_on_drop`), so they do not run inside the identity container unless the configured `command` itself enters the container. HTTP/SSE servers can live inside each identity container if the gateway host can reach a URL for them; auth is limited to static per-server headers (e.g. a Bearer token). v0.8.4 has no MCP OAuth flow and no per-session/per-identity dynamic headers.

### Cited Findings
- stdio spawn: `Command::new(&config.command).args(&config.args).envs(&config.env)`, piped stdin/stdout, `stderr` inherited, `kill_on_drop(true)` — [crates/zeroclaw-tools/src/mcp_transport.rs:472-479](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs)
- MCP spec (stdio): "The client launches the MCP server as a subprocess." — [MCP transports 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports)
- HTTP transport is Streamable HTTP: `MCP_STREAMABLE_ACCEPT = "application/json, text/event-stream"`, `Mcp-Session-Id` captured and replayed, SSE response bodies detected by content type, re-handshake on stale session — [mcp_transport.rs:37-43, 896-1090](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs)
- Legacy SSE transport handles the `endpoint` / `mcp-endpoint` event to find the POST URL — [mcp_transport.rs:1102-1450](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs)
- Spec: Streamable HTTP "replaces the HTTP+SSE transport from protocol version 2024-11-05"; clients MUST send `Accept: application/json, text/event-stream`; servers MAY issue `Mcp-Session-Id`; clients MUST send `MCP-Protocol-Version` on subsequent HTTP requests; servers MUST validate `Origin`, SHOULD bind localhost, SHOULD authenticate all connections — [MCP transports 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports)
- Headers: user `headers` are applied to each request; ZeroClaw only adds `Accept`/`Content-Type` if the user did not set them — [mcp_transport.rs:985-1010](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs); docs: "`env` (stdio) and `headers` (http/sse) are stored as secrets; `headers` commonly carries the `Authorization: Bearer …` token" — [mcp.md:49](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- The HTTP client is a default `reqwest::Client::builder().build()` with no custom CA in v0.8.4 — [mcp_transport.rs:931-933](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs); per-server custom CA trust arrived in v0.8.5 (#9405) — [v0.8.5 release notes](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.8.5)
- No OAuth/authorization-flow code in the transport (grep for `oauth`, `MCP-Protocol-Version` in `mcp_transport.rs` returned nothing) — [mcp_transport.rs](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_transport.rs)

### Inferences
- stdio "in the container" is possible only by making `command` a wrapper that execs into the container (e.g. `incus exec <ctr> -- server`). That runs a privileged host-side operation from the gateway user and is exactly the "privileged host command / alternate transport" pattern `odbus:AGENTS.md` forbids; HTTP is the only transport where the tool process genuinely lives in the identity container.
- HTTP reachability: the gateway is on host loopback (`127.0.0.1:844`, `odbus:deploy/config/threetched-runtime.toml:15-17`). AGENTS.md's network map says there is no container NIC and the target (OpenFlow into the container netns) is "not built" (`odbus:AGENTS.md:182-197`). So each container's MCP server would need an existing host-reachable path (a bind-mounted UNIX socket is not supported: transports are URL-based `reqwest`, and no `unix://` scheme handling was seen). Any new listener/proxy is new network infrastructure and must be approved.
- Authentication is static: the per-identity token would sit in ZeroClaw's config as a secret header. It authenticates "the gateway" to the container, not the end user/session; the container cannot tell which human session caused a call unless the server and gateway share an extra channel. That does not meet the project's "preserve caller identity / SID1" requirement on its own.

### Gaps
- Whether a `reqwest` URL with a host-mapped UNIX-socket proxy, or an Incus proxy device, is already available for each container was not checked (out of scope; network probing is disallowed by AGENTS.md).

## Is ZeroClaw also an MCP server?

### Takeaway
Not in v0.8.4 source. It exposes its agents through its own gateway (HTTP/WS/SSE), ACP (Agent Client Protocol over stdio) and A2A, but no MCP server endpoint was found.

### Cited Findings
- Grep for `/mcp` routes or MCP serve code in `crates/` and `src/` found only test fixtures that start mock MCP servers for the client — [mcp_client.rs:2887-3106](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tools/src/mcp_client.rs)
- ACP server: "ACP (Agent Control Protocol) Server — JSON-RPC 2.0 over stdio" — [crates/zeroclaw-channels/src/orchestrator/acp_server.rs:1](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-channels/src/orchestrator/acp_server.rs). ACP `session/new` takes `mcpServers` in tests, but MCP for ACP comes from config: `enable_mcp = config.agent(&agent_alias).is_some_and(|a| a.acp_enable_mcp)` — [acp_server.rs:744-747](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-channels/src/orchestrator/acp_server.rs); flag doc [schema.rs:3584-3598](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-config/src/schema.rs)
- Upstream issue search for "expose agent as MCP server" returned nothing; "mcp server mode" returned unrelated issues — [issue search](https://github.com/zeroclaw-labs/zeroclaw/issues?q=mcp+server+mode)

### Inferences
- The client-supplied `mcpServers` array in ACP `session/new` appears to be accepted for protocol compatibility but not used to add servers (only `mcp_servers_for_agent` grants); that is safe for scoping but means ACP clients cannot inject per-session MCP servers.

### Gaps
- The ACP `session/new` handler was not read line by line to prove `mcpServers` is ignored in every branch.

## Native function calling vs prompt-guided tools; models without native tool support

### Takeaway
MCP tools are ordinary `ToolSpec`s. If the provider reports `native_tool_calling`, they are sent as native function definitions; otherwise ZeroClaw falls back to a prompt-guided (XML/text) dispatcher whose output is parsed by `zeroclaw-tool-call-parser`. An agent can force `tool_dispatcher = "native"` or `"xml"`.

### Cited Findings
- `ModelProvider::supports_native_tools()` returns `self.capabilities().native_tool_calling` — [crates/zeroclaw-api/src/model_provider.rs:619-622](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-api/src/model_provider.rs)
- Dispatcher choice: agent `tool_dispatcher` `"native"` → `NativeToolDispatcher`, `"xml"` → `XmlToolDispatcher`, otherwise native if supported, else XML — [crates/zeroclaw-runtime/src/agent/agent.rs:84-94](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-runtime/src/agent/agent.rs)
- Per-iteration tool specs come from the registry (including activated deferred MCP tools) minus `excluded_tools`; `use_native_tools = supports_native_tools() && !tool_specs.is_empty()` — [crates/zeroclaw-runtime/src/agent/turn/tool_specs.rs:22-66](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-runtime/src/agent/turn/tool_specs.rs)
- Parser handles multiple envelopes (`ToolCalls`, `FunctionCall`, `ResponsesFunctionCall`, `TaggedToolCall`, …), unwraps double-encoded JSON args (Gemini), and strips dotted MCP-server prefixes some models emit — [crates/zeroclaw-tool-call-parser/src/lib.rs:15-60, 4085-4100](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-tool-call-parser/src/lib.rs)
- Later: v0.8.7 "Honor `native_tools` for every OpenAI-compatible chat-completions family: `true` selects native tool calling, `false` prompt-guided tools" (#11599) — [v0.8.7 release](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.8.7)

### Inferences
- MCP tools thus behave identically to built-in tools from the model's perspective; the configured models' tool-calling reliability is the same whether a tool is local or MCP-backed. The `<server>__<tool>` double-underscore naming is valid for OpenAI/Anthropic function names.

### Gaps
- Which of the project's configured providers/models report `native_tool_calling` was not checked (would require reading each provider's `capabilities()`).

## Security: per-agent scoping, allowlists, approval/autonomy for MCP tools

### Takeaway
Three layers apply: connection scoping (`mcp_bundles`, deny-by-default), capability policy (`allowed_tools`/`excluded_tools`, with an auto-admit exception for `__` names), and approval (`auto_approve`/`always_ask`, autonomy level). The weak point for this deployment is the gateway: a WS client selects the agent with `?agent=<alias>` and, in upstream v0.8.4, the pairing token is not bound to an agent, so per-agent MCP scoping is only as strong as whoever can open a WS to a given alias.

### Cited Findings
- Approval: MCP calls use the same approval gate; at `level = full` nothing prompts; otherwise prompt unless the prefixed name is in `auto_approve`; `always_ask` overrides — [mcp.md:77-83](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Capability policy: if `allowed_tools` is non-empty, "any MCP tool whose name contains `__` ... is auto-admitted"; `excluded_tools` always subtracts; empty `allowed_tools` means no constraint; per-run caller allow-lists are strict (no auto-admit) — [mcp.md:85-125](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Gateway regression test: an `excluded_tools`-denied MCP tool must not be registered, a non-denied one is (allowlist auto-admit) — [crates/zeroclaw-gateway/src/lib.rs:4220-4251](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-gateway/src/lib.rs)
- WS auth: if pairing is required, a token from `Authorization`, `Sec-WebSocket-Protocol: bearer.<token>` or `?token=` must authenticate; then the agent is taken from the `agent`/`agentAlias` query param and only checked to exist ("No default — every WS session is bound to an explicit agent") — [crates/zeroclaw-gateway/src/ws.rs:66-120, 125-195](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-gateway/src/ws.rs)
- Resource/prompt content from MCP servers is treated as untrusted: "provenance-wrapped, secret-scrubbed, and length-bounded" — [mcp.md:160-166](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/docs/book/src/tools/mcp.md)
- Integration test coverage of per-agent MCP scope at the channels orchestrator ("granted" vs "unscoped" agents) — [crates/zeroclaw-channels/tests/orchestrator_mcp_scope.rs:1-30](https://github.com/zeroclaw-labs/zeroclaw/blob/v0.8.4/crates/zeroclaw-channels/tests/orchestrator_mcp_scope.rs)
- This project's vendored patch claims the gateway binds a WS to the forwarded identity via the Lungs socket and a one-use bridge admission prepared for "the exact session, agent, provider, and model" — [odbus:vendor/threetched/README.md:37-42](file:///srv/git/odbus-verified/vendor/threetched/README.md) (patch `odbus:vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`; source claim only, not runtime-verified here)

### Inferences
- Upstream-only, a paired WS client for identity A could pass `?agent=<B's alias>` and reach B's granted MCP servers. With this project's admission patch, the agent appears to be bound to the forwarded identity, which would close that hole; verify that the patch checks the requested alias against the identity before relying on it.
- Gateway-side scoping is defence in depth only. The container-side MCP server must independently authenticate the caller (distinct per-identity token at minimum), otherwise a misconfigured bundle or token reuse crosses identities.
- The `__` auto-admit means pinning `allowed_tools` does not restrict MCP tools; destructive MCP tools must be blocked with `excluded_tools` or narrowed in the server.
- Relative to the project's invariants: MCP `tools/call` from the gateway would be a second tool-execution path outside `Runtime::call` and the execution tracker (`odbus:AGENTS.md:481-498`) unless the in-container MCP server is a thin adapter that forwards each call into the identity's 3tchedFS `operations/<plugin>/<method>/call` (and so into the door and tracker). Even then, the MCP schema would be a second derived schema surface; it must be generated from the sealed catalog, never hand-written (`odbus:AGENTS.md:379`).

### Gaps
- The exact patch logic for alias binding was not read; only its README description.
- No upstream per-session header injection exists, so passing the human session's SID1 to the container MCP server has no upstream mechanism (would require patching, which is out of scope).

## Changes after v0.8.4

### Takeaway
v0.8.5–v0.9.0 (latest, 2026-11-12) refine MCP (custom CA, SSE robustness, image results, name reservation, sorted deferred names) but add neither an MCP server mode, OAuth, nor live per-session MCP reload in the release notes reviewed.

### Cited Findings
- Releases: v0.8.5 (2026-09-05), v0.8.6 (2026-10-18), v0.8.7 (2026-10-27), v0.9.0 (2026-11-12, Latest) — [releases](https://github.com/zeroclaw-labs/zeroclaw/releases)
- v0.8.5: "Materialize MCP resource blobs with an aggregate budget preflight, support per-server custom CA trust, and preserve persistent SSE event boundaries (#9196, #9405, #10459)"; also "Require authenticated dispatch" in gateway hardening (#9744) — [v0.8.5](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.8.5)
- v0.8.6: refuse plugin tool names in the MCP `<server>__<tool>` namespace (#11785); MCP image results into multimodal pipeline (#10566); "send MCP tool results as text blocks" — [v0.8.6](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.8.6)
- v0.8.7: MCP capability tool names (`mcp_resources`, `mcp_prompts`) reserved before plugin tools register (#11851); `native_tools` honoured for OpenAI-compatible families (#11599) — [v0.8.7](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.8.7)
- v0.9.0: tool-result images moved to a user message for endpoints that reject them (#10502); deferred MCP names sorted for prompt caching (#12177); a tool call that can't run is refused before approval (#12254) — [v0.9.0](https://github.com/zeroclaw-labs/zeroclaw/releases/tag/v0.9.0)
- Open RFC #10346 on gateway/channel MCP registry caching (still open) — [issue #10346](https://github.com/zeroclaw-labs/zeroclaw/issues/10346)

### Inferences
- Upgrading past v0.8.4 would mainly add custom-CA support (useful if container MCP servers use the project's TLS) and hardening; it does not change the feasibility analysis.

### Gaps
- Only release-note bodies were grepped (for "mcp", "tool call", "streamable", "oauth"); individual PR diffs after v0.8.4 were not reviewed, so smaller MCP changes (e.g. `MCP-Protocol-Version` header) may exist unlisted.
