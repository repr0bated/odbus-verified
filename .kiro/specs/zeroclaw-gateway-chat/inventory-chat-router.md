# chat_router removal inventory (task 11a)

Produced 2026-12-06 by a read-only scout over odbus-verified `dev` (c195c787) and 3tched.com `dev` (beafc54). The Cozo system-graph walk is still open: every mounted Cozo call returned EACCES on 2026-12-06 (see `~/plugin-blob-schema-drift-20261206.md`).

Sealed blob: `/var/lib/opdbus/plugin-blobs/chat_router.e0f972624410d7c6.blob` (2.3MB). `opblob inspect` and the Cozo system-graph walk did not run: this agent has no shell, and the spec already records that a host-view Cozo call returns `EACCES`. Method names below are the blob’s embedded `operation/method/chat_router/*.proto` file list plus the JSON schema in that blob. They match the 36 methods inserted in `chat_router_schema_from_state` (`crates/op-plugins/src/state_plugins/chat_router.rs` around 1889–2274) and `generation::declare_methods`. No sealed method is named `judge`, `complete_text`, `apply_own_agent_route`, or `get_own_agent_route_access`.

`dispatch_chat_router_method` only runs the synchronous catalog reads and the selection/role writes. `Chat`, both config families, catalog binding, `get_own_agent_route`, and the six generation methods return “requires admitted native bridge dispatch” and actually run in `MutationEngine::dispatch_chat_router_owned` and `runtime_chat.rs`.

Caller lines are non-test unless marked. Tests are grouped at the end of each row.

### Methods

| Method | Live callers | Destination | Reason |
|---|---|---|---|
| `Chat` | Bridge: `mutation_engine.rs` (~5750, mode route + `control_plane_routing::complete`), `runtime_chat.rs` (~376 `complete`), `runtime_chat_conversations.rs:505` and `:862` (authorize before `chat_response` generation), `runtime_chat_ctl.rs:92` (`ctl_plane_chatbot.Chat` → `call_nested`), `specialist.rs:417` (`provider_only`), `agent_runs.rs:66` (`chat_under_guard`). HTTP: `op-web/.../handlers/chat_router.rs:202` via `routes/mod.rs:75` `/api/chat`, `:80` `/api/chat/stream`, `:89` `/api/threetched/chat`, `:93` stream, `:226` `/api/llm/chat`, `:239` `/api/openclaw/chat`, `:256` `/api/assistant/chat`, `:312` `/v1/chat/completions`. Tool list: `deploy/config/op-mcp-door/mcp-toolsets.json.example:783`. 3tched.com does not call `Chat`; it calls `chat_response.submit_turn`, which authorizes this method. | `chat_sdk.Turn` over ZeroClaw `/ws/chat` (D2) | One chat path. Internal completers (control-plane, specialist, agent runs, chatbot `Chat`) use that same gateway, not a second provider client. |
| `start_generation`, `get_generation_job`, `get_generation_jobs`, `cancel_generation`, `delete_generation_job`, `recover_generation_jobs` | `generation_jobs_dispatch.rs:316–435`, `runtime_chat_generations.rs:58–349`, `runtime_chat.rs:172` (`large_language_model.stream_generate` → `call_nested` `start_generation`). Planner: `large_language_model_methods.rs:40`. Tests: `generation_jobs_tests.rs`, `owned_method_task_tests.rs:202`. | Drop | D2.6 keeps no job store. Streaming and cancel move to the Turn stream (D2.4–D2.5). Drop `large_language_model.stream_generate` with them. |
| `SetSelection` | `exchange_point.rs:193` (subsidiary door fields `provider_id`/`model_id`), `runtime_chat.rs:479` and `:573`, `mutation_engine.rs:5901`. 3tched.com declares the cap in `door-chat-adapter.ts:67` but `selectRoute` does not call it. Tests: `mcp_frontend.rs:4521`, `door-chat-adapter.test.ts`. | `threetched.PickerSelect` (D5) | Writes the caller’s own `agents.<alias>.model_provider`. `exchange_point` must send `PickerSelect`, not this method. |
| `SetProvider`, `SetModel` | `runtime_chat.rs:540` and `:557`, `mutation_engine.rs:5901`. Schema `field_writes` bind `selected_provider` / `selected_model` to these (`chat_router.rs` ~2096). No UI caller. | Drop as door methods; selection is `PickerSelect` | No product caller. Generic field writes die with the plugin. |
| `apply_catalog_model_binding`, `resolve_catalog_model_binding` | 3tched.com `native-routing.ts:76` and `:95`, used by `door-chat-adapter.ts` `selectRoute` (~417) and `router-committed-route.ts`. Bridge: `runtime_chat.rs:589`, `mutation_engine.rs:5393` (catalog target from `model_registry_dispatch`, then dashboard `set_selection`). | `threetched.PickerSelect` / `PickerSelection` | D5 does not copy a catalog row into a profile or check `inference_url_prefix`. Owner adds profiles; the picker only points the caller’s agent at one. |
| `get_own_agent_route` | 3tched.com `native-routing.ts:150` (`readDedicatedRoute` for control_plane and accountability). Bridge: `mutation_engine.rs:5330`, `runtime_chat.rs:697`. | `threetched.PickerSelection` | Read `agents.<alias>.model_provider` through `GET /api/config/prop`. |
| `GetState` | 3tched.com `router-committed-route.ts:83`. Bridge: `runtime_chat_conversations.rs:518` (capture selection before a reply), `runtime_chat.rs:489`, `mutation_engine.rs:5638`. Tool list: `mcp-toolsets.json.example:788`. | `threetched.PickerSelection`; Turn `done` for readback | Success criterion 7: the next turn’s `done` frame is the readback, not router state. |
| `ListProviders`, `ListModels` | `handlers/chat_router.rs:297` `openai_models_handler` (`routes/mod.rs:307` `/v1/models`). Bridge: `mutation_engine.rs:5638`, `runtime_chat.rs` ~744. Tool list: example `:791–792`. 3tched.com `model-catalog.ts:143` and `:174` call **`model_registry`**, not these. | `threetched.PickerOptions` | Options are ZeroClaw profiles via `GET /api/config/prop` (D5), not this catalog. Drop the OpenAI `/v1/models` adapter. |
| `ListUiSurfaces` | 3tched.com `door-chat-adapter.ts:357` (`uiSurfaces.purposes`, cap `cap.software.threetched.ui-surfaces.read@v1`). Bridge serves the sealed field default: `runtime_chat.rs:460`. | Drop the method; surface moves onto `threetched` | D5 puts `chat.picker` on the `threetched` schema. D6 takes the shell from the chatbot spec, not from `/chat` purpose text. |
| `GetRouter`, `GetTools`, `GetStructuredOutput` | Bridge only: `runtime_chat.rs:459–475` (router and structured output are sealed defaults; tools are `visible_tools`). Tool list example `:785–790`. No 3tched.com caller. | Drop | Tools move to the per-identity MCP endpoint (D3). Structured UI is `data-spec` on the Turn stream (D6), not this extractor. The router block is a static declaration. |
| `GetModelRoutes`, `ResolveRoute` | Bridge only: `chat_router_legacy_methods.rs:131`, `chat_router_legacy_dispatch.rs:224`, `mutation_engine.rs:5856`, `runtime_chat.rs:739`. Tool list example lists `GetModelRoutes`. | Drop | Hint routes (`code`/`fast`/`local`) are not the new mode picker. `ResolveRoute` does not write `cp_route_*`. |
| `SetOvsRoutingModel`, `SetObfuscationModel`, `SetVectorizationModel`, `SetQdrantRetrievalModel`, `SetCozoRetrievalModel` | Plugin dispatch `chat_router.rs:2458–2462`; durable CAS in `chat_router_legacy_methods.rs:27–31`; bridge `chat_router_legacy_dispatch.rs:59–63`, `mutation_engine.rs:5859–5863`. No UI, deploy, or 3tched.com caller. | Drop | Role pins are a freeze source (WISHLIST), not a ZeroClaw feature. Document `chat_router.model_assignments` dies with them. |
| `config_get` | 3tched.com `native-routing.ts:23` (`readRouterValue`), used by control-plane and dedicated-route reads. Bridge: `chat_router_config_dispatch.rs:100`, config engine. | ZeroClaw `GET /api/config/prop` on `threetched` | Picker reads should not take arbitrary config paths. |
| `config_patch`, `PatchConfig` | 3tched.com `control-plane-model.ts:92–94` (elevated patch of `agents.control_plane.model_provider` and the profile `model`). `elevation.rs:133` treats both names as protected. Bridge: `chat_router_config_dispatch.rs:60`. | Own-agent changes: `PickerSelect`. Cross-agent control-plane edit: drop the door; owner CLI `threetched config patch` (already what `deploy/runit/threetched/run` does) | D5 refuses a write to another alias. See the control-plane note under blockers. |
| `config_set`, `config_init`, `config_migrate` | `elevation.rs:123–133` protection; config dispatch `:65–75`. No production UI caller. 3tched.com only in test fixture `ProtectedTask.svelte:21`. | Drop door methods; owner CLI | Broad native config stays `threetched config`. |
| `config_list` | Config dispatch `chat_router_config_dispatch.rs:92`. The sealed Models surface purpose already names plugin `threetched`, method `config.list`, not this method. | `threetched` config list / `GET /api/config/prop` | Picker options are gateway profiles. |
| `GetConfig`, `GetMcpConfig` | Config dispatch `chat_router_config_dispatch.rs:36–38` (`GetMcpConfig` is native section `mcp`). Tool list example `:784–785`. | Drop | Req 9.2: the bridge must not read provider or MCP config out of a sealed schema. Identity MCP is D3, not this read. |

Not sealed, still called:

| Name | Callers | Destination | Reason |
|---|---|---|---|
| `judge` (bridge arm, not in the blob) | `runtime_chat.rs:386`; `runtime_chat_conversations.rs:998` (`native_client(..., "judgment").judge_under_guard` when `CHAT_RESPONSE_JEV_REVIEW=required`) | Drop | JEV is the pre-egress gate (D4), not a second provider call that needs sealed secrets. |
| `apply_own_agent_route`, `get_own_agent_route_access` | 3tched.com `control-plane-model.ts:61` only on the `"self"` branch. `controlPlaneModelAccess` always returns `"admin"` (`:16`). Absent from the blob. | Drop | Dead branch. The comment at `control-plane-model.ts:13` already says the seal removed them. |
| `complete_text` / `__opdbus_need_model` / `sdk_model_reply` | `runtime_chat.rs:247`, `:1226`, `:1580–1584`. `tools/ai-sdk-cli/index.mjs:9` `createOpenAICompatible` → `http://127.0.0.1:844/v1`. | Drop | Req 9.4. Model turns are `/ws/chat`, not an OpenAI-compatible bridge reply. |

### Dependencies

| Dependency | Live readers / writers | Destination | Reason |
|---|---|---|---|
| `ChatRouterRuntimeClient` | `agent_runs.rs:66`, `catalog_ordinary_profile.rs:34`, `chat_mode_routing.rs:116`, `chat_router_admission.rs:62`, `chat_router_config_dispatch.rs`, `chat_router_config_engine.rs:117`, `chat_router_legacy_dispatch.rs:108`, `control_plane_routing.rs:46`, `cron_gateway.rs:42`, `cron_observer.rs:183`, `generation_runtime.rs:15`, `mutation_engine.rs:4447`, `:5456`, `:5901`, `runtime_agent_provider.rs:28`, `runtime_chat.rs` (selection guard and `native_client` `:1571`), `runtime_chat_conversations.rs:519`, `:868`, `:882` | Delete with the plugin. Chat callers → `/ws/chat`. Cron → a new token-less gateway HTTP client. | The client is the provider/gateway stack Req 9.2 removes. |
| `sealed_schema(..., "chat_router")` and `config_secrets` / `pinned_config_secrets` | `runtime_chat.rs:340`, `:1464`, `:1541`, `:1610`; `runtime_chat_conversations.rs:522`, `:873`, `:996`; `mutation_engine.rs:5454`; `chat_router_config_engine.rs:127`; `large_language_model_methods.rs:17`; `chat_router_legacy_dispatch.rs:39` | Drop | Req 9.2. Provider secrets stay in ZeroClaw config. The bridge stops classifying them. |
| `THREETCHED_RUNTIME_TOKEN` | Read: `chat_router_runtime.rs:229`. Exported: `deploy/runit/op-grpc-bridge/run:136–158`, `deploy/provisioning/runit/op-grpc-bridge/run:28–36`. Written: `deploy/provisioning/pair-threetched-gateway.sh:17`. Tests: `chat_service.rs:774`, `mcp_config_dispatch_tests.rs:116`. | Drop | D1: `require_pairing=false`, no gateway token. Task 13 removes the secret file. |
| `cp_route_*` agents | **Writers:** `deploy/config/threetched-runtime.toml:49–171` and `deploy/runit/threetched/run:264–320` (`threetched_config patch` on start). Rust only mentions the names in `chat_router_runtime.rs:3335` tests. **`ResolveRoute` does not write them.** No Rust chat path selects those aliases; control-plane chat uses alias `control_plane` (`control_plane_routing.rs:46`). | Leave in ZeroClaw config | Native agent entries, not plugin methods. Removing the plugin does not delete them. They are the pinned-model freeze WISHLIST names; purging them is a separate owner choice. |
| `GetStructuredOutput` | Sealed method, bridge default field only (row above). | Drop | Replaced by Turn `data-spec`. |
| `model_registry` relation | Binding: `mutation_engine.rs` `catalog_binding_target` (~5416) and `runtime_chat.rs:608`. Profile create: `catalog_ordinary_profile.rs`. Engine lists registry models: `chat_router_config_engine.rs:215`. 3tched.com lists via `model_registry` then binds via `chat_router`. | Drop the binding. Keep `model_registry` itself. | D5 options come from gateway profiles, not from copying a Cozo model into `providers.models.*`. Hourly registry refresh is unrelated. |
| op-web chat_router surface | Handlers: `crates/op-web/src/handlers/chat_router.rs` (`Chat`, `ListModels`, schema). Routes: `chat_router_routes.rs` (SHM projection: `routes`, `route_for_model`, `selected_provider_model`, `ensure_model_available`). Callers of the projection: `handlers/chat.rs:140`, `routes/chat.rs:75`, `routes/llm.rs:79`, `handlers/llm.rs:52`, `handlers/agents.rs:43`. SSE allowlist: `sse.rs:31`. | Drop | D7. Container UI uses the door, not `:8080` `/v1/chat/completions`. |
| `core_persistence.rs` pins | `654–670`, contracts from ~590. Includes `CHAT_ROUTER_NATIVE_PICKER_CONTRACT` `50623d1eb38c…` (the Duet pin Req 9.6 retires). | Drop the arms | The plugin blob will not exist. Old persisted projections must stop being pinned to it or boot will demand the blob. |
| `stateless_generation` | Bridge adapter `crates/op-grpc-bridge/src/chat_router_generation.rs` (query flag ~847; error tokens ~622). Used by `generation_runtime.rs:22`, `runtime_chat_generations.rs:318`, `control_plane_routing` / `specialist` `provider_only`. Patch: `vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`. | Drop the patch and the adapter | Unpatched ZeroClaw `/ws/chat` (D1.1, D7). |
| `chat_response` (not a chat_router method, but the live UI path) | 3tched.com `chat-response-client.ts:19–21` `start_conversation` / `submit_turn` / `get_turn_response`; `door-chat-adapter.ts` ~448. Bridge submit authorizes `chat_router.Chat` and `GetState`. | UI → `chat_sdk.Turn` (D2.2). Then delete the Chat authorize inside `runtime_chat_conversations.rs`. | Spec task 11 only names kiroween `ChatPanel` / `session.ts` / `ModelModePicker`. This repo is the UI the owner called the UI, and it still enters through `chat_response`. |
| Other plugin strings | `large_language_model.rs:114` `dependencies = ["chat_router"]`. `antigravity.rs:639` and `antigravity_chat.rs:73` default `llm_plugin`; `antigravity_dispatch.rs:36` and `:74` hardcode the same string in observed state (no `call_nested`). `ctl_plane_chatbot_methods.rs:139` episode `plugin_id`. `elevation.rs:123–133`. `sse.rs:31`. `exchange_point.rs:193`. `chat_service.rs:40` `CHAT_PLUGIN_ID`. | Retarget labels to `threetched` / `chat_sdk`, or delete the facade | These are not extra sealed methods. `antigravity` does not dispatch `chat_router` methods; it only records the old plugin id. |
| kiroween UI | No production caller. Tests only: `vendor/kiroween-ui/ui/src/lib/canvas/registry/bind.test.ts:7`, `door/client.test.ts:13`, `state/reducer.test.ts:5`. | Drop the fixture id | D7: `rg chat_router` in that tree must be empty except historical docs. Picker work is `threetched.Picker*` in `ModelModePicker.svelte` / `session.ts` (task 11). |
| 3tched.com stream list | `src/json-render/catalog/stream-plugins.ts:68` | Remove the id | Live catalog of plugins to stream, not a historical doc. |

`crates/op-chat-interface`, `3tched.com/scripts`, and `3tched.com/deploy` have no `chat_router` references. `odbus-verified/tools` has no `chat_router` string; the AI SDK provider wiring is the `:844/v1` client above, not a method name.

### 3tched.com chat calls (what the UI actually hits)

| UI function | Plugin.method | Destination |
|---|---|---|
| `model-catalog.ts` `listCatalog` / `listProviderModels` | `model_registry.list_providers`, `model_registry.list_models` | `threetched.PickerOptions` |
| `door-chat-adapter.ts` `selectRoute` | `chat_router.resolve_catalog_model_binding`, `apply_catalog_model_binding` | `threetched.PickerSelect` |
| `router-committed-route.ts` | `chat_router.GetState`, then resolve binding | `threetched.PickerSelection` |
| `native-routing.ts` `readRouterValue` | `chat_router.config_get` | `GET /api/config/prop` or picker read |
| `native-routing.ts` `readDedicatedRoute` (bound oracle) | `chat_router.get_own_agent_route` | `PickerSelection` |
| `control-plane-model.ts` admin path | `chat_router.config_patch` after `elevation.authorize_task` | Owner CLI, not `PickerSelect` (see blockers) |
| `door-chat-adapter.ts` `uiSurfaces.purposes` | `chat_router.ListUiSurfaces` | `threetched` schema surface / drop |
| `door-chat-adapter.ts` `submit` | `chat_response.start_conversation`, `submit_turn`, `get_turn_response` | `chat_sdk.Turn` |
| `binarySurface` | `threetched` mounted methods | Already the right plugin; keep |

### Tests (excluded from caller counts)

Bridge/plugin: `chat_router.rs` (`tests`, `official_schema_tests`, `config_v3_contract_tests`), `chat_router_generation_tests.rs`, `chat_router_legacy_methods_tests.rs`, `chat_router_contract.rs` tests, `chat_router_admission_tests.rs`, `chat_router_runtime.rs` from ~2883, `chat_router_object_blob.rs`, `cron_gateway_tests.rs`, `generation_jobs_tests.rs`, `mcp_config_dispatch_tests.rs`, `mcp_frontend.rs` ~4400, `owned_method_task_tests.rs`, `mutation_engine.rs:7838`, `elevation.rs` tests, `default_registry.rs:305`, `dynamic_reflection.rs`, `private_projection_directory_tests.rs`, `public_state_contracts.rs`, `freedesktop.rs:588`, `openflow.rs:1746`, `large_language_model_methods.rs` tests, `chat_service.rs` token test, `op-grpc-bridge/tests/large_language_model_dispatch.rs`.

3tched.com: `ModelPicker.test.ts`, `control-plane-model.test.ts`, `door-chat-adapter.test.ts`, `native-routing.test.ts`, `door-live.test.ts`, fixture `test/fixtures/ProtectedTask.svelte`. `chat-response-client.test.ts` is the `chat_response` path, not a router method.

Kiroween: the three fixture tests listed above.

### Blockers

**No sealed method has a live caller and nowhere to go.** Destinations are `threetched` picker/config, ZeroClaw `/ws/chat`, `chat_sdk.Turn`, or drop.

One removal-ordering blocker, destination already known:

1. **Cron.** `cron_gateway.rs` and `cron_observer.rs` are the only path from the cron plugin to ZeroClaw (`/api/cron`, `/api/cron/{id}`, `/api/events`), and they use `ChatRouterRuntimeClient` plus the runtime bearer. Task 12 cannot delete that client until a token-less gateway HTTP client exists. This is the precondition task 11a already recorded.

Two cuts that will look like bugs if task 12 ignores them. They have destinations, so they are not “no destination” blockers:

2. **Control-plane model admin.** `3tched.com/src/chat/control-plane-model.ts:92` is a live elevated `config_patch` of `agents.control_plane.model_provider`. `PickerSelect` refuses another alias. Replacement is the owner CLI (`threetched config patch`), which `deploy/runit/threetched/run` already uses. The admin button in this UI must be removed, not retargeted at `PickerSelect`.

3. **3tched.com chat entry.** The live composer uses `chat_response.submit_turn`, and that bridge path authorizes `chat_router.Chat`. Task 11’s UI edit list is only kiroween. This repo has to move to `chat_sdk.Turn` in the same removal, or the door chat breaks while kiroween looks migrated.

Not blockers: persisted `core_persistence.rs` pin arms (delete them with the plugin; do not keep demanding blob `e0f972624410d7c6`), `cp_route_*` (native config, not written by `ResolveRoute`), `model_registry` (stays; only the binding calls go).

### Incomplete

- Cozo system-graph edges were not re-walked (no shell; last spec note says the graph was stale since 2026-10-06).
- Exact `wc -l` was not taken. Line numbers above are from reads and search hits; a few bridge match arms are marked `~` where the hit was inside a long function.
- `chat_service.rs` was confirmed to pin `CHAT_PLUGIN_ID = "chat_router"`; its method-level dispatch was not read line by line.
- `chain_vector_projector.rs:316` mentions the plugin id; not traced further.

### Size

Full-file deletes are the plugin set (`chat_router.rs` last observed past line 3200, `chat_router_contract.rs` 98 lines, `chat_router_generation.rs` past ~809, legacy methods ~290, plus their tests), about a dozen `op-grpc-bridge/src/chat_router_*.rs` files (`chat_router_runtime.rs` last observed past line 4008), `generation_runtime.rs`, `runtime_chat_generations.rs`, `runtime_agent_provider.rs`, the generation job/admission modules if nothing else uses them, `op-web` `handlers/chat_router.rs` and `chat_router_routes.rs`, `grpc/chat_router.proto`, and `vendor/threetched/patches/0001-native-stateless-lungs-admission.patch`.

Partial edits: `runtime_chat.rs`, `runtime_chat_conversations.rs`, `runtime_chat_ctl.rs`, `mutation_engine.rs`, `specialist.rs`, `agent_runs.rs`, `cron_gateway.rs`, `cron_observer.rs`, `large_language_model.rs` plus `large_language_model_methods.rs`, `elevation.rs`, `core_persistence.rs` (~80 pin lines), `sse.rs`, `exchange_point.rs`, `antigravity.rs`, `antigravity_chat.rs`, `antigravity_dispatch.rs`, `ctl_plane_chatbot_methods.rs`, `chat_service.rs`, both bridge `run` scripts, `pair-threetched-gateway.sh`, `mcp-toolsets.json.example` (~783–792), `tools/ai-sdk-cli/index.mjs`, and 3tched.com `src/chat/{door-chat-adapter,native-routing,control-plane-model,router-committed-route,chat-response-client}.ts` plus `stream-plugins.ts`.

Rough scale: on the order of **20–30 files deleted and 25–40 files edited**, about **15–25k lines deleted** (the runtime client and the plugin schema dominate) and **a few thousand lines changed** in callers. D7’s “117 files” count is `rg -l`, including tests, docs, and historical notes, not 117 production types. `rg chat_router` in `crates/` and both UI trees will not be empty until the fixture tests and the episode/plugin-id strings above change too.