# Design Document — `zeroclaw-gateway-chat` — V1

Status: ACCEPTED (owner, 2026-12-06: "i trust your judgement"). Implements
`requirements.md` (owner answers of 2026-12-06 included). `tasks.md` follows
approval of this design. Nothing here authorizes a seal, grant change, live
config edit, restart or release.

## Overview

```
browser (the chatbot's own rendered interface; AI SDK Chat + DefaultChatTransport)
  │ POST /api/chat   (container door 127.0.0.1:8443, identity = container)
  ▼
container bridge door  ── one FUSE call ──►  operations/chat_sdk/Turn/call
                                                 │ Runtime::call (identity)
                                                 │ tracker Running → JEV(user msg)
                                                 ▼
host bridge  chat_sdk.Turn arm  ── ws://127.0.0.1:844/ws/chat?agent=<alias>&session_id=<derived>
  ▲  frames → UI stream parts → chat_stream(operation) → door SSE          │
  │                                                                       ▼
  │                                                     ZeroClaw agent (no built-ins)
  │                                                       provider (ZeroClaw's own)
  │                                                       MCP client ──► http://127.0.0.1:<port>/identity-mcp/<agent>
  └──────────── identity MCP endpoint (bridge) ◄──────────────────────────┘
                 tools/call → Runtime::call (identity) → tracker → JEV(tool call)
                 → execute in identity's container → receipt → result
```

One way in (`Runtime::call`), one provider connection (ZeroClaw), one record
per turn (the tracker receipt in the snowball), one picker, one release.

## D1. Gateway configuration (`gateway-config`, Req 1–2)

### D1.1 Unpatched build
- `vendor/threetched/build-threetched.sh`: delete `native_generation_patch`
  (line 7), its apply step and `patches.native_generation_sha256` in the
  manifest (line 239). Manifest `source.mode` becomes `"upstream"`.
- Delete `vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`
  and the README section describing it.
- `deploy/runit/threetched*/run` and `build-golden.sh` provenance checks:
  accept the manifest without `patches`; refuse one that still has it.

### D1.2 Runtime config (`deploy/config/threetched-runtime.toml`)
```toml
[gateway]
host = "127.0.0.1"
port = 844
require_pairing = false
allow_public_bind = false
allow_remote_admin = false
```
- Bridge: remove `THREETCHED_RUNTIME_TOKEN` reads; `THREETCHED_RUNTIME_ENDPOINT`
  stays (default `http://127.0.0.1:844`). The endpoint must parse to a
  loopback address or the chat arm refuses (Req 1.4); reuse
  `gateway_reload_addr`'s loopback check from `threetched.rs`.
- Remove the token file from `/etc/op-dbus/secrets/` in the release's
  activation notes (live change, owner step).

### D1.3 Identity agent shape
Written per identity (and per mode agent, A3) through the `threetched` plugin:
```toml
[agents.<alias>]
model_provider = "<type>.<alias>"   # an existing provider profile; set by the picker (D5)
skill_bundles = []
mcp_bundles = ["id_<alias>"]
risk_profile = "identity_mcp_only"

[mcp_bundles.id_<alias>]
servers = ["id_<alias>"]

[[mcp.servers]]
name = "id_<alias>"
transport = "http"
url = "http://127.0.0.1:<identity_mcp_port>/identity-mcp/<alias>"
headers = { "x-opdbus-identity-mcp" = "<secret from /etc/op-dbus/secrets/identity-mcp-<alias>>" }
tool_timeout_secs = 600

[risk_profiles.identity_mcp_only]
allowed_tools = ["__opdbus_no_builtin__"]   # sentinel: matches nothing built in
excluded_tools = [ …every built-in and skill tool name… ]
auto_approve = ["*"]   # exact names or "*" only (approval/mod.rs:199); the profile
                        # is used only by identity agents, whose only tools are their own MCP tools
```
- The excluded list is generated from the live gateway's `GET /api/tools`
  for a scratch agent, so it tracks the pinned binary instead of a hand list.
- `mcp.deferred_loading = true` globally (Req 4.5).
- Key names confirmed in `zeroclaw-config/src/schema.rs` (v0.8.4):
  `agents.<a>.{model_provider,risk_profile,skill_bundles,mcp_bundles}`
  (3556–3583), `risk_profiles.<p>.{auto_approve,always_ask,allowed_tools,
  excluded_tools}` (11772–11847), `mcp_bundles.<b>.servers` (12058),
  `mcp.{servers,deferred_loading}` and `pinned_resources` (4982–5020).
- Verification (Req 2.4): `GET /api/tools?agent=<alias>` lists only
  `id_<alias>__*` (plus `tool_search` with deferred loading).

### D1.4 Config writes without a restart (Req 2.6)
Today `threetched` `config.set` runs the CLI (writes the file only), then
`POST /admin/reload`, which returns 503 on the standalone gateway, so the
plugin restarts `threetched-gateway` (all agents drop in-flight turns).

New path, inside `crates/op-plugins/src/state_plugins/threetched.rs`, for
identity-agent keys only (`agents.<own alias>.*`, `mcp.servers` entry
`id_<own alias>`, `mcp_bundles.id_<own alias>`): `PUT /api/config/prop`
(`{path, value}`) on the loopback gateway, which saves to disk and swaps the
in-memory config (`persist_and_swap`). `/ws/chat` clones the live config per
connection (`ws.rs:336`), and the bridge opens one connection per turn, so
the next turn uses it. Other keys keep the current CLI + restart path.

Risk: ZeroClaw's reload banner says provider subsystems may need re-init.
Task 1 checks on a scratch agent that a `model_provider` change shows in the
next turn's `done.provider/model`. If it does not, the picker falls back to
the restart path and the requirement is reopened with the owner.

### D1.5 Provider authentication (task 1, 2026-12-06)
Owner (2026-12-06): the picker and the gateway must account for each
provider's authentication type. Task 1 ran the installed `threetched` 0.8.4
as a scratch gateway (loopback :18844, scratch config, no pairing) against a
local mock provider with dummy keys, one turn per profile family over
`/ws/chat`. What ZeroClaw sends natively:

| Family | Wire | Auth ZeroClaw sends | Other headers |
|---|---|---|---|
| `opencode` | `chat_completions`, `responses` | `Authorization: Bearer <api_key>` | none; `x-opencode-session` only if the profile sets `extra_headers` |
| `opencode`, no `api_key` | either | **no `Authorization` header at all**, and no error | the provider rejects the request |
| `anthropic` | Messages (`{uri}/v1/messages`) | `x-api-key: <api_key>` | `anthropic-version: 2023-06-01` |
| `anthropic`, setup token (`sk-ant-oat01-…`) | Messages | `Authorization: Bearer <token>` | `anthropic-beta: claude-code-…,oauth-…`; Claude Code system-prompt prefix |
| `custom` (OpenAI-compatible) | `chat_completions` | `Authorization: Bearer <api_key>` | none |

Consequences for the live config (`/var/lib/zeroclaw/config.toml`):
- The `opencode.go_*` and `anthropic.go_cp_route_*` profiles (dashboard,
  accountability, control_plane, cp_route_*) carry **no `api_key`**. The
  bridge's direct client worked because it read the key itself and added
  `x-opencode-session` (`runtime_agent_provider.rs`). Through `/ws/chat` they
  would send no credential. The host has no `threetched` daemon service to
  inject the key (`deploy/runit/threetched/run` does that, but only
  `threetched-gateway` is installed). `custom.cheaper_inference` also has no
  key.
- OpenCode Go refuses a request without `x-opencode-session`
  (MissingSessionID). The header is a sticky-routing and prompt-cache tag,
  not a conversation id and not an identity. The direct path
  (`runtime_agent_provider.rs`, `9fd09101`) sends 32 hex characters of
  SHA-256 of the caller trace, or of the agent alias when it has no trace.
- Decision (owner asked to resolve this, 2026-12-07): one opaque tag per
  existing catalog profile, shared by every agent pointed at it. ZeroClaw
  sends `extra_headers` only from the profile, and only from the compat and
  responses factories (`factory.rs` `apply_compat_options`,
  `build_responses_provider_if_requested`). A per-identity tag would mean a
  private copy of the profile, which duplicates the credential and is
  forbidden (Req 7.3, D5.1). Sharing the tag matches sharing the profile's
  key and model. The conversation stays ZeroClaw's session, which is already
  per identity and chat (D2.3). The release writes
  `extra_headers.x-opencode-session` from
  `/etc/op-dbus/secrets/opencode-session-<family>-<alias>` (32 lowercase hex
  characters, created once if absent, root-owned). It does not log the tag.
  Catalog profiles are not given a shared constant in git.
- The `anthropic` factory never reads `extra_headers`, so a tag on
  `anthropic.go_cp_route_qwen38_flash` or
  `anthropic.go_cp_route_claude_fable_51` (both `https://opencode.ai/zen/go`)
  would not be sent. Those profiles are not offered. No ZeroClaw patch.
  Task 13 may lift that only if a live call without the header succeeds.
- Keys and headers are written into profiles by the release through the
  sealed `threetched` config methods from the root-owned files under
  `/etc/op-dbus/secrets/` (Req 2.5), never by hand. A profile whose credential
  is absent is not offered by the picker (Req 7.6). The release step is
  `deploy/provisioning/identity-gateway-config.sh --apply`, one stock
  `threetched config patch` on stdin while nothing is listening on the
  gateway port. It is not a ZeroClaw source patch. Do not follow it with
  `PUT /api/config/prop`: that saves the running process's memory and drops
  `api_key` and `extra_headers` that exist only on disk. Task 13 starts the
  gateway once after the write. The session file name is
  `opencode-session-<family>-<alias>` with family `opencode`.
- OAuth classes in `/etc/op-dbus/model-providers.toml` (`openai` with
  `credential = "oauth"`) map to ZeroClaw auth profiles (`openai-codex`), not
  to an `api_key`; they are offered only when that auth profile exists.
  `credential = "off"` entries are never offered.
- The model_registry's listing auth (`none` / `bearer` / `x_api_key`) is
  separate from inference auth and is unaffected.

### D1.6 Agent memory (task 1, 2026-12-06)
After every successful `/ws/chat` turn ZeroClaw runs memory consolidation
(`ws.rs:1341`, `memory.auto_save`) with the gateway's **global default
provider**, not the agent's. In the scratch run every turn made a second,
non-streamed request to an unrelated profile, carrying the user message and
the answer, and wrote the result to the agent's memory backend. That is a
second per-turn store and an egress the identity did not choose (Req 3.9,
3.10). Identity agents therefore get `[agents.<alias>.memory] backend =
"none"` (as the live `control_plane`, `accountability` and `cp_route_*`
agents already have); with it the scratch turn made exactly one provider
request. The live `subsidiary_*` agent has `backend = "sqlite"` and the live
`dashboard` agent the default; both change in the release.

### D1.7 Task 1 results (scratch, 2026-12-06)
- With the live `dashboard` risk profile (`readonly`, `workspace_only`), an
  agent lists **50 built-in tools**, among them `shell`, `file_write`,
  `file_edit`, `cron_add`, `http_request`, `browser`, `spawn_subagent`,
  `delegate` and `model_switch`. Moving chat to `/ws/chat` without D1.3
  would offer all of them to the model on the host.
- `risk_profiles.identity_mcp_only` with the sentinel `allowed_tools` and
  those 50 names in `excluded_tools` lists **no tools**, and the turn's
  provider request carries no `tools`. The list is
  `builtin-tools-zeroclaw-0.8.4.txt` beside this design; the release
  regenerates it from the pinned binary.
- `PUT /api/config/prop` on `agents.<a>.model_provider` takes effect on the
  next connection with no reload or restart, for every family above (D1.4
  holds).
- Every family streamed three `chunk` frames before `done`; `done` carries
  `provider`, `model`, `full_response`, token counts and `cost_usd`.
- The scratch run used the installed (patched) binary, not an unpatched
  build; the patch changes only `?stateless_generation=1`, which these
  checks did not use.

## D2. Chat turn (`gateway-chat`, Req 3)

### D2.1 Method
`chat_sdk` gets one bridge method through `SdkCliKind.bridge_methods`
(`sdk_cli.rs:72`), so it is sealed with the plugin and served by the bridge,
not the CLI:

`chat_sdk.Turn`
- input: `{ chat_id: string (uuid), mode: ChatMode, message: string }`
  (`deny_unknown_fields`; max message length from the schema)
- output: `{ text: string, model: string, provider: string,
  input_tokens: u64, output_tokens: u64, tool_calls: u32,
  status: "complete" | "aborted" | "refused" | "error" }`
- side effect: `External` (provider egress), capability
  `cap.software.chat-sdk.turn@v1`, observation `obs.service.chat-sdk.turn@v1`.

### D2.2 Door
`container_ui_door.rs` `chat_turn` (line 777): replace the
`ai_sdk.generateText` call with `call_mounted("chat_sdk","Turn",{chat_id,
mode, message})`, where `message` is the text of the last user UIMessage
and `chat_id` is the AI SDK chat `id`. Earlier messages in the request are
ignored. `mode` comes from the picker selection in the request body.

### D2.3 Bridge arm
`runtime_chat.rs`: a `"chat_sdk"` arm for `Turn` (the CLI path keeps the
discovered methods). Steps:
1. `alias = chat_agent_alias(ctx, mode)` with the `chat_router` reads
   removed (agent existence is read from the gateway's
   `GET /api/config/prop?path=agents.<alias>`).
2. `session_id = "op-" + uuid_v5(NAMESPACE_OPDBUS_CHAT, identity_id ‖ chat_id)`
   — deterministic, nothing stored (Req 3.3).
3. JEV admits the user message (D4) before connecting.
4. Connect `ws://127.0.0.1:844/ws/chat?agent=<alias>&session_id=<id>`
   with subprotocol `zeroclaw.v1` (tokio-tungstenite, already a dependency).
   Wait for `session_start`; send `{"type":"message","content":message}`.
5. Map frames to `chat_stream` events (D2.4) until `done`, `error` or
   `aborted`. Return the output; the tracker writes the receipt.

New file `crates/op-grpc-bridge/src/gateway_chat.rs` holds the client and the
frame mapping; `runtime_chat.rs` only dispatches to it.

### D2.4 Streaming through 3tchedFS
`chat_stream.rs` today carries text (`delta`) plus step markers. It becomes
a buffer of typed UI message stream parts:

| Frame | Part |
|---|---|
| `chunk{content}` | `text-delta` |
| `thinking{content}` | `reasoning-delta` |
| `tool_call{id,name,args}` | `tool-input-available` `{toolCallId:id, toolName:name, input:args, dynamic:true, providerExecuted:true}` |
| `tool_result{id,output}` | `tool-output-available` |
| `done{…}` | `finish` with `messageMetadata {model, provider, input_tokens, output_tokens}` |
| `error{code}` | `error` with a fixed user-safe text per code (Req 3.6) |
| `aborted` | `abort` |
| `approval_request{request_id,tool}` | send `approval_response{decision:"deny"}`; emit `error` "unexpected approval request for <tool>" (Req 3.7) |
| `plan`, `history_trimmed` | dropped |

The door's `/api/chat` SSE reads the same buffer it reads today, so tokens
keep flowing through the mount. Fenced spec handling is in D7.

### D2.5 Cancellation
Door: when the SSE body is dropped, the door cancels the FUSE call (existing
cancel path). Bridge arm: on cancel, close the WebSocket; status `aborted`;
the tracker records an aborted receipt (Req 3.8).

### D2.6 No new records
No turn table, cursor or session map. The receipt (tracker
`ReceiptCompleted` → snowball append) is the record. Personal mode is
filtered where it is today (Req 3.9–3.10).

## D3. Identity MCP endpoint (`identity-mcp`, Req 4–5)

### D3.1 Where it runs
A new Axum listener in the host bridge on `127.0.0.1:<port>` (port from
`/etc/op-dbus/env/OP_IDENTITY_MCP_LISTEN`, default `127.0.0.1:8445`), route
`POST /identity-mcp/:alias`. Not on the 8090 door, not on the container door.
New file `crates/op-grpc-bridge/src/identity_mcp.rs`. It does not reuse the
retired `mcp_frontend.rs` (4829 lines, MutationEngine dispatch, external
clients); `mcp_frontend.rs` is left as is and is out of scope.

### D3.2 Protocol
Streamable HTTP, JSON responses only (no SSE stream needed). Methods:
`initialize` (answer the client's `2024-11-05`), `notifications/initialized`,
`tools/list`, `tools/call`, `resources/list`, `resources/read`, `ping`.
Anything else: JSON-RPC `-32601`. Implementation with `rmcp` 3.5 (already in
`Cargo.lock` via `_3tched-fs`) if its server side fits Axum without a second
listener; otherwise a small hand-written JSON-RPC handler.

### D3.3 Authentication and identity
- Header `x-opdbus-identity-mcp` compared in constant time with
  `/etc/op-dbus/secrets/identity-mcp-<alias>` (32 random bytes, hex). Wrong or
  missing → HTTP 401, nothing else read.
- `:alias` → identity: the same mapping `chat_agent_alias` uses, in reverse
  (`subsidiary_<uuid>` → that subsidiary; mode agents → the owner identity).
- The secret is created once, at identity provisioning, by the host
  provisioner, together with the agent entry (D1.3).

### D3.4 Tool list
- Source: the sealed catalog's methods for which the identity holds a grant
  (`load_capability_grants`), read with `read_manifest_pinned_catalog`.
- Name: `<plugin>__<method>` with `.`→`_` escaping as `_2e`; reversible
  (Req 4.4). ZeroClaw prefixes `id_<alias>__`.
- `inputSchema`: the method's sealed input schema, unchanged.
- `chat_sdk.Turn` and `threetched` config writes are excluded (no recursion,
  no self-reconfiguration from inside a turn).

### D3.5 Tool call
1. Decode name → `(plugin, method)`; unknown → tool error, no effect.
2. Find the identity's admitted `Running` `chat_sdk.Turn` in the tracker
   (Req 5.2). None → tool error `no running chat turn`, refusal recorded.
3. JEV admits the call (D4). Refused → tool error with JEV's reason.
4. `Runtime::call` as the identity, parent = that turn's operation, through
   the identity's own mount (`operations/<plugin>/<method>/call`), executed
   in the identity's container.
5. Result = the receipt's result as MCP `content` (`text` JSON). Uncertain
   outcome → `isError:true`, `outcome_unknown`, no retry (Req 5.4).

### D3.6 Resources (Req 4.6)
- `opdbus://ui/catalog` — the active json-render catalog (component list and
  props) from the sealed UI catalog the door already serves (`/api/schema`).
- `opdbus://chat/system-prompt` — `/etc/op-dbus/chatbot-system-prompt.md`.
Both listed in the server's `pinned_resources` so ZeroClaw puts them in the
agent's context.

## D4. JEV gate (`jev-gate`, Req 6)

One function, `jev::admit(ctx, subject, text) -> Admit | Refuse(reason)`,
called in-process (as `sdk-plugins-20261203` already does with
`jev::dispatch`) at two points: D2.3 step 3 (user message) and D3.5 step 3
(tool call: plugin, method, arguments). No final-answer check. The existing
`admit_answer` call after generation is removed. JEV's prompt is limited to
"appropriate, authorized, safe → admit/refuse + reason".

## D5. Picker surface (`picker-surface`, Req 7)

### D5.1 Declaration
`threetched`'s sealed schema gains a `ui_surfaces` entry (the `UiSurface`
shape from `llm_projection.rs:250`: path, name, schema, purpose) named
`chat.picker`, plus three bridge methods (bridge-served, like D2.1):

| Method | Input | Output | Effect |
|---|---|---|---|
| `PickerOptions` | `{}` | `{modes:[{id,label}], providers:[{ref,label,models:[…]}]}` | Read |
| `PickerSelection` | `{mode}` | `{mode, provider, model}` | Read |
| `PickerSelect` | `{mode, provider, model}` | `{mode, provider, model}` | Write (own agent only) |

- `modes`: the declared `ChatMode` values the caller may use.
- `providers`/`models`: ZeroClaw `providers.models` through the gateway's
  `GET /api/config/prop`.
- A model is not an agent field in ZeroClaw: `agents.<a>.model_provider` names
  a profile `model_providers.<type>.<alias>`, and the profile holds the model.
  So the options are the existing profiles (provider = type, model = the
  profile's model), and selecting one points the caller's agent at it. No
  profile is copied or edited, so no provider secret is duplicated and no
  shared profile changes (this ends the 2026-12-02 side effect where a
  subsidiary selection rewrote a shared profile's model). The OpenCode
  session tag is already on that profile (D1.5); selecting it does not mint
  another. A model with no
  profile is added by the owner as a new profile, not by the picker.
- `PickerSelect`: resolves the caller's own alias for `mode`, writes
  `agents.<alias>.model_provider` with D1.4. Refuses another alias and
  any shared `providers.*` key (Req 7.3). Skips the write when the value is
  already selected.

### D5.2 UI
`vendor/kiroween-ui/ui/src/lib/shell/ModelModePicker.svelte` and
`app/session.ts` read `threetched.PickerOptions` / `PickerSelection` and call
`PickerSelect`; every `chat_router` call is removed. The selected `mode` goes
in the `/api/chat` body (D2.2).

The owner named 3tched.com as the UI (2026-12-06). Its chat path
(`src/chat/door-chat-adapter.ts`, `native-routing.ts`,
`router-committed-route.ts`, `model-catalog.ts`, `chat-response-client.ts`)
moves the same way: options and selection through `threetched.Picker*`,
turns through `POST /api/chat` → `chat_sdk.Turn` instead of
`chat_response.submit_turn` / `get_turn_response`. Its control-plane admin
button (`control-plane-model.ts`, an elevated `chat_router.config_patch` of
another agent's `model_provider`) is removed; the owner changes that agent
with the `threetched` CLI.

## D6. The chatbot renders its interface (`chat-ui`, Req 8)

- No canvas component or pane. The page is one json-render root whose spec is
  the chatbot's latest rendered interface; `ChatPanel.svelte` stops drawing a
  message list and a side canvas.
- `Chat` + `DefaultChatTransport('/api/chat')` carry messages; body
  `{ id, messages, mode }` (the door reads only the last user message).
- The root spec is built with `buildSpecFromParts` over the latest assistant
  message's `data-spec` parts. Plain text with no spec renders as a catalog
  text element, so a text-only answer still shows.
- The message input and the picker are catalog elements the chatbot's spec
  places; a default spec (input + picker + text) is used until the first
  answer and whenever a spec fails to validate.
- Specs: the bridge emits text; the door's SSE writer runs the fenced-spec
  transform (a port of json-render's `createJsonRenderTransform`: lines inside
  a fenced `spec` block are JSON patches → `data-spec` parts; everything else
  passes through). Doing it in the door keeps one stream format for every
  client.
- Tool parts (`tool-input-available` / `tool-output-available`) are passed to
  the renderer as data; the chatbot's spec decides whether and how to show
  them.
- Regenerate/edit/branch controls removed.

## D7. `chat_router` removal (`chat-router-removal`, Req 9)

The inventory (task 11a) is `inventory-chat-router.md` beside this design:
every sealed method, its callers in odbus-verified and 3tched.com, and a
destination. No sealed method has a live caller without a destination.
Ordering constraints it found:
- `cron_gateway.rs` / `cron_observer.rs` reach ZeroClaw only through
  `ChatRouterRuntimeClient` and the runtime token; they need a token-less
  gateway client before task 12.
- 3tched.com still enters chat through `chat_response.submit_turn`, which
  authorizes `chat_router.Chat`; it moves in the same release (D5.2).
- The `core_persistence.rs` chat_router pin arms are deleted with the plugin;
  the two stale private chat_router heads in the bridge ledger are dropped in
  the release (drift report, 2026-12-06).

Removed (full list in the inventory):
- `crates/op-plugins/src/state_plugins/chat_router*.rs` and registration.
- `crates/op-grpc-bridge/src/{chat_router_runtime,chat_router_generation,
  generation_runtime,runtime_chat_generations,runtime_agent_provider}.rs`,
  `generation_jobs_tests.rs`, the `chat_router` arms in `runtime_chat.rs`,
  `sdk_model_reply`, `native_client`, `__opdbus_need_model` handling.
- op-web `chat_router` handlers and routes.
- UI calls in `vendor/kiroween-ui/ui` and 3tched.com (D5.2).
- `tools/ai-sdk-cli` provider wiring (`createOpenAICompatible` → `:844/v1`).
Reseal: `seal-plugins <new-catalog-dir>`, review the removal list
(`chat_router` only, plus any plugin ids the build legitimately drops),
keep the current catalog copy, then the normal release.

## Error handling

| Case | Result |
|---|---|
| Gateway not on loopback / unreachable | turn `error`, before effect |
| No agent for alias | turn `error` "no agent for this mode", before effect |
| JEV refuses user message | turn `refused`, no gateway connection |
| ZeroClaw `error` frame | turn `error`, fixed text per code |
| Browser cancels | WebSocket closed, turn `aborted` |
| MCP call without running turn | tool error, refusal recorded, no effect |
| MCP call refused by JEV | tool error with reason, no effect |
| MCP call outcome unknown | `isError`, `outcome_unknown`, no retry |

## Testing (run only on owner request, per AGENTS.md)

- Unit: frame→part mapping table (D2.4); session id derivation; tool-name
  escaping round trip; MCP auth (wrong/missing header); "no running turn"
  refusal; picker refuses another alias.
- Integration against a scratch ZeroClaw on loopback (disposable config dir):
  tool-less agent's `/api/tools`; one turn with one MCP tool call; a
  `model_provider` change visible in the next `done` without restart.
- Live acceptance after release: success criteria 1–7 in `requirements.md`.

## File changes summary

| File | Change |
|---|---|
| `vendor/threetched/build-threetched.sh`, `patches/0001-…`, `README.md` | remove patch |
| `deploy/config/threetched-runtime.toml` | `require_pairing=false`, deferred MCP loading |
| `deploy/runit/threetched*/run`, `deploy/lib/golden/build-golden.sh` | manifest without patches |
| `crates/op-grpc-bridge/src/gateway_chat.rs` | new: `/ws/chat` client + frame mapping |
| `crates/op-grpc-bridge/src/identity_mcp.rs` | new: per-identity MCP endpoint |
| `crates/op-grpc-bridge/src/chat_stream.rs` | typed UI parts |
| `crates/op-grpc-bridge/src/container_ui_door.rs` | `chat_sdk.Turn`; spec transform |
| `crates/op-grpc-bridge/src/runtime_chat.rs` | `chat_sdk.Turn` arm; chat_router arms removed; JEV points |
| `crates/op-plugins/src/state_plugins/chat_sdk.rs` | `Turn` bridge method |
| `crates/op-plugins/src/state_plugins/threetched.rs` | picker methods + surface; `PUT /api/config/prop` path |
| `crates/op-plugins/src/state_plugins/chat_router*.rs` and the D7 list | removed |
| `vendor/kiroween-ui/ui/src/lib/{app/ChatPanel.svelte,app/session.ts,shell/ModelModePicker.svelte}` | Turn body, picker, no chat_router |

## Security considerations

- The gateway has no token; its trust boundary is host loopback. A host
  process could drive any agent, but every tool reaches the system only
  through the identity MCP endpoint, which requires the identity's running,
  admitted turn (D3.5) and JEV — the turn is opened only through the door's
  WireGuard/OIA1/SID1 admission.
- MCP endpoint: loopback only, per-identity secret, constant-time compare,
  grants re-read per call, no external clients.
- Provider error bodies never reach the UI (D2.4).
- No provider secrets in the bridge after D7.

## Decisions (owner delegated to the implementer, 2026-12-06: "i trust your judgement")

1. Identity MCP listener on host loopback, `127.0.0.1:8445`, configurable by
   `/etc/op-dbus/env/OP_IDENTITY_MCP_LISTEN`. Task 1 confirms the port is
   free on the host before it is fixed in config.
2. New capabilities `cap.software.chat-sdk.turn@v1`,
   `cap.software.threetched.picker.read@v1`,
   `cap.software.threetched.picker.select@v1`. The grant change for each
   chatting identity is a prepared, reviewed step in the release (not
   applied by a build).
3. Fenced-spec transform in the container door (Rust), so every client gets
   one stream format.
