# Requirements Document — Chat through the ZeroClaw gateway, tools through a per-identity MCP endpoint — V1

Status: ACCEPTED (owner answers and "i trust your judgement", 2026-12-06). Nothing here authorizes a seal, reseal,
grant change, live config edit, service restart or release.

Spec id: `zeroclaw-gateway-chat`
Spec home: `.kiro/specs/zeroclaw-gateway-chat/`
HANDOFF task: `zeroclaw-mcp-chat-20261206`

Source material:
- Owner voice call and chat corrections, 2026-12-05/06 (quoted under each
  requirement where they decide it).
- Research report `reports/ZeroClaw gateway vs MCP tool calling.md` and its
  notes in `research_notes/ZeroClaw gateway vs MCP tool calling/` (pinned
  ZeroClaw v0.8.4, commit `a56c345d`, read from source; nothing run).
- AGENTS.md "MCP retired", and its exception recorded 2026-12-06 (`87d0fdd7`).
- Patch review of `vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`
  (HANDOFF row `zeroclaw-mcp-chat-20261206`).

Related specs. This spec replaces the chat path they describe where it says
so; otherwise they stand:
- `.kiro/specs/ai-sdk-door-adapter/` — chat as one `threetched.agent` call.
  Superseded for the chat turn by Requirements 1–3.
- `.kiro/specs/mcp-door-adapter/` — external MCP door. Not revived. The
  per-identity endpoint here (Requirement 4) is internal to the gateway and
  serves no external client.
- `.kiro/specs/identity-chat-interface/` Requirement 34 — sole ingress
  (`Runtime::call`), tracker before egress, receipt plus sled append as one
  action. Every requirement here keeps it.
- `.kiro/specs/chat-canvas-ui/` — superseded where it describes a canvas
  beside a chat: there is no canvas; the chatbot's interface is what it
  renders (Requirement 8).

## Introduction

Chat today reaches model providers through `chat_router`: the bridge reads
provider secrets from the sealed `chat_router` schema and calls providers over
its own HTTPS stack (`runtime_agent_provider.rs`), or through ZeroClaw's
patched one-prompt `?stateless_generation=1` mode. The `chat_router` plugin
has failed every native op since 2026-12-03 and its pin blocks reseals.

The owner's direction:
1. Remove `chat_router` entirely. Chat reaches providers the way ZeroClaw
   does, through ZeroClaw's own provider connection.
2. Rebuild chat on the Vercel AI SDK and Chat SDK, with tokens streaming
   through 3tchedFS.
3. The mode, provider and model pickers are a surface in the schema, shown in
   the UI.
4. No ZeroClaw patching: "it should work the same way for any client through
   gateway mode".
5. ZeroClaw is the MCP client for tools; the MCP server is ours, one per
   identity (owner chose ZeroClaw MCP over the AI SDK MCP client).
6. No gateway token: the WireGuard key, OIA1 and SID1 already authenticate.
7. Every turn already has a receipt in the snowball; do not add another.
8. JEV only decides whether each message is appropriate, authorized and safe.
9. There is no canvas. The chatbot's interface is the canvas: the chatbot
   renders its own interface, and the user can say "render a view of …"
   (owner, 2026-12-06; also 2026-11-22: "the chatbot is the canvas … not a
   separate canvas next to a chat").

## Capability map

| Module id | Responsibility | Depends on |
|---|---|---|
| `gateway-config` | ZeroClaw runs unpatched, loopback only, no pairing token; per-identity agents with no built-in tools and exactly their own MCP bundle | — |
| `identity-mcp` | Bridge MCP endpoint per identity agent; tools from the identity's sealed 3tchedFS namespace; calls admitted through `Runtime::call` | `gateway-config` |
| `gateway-chat` | Bridge as an ordinary `/ws/chat` client; one sealed chat-turn call per user message; frames streamed through 3tchedFS to the door | `gateway-config`, `identity-mcp` |
| `jev-gate` | JEV admission per message: user turn, each tool call, final answer | `gateway-chat`, `identity-mcp` |
| `picker-surface` | Mode, provider and model as a declared schema surface | `gateway-config` |
| `chat-ui` | The chatbot renders its own interface from json-render specs in the stream; AI SDK / Chat SDK carry it | `gateway-chat`, `picker-surface` |
| `chat-router-removal` | Remove `chat_router`, its bridge paths and the ZeroClaw patch | all of the above working |

Build order: `gateway-config` → `identity-mcp` → `gateway-chat` → `jev-gate`,
`picker-surface` → `chat-ui` → `chat-router-removal`. All of it ships in one
normal release (not the Duet picker deploy).

## Assumptions

These fill gaps in what the owner said. Correct any that are wrong.

- A1. "The three other auth mechanisms" are the WireGuard key (the container
  is the identity), OIA1 and SID1, all checked at the door before a turn
  reaches the bridge.
- A2. "Regular roll drop" means the normal release path
  (`./activate-golden.sh`, btrfs send/receive), not the Duet picker deploy.
- A3. Mode selects the ZeroClaw agent, as `chat_agent_alias` does today
  (`runtime_chat.rs:1531`): `control_plane`, `accountability`, `dashboard`,
  or a subsidiary's own `subsidiary_<uuid>` agent.
- A4. The model choice is per agent in ZeroClaw. `/ws/chat` carries no model
  field, so a per-conversation model is deferred (see Out of Scope).
- A5. The json-render specs travel as fenced spec text in the answer, not as
  tool arguments: ZeroClaw sends `tool_call` arguments whole, so a spec in a
  tool argument would not stream.
- A6. The bridge on the host is the only `/ws/chat` client. Nothing else on
  the host connects to `127.0.0.1:844`.

## Glossary

- **Gateway**: the `threetched` executable (ZeroClaw v0.8.4) running
  `gateway start` on `127.0.0.1:844`.
- **Identity agent**: the ZeroClaw agent a verified identity and mode resolve
  to (A3).
- **Identity MCP endpoint**: the bridge-served MCP server bound to one
  identity agent.
- **Chat turn**: one user message, from the door request to the `done` frame,
  admitted as one sealed method call.
- **Receipt**: the tracker's `ReceiptCompleted` record, appended to the
  snowball ledger (AGENTS.md, Ingress).
- **Frame**: a `/ws/chat` server message: `session_start`, `chunk`,
  `thinking`, `tool_call`, `tool_result`, `approval_request`, `done`,
  `error`, `aborted`, `plan`, `history_trimmed`.

## Requirements

### Requirement 1: Unpatched gateway, no token (`gateway-config`)

**User Story:** As the owner, I want ZeroClaw to work for us the way it works
for any gateway client, so that we carry no fork and no second credential.

#### Acceptance Criteria

1. The release SHALL build `threetched` from the pinned upstream source with
   no patches. `vendor/threetched/build-threetched.sh` SHALL NOT apply
   `0001-native-stateless-lungs-admission.patch`, and the emitted manifest
   SHALL NOT carry `patches.native_generation_sha256`.
2. The runtime config SHALL set `[gateway] require_pairing = false`,
   `host = "127.0.0.1"`, `allow_public_bind = false` and
   `allow_remote_admin = false`.
3. The bridge SHALL NOT read or send `THREETCHED_RUNTIME_TOKEN`, and no file
   under `/etc/op-dbus/` SHALL hold a gateway pairing token.
4. IF the gateway is found listening on any address other than loopback THEN
   the bridge SHALL refuse to open chat turns and report the listener.
5. The `threetched` runit service SHALL verify the unpatched manifest (commit,
   binary digest, version) before exec, as it does today for the patched one.

### Requirement 2: Identity agents without built-in tools (`gateway-config`)

**User Story:** As an identity, I want my agent to act only through my own
tools, so that nothing runs on the host on my behalf.

#### Acceptance Criteria

1. Each identity agent SHALL have its built-in tools removed by config:
   a sentinel `allowed_tools` entry that matches no tool, plus
   `excluded_tools` naming every built-in and skill tool. An empty
   `allowed_tools` SHALL NOT be used (it means "no limit").
2. Each identity agent SHALL have `skill_bundles = []`, no `delegates`, and
   `mcp_bundles` naming exactly its own identity MCP endpoint.
3. Each identity agent's own MCP tools SHALL be auto-approved in ZeroClaw, so
   ZeroClaw's approval prompt is not a second gate (Requirement 6 is the
   gate).
4. WHEN the config is applied THEN `GET /api/tools` for that agent SHALL list
   only `<server>__<tool>` names from its own endpoint. This is the check
   that a tool-less agent builds and runs.
5. Agent and MCP entries SHALL be written through the sealed `threetched`
   plugin's config methods, never by editing the config file by hand.
6. A config write for one identity (agent, MCP entry, provider/model
   selection) SHALL NOT restart the shared gateway or drop another
   identity's in-flight turn.
7. Each identity agent SHALL have `memory.backend = "none"`, so ZeroClaw
   makes no per-turn memory-consolidation request to another provider and
   keeps no second per-turn store (task 1 finding, design D1.6).
8. Every provider profile an identity agent can be pointed at SHALL carry
   the credential its family authenticates with (`api_key` for Bearer or
   `x-api-key`, an auth profile for OAuth), written by the release through
   the sealed `threetched` config methods from the root-owned secret files
   (owner, 2026-12-06: account for each provider's authentication type;
   design D1.5).
9. An OpenCode profile (URI host `opencode.ai` or `*.opencode.ai`) whose
   family factory sends `extra_headers` SHALL carry one
   `x-opencode-session` value: 32 lowercase hex characters, one tag for
   that profile, read from `/etc/op-dbus/secrets/` and generated once when
   the file is absent. Agents that select the profile share the tag. The
   tag SHALL NOT identify an identity, and the picker SHALL NOT copy the
   profile to give an identity its own (Requirement 7.3). A family that
   does not send `extra_headers` SHALL NOT be offered for a profile on
   that host (design D1.5).

### Requirement 3: Bridge as a `/ws/chat` client (`gateway-chat`)

**User Story:** As a chat user, I want my message answered by my agent with
tokens appearing as they are generated, so that chat feels live.

#### Acceptance Criteria

1. WHEN the door receives `POST /api/chat` THEN it SHALL make exactly one
   sealed chat-turn call, a method on the `chat_sdk` plugin (owner,
   2026-12-06), through the identity's 3tchedFS mount, entering
   `Runtime::call` as that identity. No other path SHALL start a turn.
2. The bridge SHALL resolve the agent alias from the verified identity and the
   selected mode (A3). The client SHALL NOT be able to name an agent.
3. The ZeroClaw `session_id` SHALL be derived deterministically from the
   identity and the chat id. The bridge SHALL store no mapping for it.
4. The bridge SHALL send only the new user message as
   `{"type":"message","content":…}`. ZeroClaw's session store SHALL be the
   conversation history; the bridge SHALL NOT resend earlier messages.
5. WHILE a turn runs, the bridge SHALL map frames to the AI SDK UI message
   stream and write them through the turn's 3tchedFS progress
   (`chat_stream`) to the door:
   - `chunk` → `text-delta`;
   - `thinking` → `reasoning-delta`;
   - `tool_call` → tool input part (dynamic, provider-executed);
   - `tool_result` → tool output part;
   - `done` → `finish`, with tokens, model and provider;
   - `error` → `error`;
   - `aborted` → `abort`.
6. The `error` text sent to the UI SHALL be user-safe. Provider response
   bodies in ZeroClaw `error` frames SHALL NOT be forwarded verbatim (the
   patch's redaction is gone).
7. IF an `approval_request` frame arrives THEN the bridge SHALL deny it and
   report the tool name, because Requirement 2.3 makes it unexpected.
8. WHEN the browser cancels the request THEN the bridge SHALL close the
   WebSocket and the turn SHALL end with an aborted receipt.
9. The turn's receipt SHALL be the existing tracker receipt appended to the
   snowball. This spec SHALL add no other per-turn record or store.
10. Personal-mode turns SHALL NOT be vectorized (owner, 2026-12-06: "as long
    as it is not vectorized"). The host identity sled is the other modes:
    they are appended, vectorized at session end, and that per-session
    ledger is then cleared. A personal turn is decided from the admitted
    request mode, filtered inline, and never appended to that sled or its
    vectors. Its store is the identity volume's Cozo database at
    `memory/cozo` (RocksDB-backed, no vector index), the existing
    personal-mode rule; this spec does not build that store. ZeroClaw's own
    memory, which embeds, is off for identity agents (2.7). ZeroClaw's
    session store keeps the conversation for context and is not vectorized.

### Requirement 4: Per-identity MCP endpoint (`identity-mcp`)

**User Story:** As an identity, I want my agent's tools to be my own sealed
methods, run in my container, so that the model can do anything I am allowed
to do and nothing else.

#### Acceptance Criteria

1. The bridge SHALL serve one MCP endpoint per identity agent over the MCP
   `http` transport, on host loopback only. It SHALL be listed in exactly one
   agent's bundle.
2. ZeroClaw SHALL authenticate to the endpoint with a per-identity static
   header. The secret SHALL live in `/etc/op-dbus/secrets/`, one file per
   identity.
3. `tools/list` SHALL be generated from that identity's sealed 3tchedFS
   namespace (`operations/<plugin>/<method>`) and limited to methods the
   identity holds grants for. Input schemas SHALL come from the sealed
   `PluginSchema`, with no second copy.
4. Tool names SHALL map one to one to `<plugin>.<method>` within MCP's
   name rules. The mapping SHALL be reversible without a lookup table.
5. Because the tool count is large, the agent SHALL use ZeroClaw
   `mcp.deferred_loading`, so the prompt carries names and the model fetches
   schemas with `tool_search`.
6. The endpoint SHALL expose the json-render component catalog and
   `/etc/op-dbus/chatbot-system-prompt.md` as pinned resources, because
   `/ws/chat` cannot carry a system prompt.

### Requirement 5: Tool calls run as the identity (`identity-mcp`)

**User Story:** As the owner, I want every tool call admitted and receipted
like any other call, so that MCP is not a second way in.

#### Acceptance Criteria

1. WHEN `tools/call` arrives THEN the endpoint SHALL enter `Runtime::call` as
   the endpoint's identity, through the tracker, and SHALL execute only in
   that identity's own container.
2. The endpoint SHALL accept a call only WHILE the tracker holds an admitted
   `Running` chat turn for that identity. IF none is running THEN it SHALL
   refuse the call before any effect, and record the refusal.
3. Each tool call SHALL be recorded against that chat turn and SHALL return
   the bridge receipt's result. A local write is not success.
4. IF a tool call's outcome is uncertain THEN the endpoint SHALL report it as
   uncertain and SHALL NOT retry it.
5. The endpoint SHALL serve no client other than the gateway. It SHALL NOT
   re-enable the bridge's public `/mcp`, `3tched-fs mcp`, router MCP bundles
   or cognitive/compact MCP.

### Requirement 6: JEV admits messages, nothing else (`jev-gate`)

**User Story:** As the owner, I want JEV to decide only whether each message
is appropriate, authorized and safe.

#### Acceptance Criteria

1. JEV SHALL check the user message before the turn reaches the gateway and
   each tool call before it executes. There is no check of the final answer
   after it has streamed (owner, 2026-12-06: "what is the point of checking
   if it is after?").
2. JEV's verdict SHALL be admit or refuse, with a reason. JEV SHALL NOT grade
   answer quality, choose a model or provider, rewrite content, or steer the
   tool loop.
3. IF JEV refuses a user message THEN the turn SHALL end before any provider
   egress, with a refused receipt.
4. IF JEV refuses a tool call THEN the endpoint SHALL return a refusal result
   to ZeroClaw without executing it.

### Requirement 7: Mode, provider and model as a schema surface (`picker-surface`)

**User Story:** As a chat user, I want to choose mode, provider and model from
pickers the schema declares, so that the UI never invents its own options.

#### Acceptance Criteria

1. The pickers SHALL be declared as a UI surface in the sealed `threetched`
   plugin schema (owner, 2026-12-06). There SHALL be exactly one picker. Every option and setter SHALL be a
   declared method.
2. Providers and models SHALL be read from ZeroClaw's own config
   (`providers.models`) through the sealed `threetched` plugin.
3. Setting a provider and model SHALL point only the caller's own identity
   agent's `model_provider` at an existing ZeroClaw provider profile (which
   holds the model), through the sealed `threetched` plugin. No caller SHALL
   change, copy or create a shared profile through the picker.
4. Mode SHALL be one of the declared chat modes and SHALL choose the agent
   (A3). Personal mode SHALL keep its ledger exclusion.
5. The UI SHALL render the pickers only from the declared surface. Every
   visible element SHALL be in the active json-render catalog.
6. The picker SHALL offer only profiles whose credential is present for
   their family's authentication type (D1.5); a profile without one, or a
   provider whose `credential` is `off`, SHALL NOT be offered. A profile
   on `opencode.ai` whose family does not send `extra_headers` SHALL NOT
   be offered (Requirement 2.9).

### Requirement 8: The chatbot renders its own interface (`chat-ui`)

**User Story:** As a user, I want to tell the chatbot "render a view of X" and
have its interface become that view as it streams, so that the chatbot is the
interface and not a pane beside one.

#### Acceptance Criteria

1. There SHALL be no canvas component, canvas pane or canvas state. What the
   user sees is what the chatbot renders.
2. The UI SHALL use the AI SDK `Chat` with `DefaultChatTransport` to the
   container door's `/api/chat`, in Svelte/SvelteKit with json-render's Svelte
   renderer only. `Chat` is the transport and message model, not a fixed
   chat layout.
3. Fenced spec text in an answer SHALL become `data-spec` parts, and the
   rendered interface SHALL update as the spec streams. Plain answer text is
   rendered as a catalog text element.
4. The chatbot SHALL be able to render any layout the active json-render
   catalog allows, including replacing its whole interface. The only fixed
   elements are the message input and the picker (Requirement 7), and they
   too SHALL be catalog elements.
5. A follow-up such as "make that a table" SHALL work from ZeroClaw's history
   alone. The UI SHALL keep no separate interface state store.
6. Tool calls and results SHALL be available to the renderer from the
   stream's tool parts; how they are shown is part of what the chatbot
   renders.
7. Regenerate, edit and branch SHALL NOT be offered (ZeroClaw has no rewind).

### Requirement 9: Remove `chat_router` (`chat-router-removal`)

**User Story:** As the owner, I want `chat_router` gone, so that there is one
chat path and one provider connection.

#### Acceptance Criteria

1. The `chat_router` plugin, its state plugin files, its bridge paths
   (`chat_router_runtime.rs`, `chat_router_generation.rs`,
   `generation_runtime.rs`, `runtime_chat_generations.rs`,
   `runtime_agent_provider.rs` and their tests), its op-web handlers and
   routes, and every UI call to it SHALL be removed.
2. No code SHALL read provider secrets from a sealed plugin schema or call a
   provider over HTTPS from the bridge.
3. The catalog removal SHALL be reviewed before the reseal, with a
   recoverable copy of the current catalog kept.
4. The `ai_sdk` / `chat_sdk` CLI loop (`__opdbus_need_model`,
   `sdk_model_reply`) SHALL be removed or replaced by Requirement 3. No path
   SHALL call a provider outside ZeroClaw.
5. WHEN the release is activated THEN the live and persisted catalogs SHALL
   match and contain no `chat_router` blob.
6. There SHALL be one release path, the normal release. The Duet picker
   deploy and its `chat_router` pin `50623d1e…` are retired (owner,
   2026-12-06: "there should only be one").

## Success criteria

1. From a container UI, a message streams its first token within the same
   time as today's gateway turn, through 3tchedFS, with one receipt in the
   snowball.
2. "Render a view of …" turns the chatbot's interface into that view as
   tokens arrive, and a follow-up edit of it works.
3. A tool call runs in the caller's container and appears in that turn's
   receipt. The same call with no running turn is refused before effect.
4. An identity's agent lists only its own tools. Calling another identity's
   endpoint with the wrong header is refused.
5. `rg chat_router crates/ vendor/kiroween-ui/` finds nothing but historical
   docs. The bridge has no provider HTTPS code.
6. `threetched` is built with no patch, listens only on loopback, and runs with
   no pairing token.
7. Changing provider/model in the picker changes only the caller's agent and
   is read back by the next turn's `done` frame.

What must NOT change: identity minting and injection, the door's admission,
`Runtime::call` as the sole ingress, the tracker as the gate before egress,
and personal-mode exclusion.

## Boundaries

- Always: one way in (`Runtime::call`); receipts as the proof; schema only
  from the sealed catalog; secrets one file each in `/etc/op-dbus/secrets/`;
  Svelte + json-render only; commit with the `dev` branch policy.
- Ask first: the reseal and its removal list; any grant change (new MCP or
  picker capabilities); the release activation; the gateway config change on
  the live host.
- Never: patch ZeroClaw; expose the MCP endpoint off loopback or to any
  client but the gateway; call a provider from the bridge; add a per-turn
  store; let JEV judge quality; hand-edit ZeroClaw's config file.

## Out of Scope (Deferred)

- Per-conversation model. ZeroClaw holds the model per agent; needs an
  upstream feature or one agent per conversation.
- Regenerate, edit and branch. Needs a rewind in ZeroClaw.
- ZeroClaw nodes (`/ws/nodes`). Node tools are not wired into the agent loop
  in v0.8.4 or upstream main.
- Prompt-based tool parsing in the AI SDK (`@ai-sdk-tool/parser`). Not needed
  with ZeroClaw's native tool calling.
- An MCP server inside the container. Needs the OpenFlow container route,
  which is not built.

## Open questions — answered 2026-12-06

1. Chat-turn method: a method on `chat_sdk`.
2. Picker surface: the `threetched` plugin schema.
3. JEV on the final answer: dropped; checking after it streamed has no point.
   JEV checks the user message and each tool call before effect.
4. Gateway reload: owner did not know. Source answer (ZeroClaw v0.8.4): the
   live service is `threetched gateway start` (standalone), so
   `POST /admin/reload` returns 503 and today's `threetched` plugin restarts
   `threetched-gateway`, dropping every agent's in-flight turn for about a
   second (commit `3fce3fad`). The gateway's own `PUT /api/config/prop`
   saves to disk and swaps the in-memory config with no restart
   (`api_config.rs` `persist_and_swap`), and `/ws/chat` builds its agent from
   the live config per connection (`ws.rs:336`). Requirement 2.6 follows; the
   design uses that path. Whether provider changes apply without a subsystem
   re-init is checked on a test agent first.
5. One release path and one picker; Duet retired.
