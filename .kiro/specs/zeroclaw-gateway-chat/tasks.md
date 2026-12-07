# Implementation Plan — `zeroclaw-gateway-chat` — V1

Implements `requirements.md` and `design.md` (both accepted 2026-12-06).
Branch `dev` only. HANDOFF task `zeroclaw-mcp-chat-20261206`.

Rules for every task:
- One Cargo process at a time; JEV owns Cargo routing; native target
  `x86_64-unknown-linux-gnu`. Commit and push to `dev` at the end of each task.
- Tests, Clippy and fmt run only on owner request (AGENTS.md). "Check" below
  means `cargo check -p <crate>` (a build), not a test run.
- Live steps (marked **LIVE**) are prepared and recorded but run only inside
  the release in task 12, never by an earlier task.
- No ZeroClaw patching, no hand edit of ZeroClaw's config, no provider call
  from the bridge, no new per-turn store.

## Phase A — gateway (`gateway-config`)

- [x] 1. Scratch-gateway checks (Req 1, 2, D1.3, D1.4) — done 2026-12-06,
  results in design D1.5–D1.7.
  - Ran the installed `threetched` 0.8.4 (patched; the patch only adds
    `?stateless_generation=1`, not used here) on loopback :18844 with a
    scratch config and a local mock provider with dummy keys. No owner key
    was used.
  - Confirmed: `require_pairing=false` accepts `/ws/chat` with no token;
    the live `dashboard` risk profile lists 50 built-in tools
    (`builtin-tools-zeroclaw-0.8.4.txt`); `identity_mcp_only` lists none;
    `PUT /api/config/prop` on `agents.<a>.model_provider` shows in the next
    connection's `done` frame with no reload, for `opencode`
    (chat/responses), `anthropic` (key and setup token) and `custom`.
  - Found: profiles without `api_key` send no credential; OpenCode needs
    `extra_headers` for `x-opencode-session`; per-turn memory consolidation
    calls the gateway's default provider unless the agent's memory backend
    is `none` (D1.5, D1.6). `127.0.0.1:8445` was not checked yet.

- [ ] 2. Unpatched build (Req 1.1, 1.5; D1.1)
  - `vendor/threetched/build-threetched.sh`: drop the patch variable, apply
    step and `patches` manifest field; `source.mode = "upstream"`.
  - Delete `vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`;
    update `vendor/threetched/README.md`.
  - `deploy/runit/threetched*/run`, `deploy/lib/golden/build-golden.sh`:
    accept the manifest without `patches`, refuse one with it.
  - Verify: the script emits `target/threetched-artifacts/threetched/{threetched,manifest.json}`
    and `manifest.json` has no `patches`.

- [x] 3. Runtime config, no token (Req 1.2–1.4; D1.2) — done 2026-12-07:
  `require_pairing = false`, `[mcp] deferred_loading`, and
  `risk_profiles.identity_mcp_only` are in the runtime config. The bridge
  no longer reads or sends a gateway pairing token. Loopback checks go
  through `gateway_loopback_addr`. The token file stays until task 13.
  `cargo check` was not run.
  - `deploy/config/threetched-runtime.toml`: `require_pairing = false`,
    `[mcp] deferred_loading = true`, `[risk_profiles.identity_mcp_only]`
    (sentinel `allowed_tools`, generated `excluded_tools` from task 1,
    `auto_approve = ["*"]`).
  - Bridge: remove every `THREETCHED_RUNTIME_TOKEN` read; loopback check on
    `THREETCHED_RUNTIME_ENDPOINT` (reuse `gateway_reload_addr`).
  - **LIVE** note for task 12: remove the token file from
    `/etc/op-dbus/secrets/`.
  - Verify: `cargo check -p op-grpc-bridge`; `rg THREETCHED_RUNTIME_TOKEN`
    finds nothing outside history.

- [x] 4. Config writes without restart (Req 2.5–2.6; D1.4) — done 2026-12-07
  in source, not checked with cargo, not live. `config.set` of
  `agents.<alias>.*`, `mcp.servers.id_<alias>.*`, or `mcp_bundles.id_<alias>.*`
  uses `PUT /api/config/prop` and does not reload or restart. Other keys,
  including `config.patch`, keep the CLI and the gateway restart.
  - `crates/op-plugins/src/state_plugins/threetched.rs`: identity-agent keys
    (`agents.<own alias>.*`, `mcp.servers` entry `id_<own alias>`,
    `mcp_bundles.id_<own alias>`) go through `PUT /api/config/prop` on the
    loopback gateway; other keys keep CLI + restart.
  - Verify: `cargo check -p op-plugins`.

- [x] 4a. Provider credentials and identity agent shape (Req 2.7–2.8; D1.3,
  D1.5, D1.6) — prepared 2026-12-07, not run. Not a ZeroClaw source patch:
  the OpenCode factory already sends `extra_headers`.
  - `deploy/provisioning/identity-gateway-config.sh` is the release step.
    Task 13 runs it with `--apply` only after the gateway is stopped. It
    feeds one JSON array to the stock `threetched config patch` and stops.
    It does not restart the gateway and does not call
    `PUT /api/config/prop` (that save would drop `api_key` and
    `extra_headers` that exist only on disk). Without `--apply` it only
    prints the aliases and secret paths.
  - For every existing `providers.models.opencode.*` profile that has a
    model, write its credential from `/etc/op-dbus/secrets/` and
    `extra_headers.x-opencode-session` from
    `/etc/op-dbus/secrets/opencode-session-opencode-<alias>`. Create that
    file once, if absent, as 32 lowercase hex characters, root-owned. Do
    not copy the profile and do not put the tag on an `anthropic` profile.
    `anthropic.go_cp_route_qwen38_flash` and
    `anthropic.go_cp_route_claude_fable_51` stay out of the picker.
  - `memory.backend = "none"`, `risk_profile = "identity_mcp_only"`, and
    `skill_bundles = []` for `dashboard`, `accountability`,
    `control_plane`, and any `subsidiary_<32 hex>` already in the config.
    The same patch creates `identity_mcp_only` (sentinel `allowed_tools`,
    the task 1 built-in list, `auto_approve = ["*"]`). `mcp_bundles` and
    `mcp.servers` stay for task 13.
  - Verify, not run: scratch gateway with the generated config lists no
    tools and makes one provider request per turn. `sh -n` on the script
    was run; the script itself was not.

## Phase B — tools (`identity-mcp`, `jev-gate`)

- [ ] 5. Identity MCP endpoint skeleton (Req 4.1–4.2; D3.1–D3.3)
  - New `crates/op-grpc-bridge/src/identity_mcp.rs`: loopback listener from
    `OP_IDENTITY_MCP_LISTEN` (default `127.0.0.1:8445`), `POST
    /identity-mcp/:alias`, header check against
    `/etc/op-dbus/secrets/identity-mcp-<alias>` (constant time), alias →
    identity mapping, `initialize`, `notifications/initialized`, `ping`,
    `-32601` for the rest. Start it from the bridge's server setup.
  - Verify: `cargo check -p op-grpc-bridge`.

- [ ] 6. Tool list and resources (Req 4.3–4.6; D3.4, D3.6)
  - `tools/list` from the sealed catalog filtered by the identity's grants;
    reversible names (`.`→`_2e`, `<plugin>__<method>`); input schemas as
    sealed; exclude `chat_sdk.Turn` and `threetched` config writes.
  - `resources/list`/`read`: `opdbus://ui/catalog`,
    `opdbus://chat/system-prompt`.
  - Serve, as `opdbus://ui/catalog`, the spec guidance the door's former
    `canvas_prompt` built: the ```` ```spec ```` fence format and the
    `json_render` `chat_canvas_profile` components with their props schemas
    (removed from the door in task 9; source at
    `06bf38df:crates/op-grpc-bridge/src/container_ui_door.rs`).
  - Verify: `cargo check -p op-grpc-bridge`.

- [ ] 7. Tool call through `Runtime::call`, with JEV (Req 5, 6; D3.5, D4)
  - `jev::admit(ctx, subject, text)` (admit/refuse + reason) in-process.
  - `tools/call`: decode name → find the identity's running `chat_sdk.Turn`
    in the tracker → JEV → `Runtime::call` as the identity with the turn as
    parent → receipt result as MCP content; uncertain → `isError`, no retry.
  - Verify: `cargo check -p op-grpc-bridge`.

## Phase C — chat turn (`gateway-chat`)

- [x] 8. `chat_sdk.Turn` method and gateway client (Req 3; D2.1, D2.3, D2.5) —
  done 2026-12-06: `chat_sdk.Turn` is a sealed bridge method and
  `gateway_chat.rs` runs one loopback `/ws/chat` turn with no token; check clean.
  - `crates/op-plugins/src/state_plugins/chat_sdk.rs`: `Turn` in
    `bridge_methods` (input/output per D2.1, cap
    `cap.software.chat-sdk.turn@v1`).
  - New `crates/op-grpc-bridge/src/gateway_chat.rs`: `/ws/chat` client
    (tokio-tungstenite, `zeroclaw.v1`), derived session id, send the one
    message, read frames to the end, close on cancel.
  - `runtime_chat.rs`: `chat_sdk`/`Turn` arm → JEV(user message) →
    `gateway_chat`; `chat_agent_alias` without `chat_router` reads.
  - Verify: `cargo check -p op-plugins -p op-grpc-bridge` (one Cargo run).
  - Result and deviations:
    - Effect class: the sealed `SideEffect` has only `read` and `mutation`, so
      Turn is `read` like the SDK commands (D2.1 says External). No path
      retries or replays a read on an unknown outcome or a timeout
      (`Runtime::call`, the pre-dispatch fallback of
      `invoke_fuse_with_checkpoint`, mounted `invoke`, the door), so a turn is
      never sent to ZeroClaw twice.
    - Agent existence reads `GET /api/config/prop?path=agents.<a>.model_provider`:
      the endpoint answers leaf properties only, so `path=agents.<a>` is
      always 404. Until task 3 the live gateway still requires pairing, and
      this check (subsidiary callers only) fails with HTTP 401.
    - The mode arrives with each request (D2.2). It is checked against
      `allowed_modes` before any effect, and the sled's personal filter reads
      that admitted mode (`chat_mode_policy::personal_chat_turn`), so a
      Personal turn reaches neither the sled nor its vectors (Req 3.10).
    - `chat_stream.rs` became the typed-part buffer and cancel signal here,
      because the client writes it. `ai_sdk` commands no longer publish a live
      view; their model replies arrive whole.
    - Any ZeroClaw `error` frame ends the turn with a fixed text per code. An
      `approval_request` is denied and ends the turn as `error` with
      "unexpected approval request for <tool>".
    - The receipt's `text` is the streamed answer (`complete`), the answer so
      far (`aborted`), or the user-safe reason (`error`).
    - JEV admission of the user message (D2.3 step 3) lands with task 7. JEV
      is off for the demo.

- [x] 9. Typed stream and door (Req 3.5–3.7, 8.3; D2.2, D2.4, D6 transform) —
  done 2026-12-06: the door's `/api/chat` makes one `chat_sdk.Turn` call and
  streams its typed parts as the AI SDK UI message stream; check clean.
  - `chat_stream.rs`: typed UI parts (table in D2.4), fixed error texts,
    approval auto-deny.
  - `container_ui_door.rs` `chat_turn`: call `chat_sdk.Turn` with the last
    user message, `chat_id`, `mode`; SSE writer emits the parts and runs the
    fenced-spec → `data-spec` transform.
  - Verify: `cargo check -p op-grpc-bridge`.
  - Result and deviations:
    - The typed parts, fixed error texts and approval auto-deny landed with
      task 8 (`chat_stream.rs`, `gateway_chat.rs`).
    - The door takes `id`, `mode` and the last user message's text parts from
      the request body (HTTP 400 without them). It forwards the live view's
      parts, with the answer text through `ui_render_stream` so spec lines
      become `data-spec` patches, and ends the stream from the receipt:
      `finish` with `{model, provider, input_tokens, output_tokens}`, `abort`
      or `error`. Text the live view missed comes from the receipt. The old
      path's `data-turn` and `data-replace` parts are gone.
    - D2.5 assumed an existing FUSE cancel path, but there was none: the door
      blocks in fsync, so RELEASE cannot fire, and interrupts are not handled.
      Added `CANCEL_CALL_IOCTL` (`_IO('3', 0x42)`) on the running call
      descriptor: `_3tched-fs` `fuse_fs.rs` (`LocalExecutor::cancel`, default
      unsupported) and `mounted.rs` (an `invoke_streaming` cancel flag; the
      progress poller asks once), and `runtime_fuse.rs` (to
      `chat_stream::cancel`). The door sets the flag when the browser goes
      away; the bridge closes the WebSocket and the receipt is `aborted`. A
      mount without the ioctl answers an error and the turn runs to its end.
      The release must ship the rebuilt 3tched-fs to every mount (host and
      containers), or cancel stays inert (task 13).
    - `canvas_prompt` cannot ride the turn, because `/ws/chat` carries only
      the user message (Req 3.4). Its guidance moves to the identity MCP
      endpoint's pinned `opdbus://ui/catalog` resource (task 6, D3.6); until
      then the agent gets no spec guidance.

## Phase D — picker and UI

- [ ] 10. Picker on `threetched` (Req 7; D5)
  - `threetched.rs`: `ui_surfaces` entry `chat.picker`; bridge methods
    `PickerOptions`, `PickerSelection`, `PickerSelect` (profiles as options;
    select points own agent's `model_provider` via task 4; skip unchanged).
  - Verify: `cargo check -p op-plugins -p op-grpc-bridge`.

- [ ] 11. Chatbot-rendered interface (Req 8; D5.2, D6)
  - `vendor/kiroween-ui/ui/src/lib/app/ChatPanel.svelte`: one json-render
    root from the latest answer's `data-spec` parts; default spec (input,
    picker, text); body `{id, messages, mode}`, with `id` from
    `crypto.randomUUID()` (`chat_sdk.Turn` takes a hyphenated UUID; the AI
    SDK's default `generateId()` is not one); no message list, no side
    pane, no regenerate/edit/branch.
  - `app/session.ts`, `shell/ModelModePicker.svelte`: `threetched.Picker*`
    only; input and picker as catalog elements.
  - Verify: `npm run build` in `vendor/kiroween-ui/ui` (svelte-check and
    vitest only on owner request).

- [ ] 11b. 3tched.com chat off `chat_router` and `chat_response` (Req 3.1, 7;
  D5.2; owner 2026-12-06: "the ui is 3tched.com")
  - `src/chat/door-chat-adapter.ts`, `native-routing.ts`,
    `router-committed-route.ts`, `model-catalog.ts`: options and selection
    through `threetched.Picker*`; turns through `POST /api/chat` with the
    AI SDK `DefaultChatTransport` (streamed parts), not
    `chat_response.submit_turn` / `get_turn_response`; the chat `id` is a
    hyphenated UUID, as in task 11.
  - Remove the control-plane admin `config_patch` path
    (`control-plane-model.ts`) and `chat_router` from
    `src/json-render/catalog/stream-plugins.ts`.
  - Verify: `npm run build` in 3tched.com.

- [ ] 11c. Token-less gateway client for cron (Req 1.3; D7)
  - `cron_gateway.rs`, `cron_observer.rs`: a loopback gateway HTTP client
    (no `ChatRouterRuntimeClient`, no `THREETCHED_RUNTIME_TOKEN`) for
    `/api/cron`, `/api/cron/{id}`, `/api/events`.
  - Verify: `cargo check -p op-grpc-bridge`.

## Phase E — removal and release

- [x] 11a. Inventory `chat_router` methods and callers before removal (Req 9; owner, 2026-12-06) — source
  inventory done 2026-12-06 (`inventory-chat-router.md`, design D7); the
  Cozo graph walk is still open because mounted Cozo calls return EACCES.
  - Runtime edges: Cozo system graph through 3tchedFS —
    `cozo.refresh_system_graph`, then `cozo.traverse_system_graph` /
    `query_system_graph_edges` from the `chat_router` plugin node and its
    method nodes (incoming and outgoing). The graph projects sealed plugin
    contracts and committed public state (`system_graph_projection.rs`), so
    it shows plugin-to-plugin and subsystem edges (e.g. `model_picker` →
    `model_registry`), not Rust call sites.
  - Code callers: `rg` over `crates/`, `vendor/kiroween-ui/`, `deploy/`,
    `tools/` for every `chat_router` method name, plus the gateway config's
    `cp_route_*` agents and who writes them.
  - Output: a table in `design.md` D7 — method → callers (graph and source) →
    destination (`threetched`, ZeroClaw native, or dropped with reason).
    Anything with a live caller and no destination blocks task 12.
  - Also inventory `cron_gateway.rs` / `cron_observer.rs`: the cron plugin
    reaches ZeroClaw through `ChatRouterRuntimeClient` and its bearer token,
    so it needs a new gateway client before removal (found 2026-12-06).
  - Graph freshness comes from `.kiro/specs/system-graph-refresh/`
    (automated refresh as the control-plane chatbot); run 11a after it.
  - Known constraint (2026-12-06): writing `operations/cozo/*/call` on the
    host view `/run/mounts/3tchedFS` as `jeremy` returns `EACCES` even though
    the file is mode `rw` for `jeremy`; the call must be made from an admitted
    identity's mount. The graph was last confirmed stale on 2026-10-06
    (`SIGNALS.md`, OD-99), hence the refresh first.

- [ ] 12. Remove `chat_router` (Req 9.1–9.4; D7)
  - Remove the D7 inventory (`rg -l chat_router` at start of task, listed in
    the commit), `sdk_model_reply`, `native_client`, `__opdbus_need_model`,
    `tools/ai-sdk-cli` provider wiring, op-web handlers/routes.
  - Verify: `cargo check --workspace` (explicit workspace build for this
    task); `rg chat_router crates/ vendor/kiroween-ui/` empty except
    historical docs.

- [ ] 13. Release (Req 1, 9.5–9.6) — **LIVE**, normal release path only
  - `CXXFLAGS="-include cstdint" cargo build --workspace --release`.
  - `seal-plugins <new-catalog-dir>`; review the removal list (`chat_router`
    only, plus any id the build drops on purpose); keep a copy of the current
    catalog.
  - Prepared live changes, recorded in HANDOFF before activation: gateway
    stopped, then `deploy/provisioning/identity-gateway-config.sh --apply`
    (task 4a), then the gateway started once. Do not call
    `PUT /api/config/prop` between that write and the new process. Gateway
    token file removed; `OP_IDENTITY_MCP_LISTEN` in `/etc/op-dbus/env/`;
    per-identity secrets `identity-mcp-<alias>` and agent entries (D1.3) for
    each chatting identity (host provisioner); grants for the three new caps
    (smallest set: each chatting identity, own agent only).
  - Ship the rebuilt 3tched-fs to every mount (host and containers): an older
    mount refuses the chat cancel ioctl (task 9), and a cancelled turn then
    runs to its end.
  - `OP_PERSISTED_CATALOG_SOURCE=<new-catalog-dir> ./activate-golden.sh`
    detached with a receipt log.
  - Verify after activation: live and persisted catalogs match and have no
    `chat_router`; gateway on loopback only with no token; requirements
    success criteria 1–7 from a container UI.

- [ ] 14. Close out
  - HANDOFF row → DONE with release id, rollback id, results; dated
    Handoff entry; `SIGNALS.md` rows for anything surprising; mark
    `ai-sdk-door-adapter` and `chat-canvas-ui` superseded where this spec
    says so.
