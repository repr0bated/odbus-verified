# Rust-only chat cutover (3tched.com)

Recorded against `3tched.com` `dev` and read-only `odbus-verified` `dev`
(2026-11-29). No VPS actions performed.

## (a) Files deleted in this repo

**None.** There is no leftover TypeScript identity-chat server, `apps/identity-chat`,
Node chat worker, or ChatLink spawner in this tree. The Nov 8 scaffold lives only
elsewhere (see below). Browser UI under `src/svelte` / `src/chat` is intentionally
kept.

## Other repos (not edited)

| Location | What remains |
|---|---|
| `repr0bated/odbus-verified` `crates/op-grpc-bridge/src/chat_link.rs` | ChatLink still spawns a Node worker per principal from `IDENTITY_CHAT_WORKERS_FILE` (NDJSON stdin/stdout, `identity-chat-worker/1`). |
| `repr0bated/odbus-verified` `.kiro/specs/identity-chat-interface/` | Spec + `records/ts-rust-conversion-inventory.md` (2026-11-19) describing the unfinished dual path. |
| `repr0bated/kiroween` (if present) / inventory notes | Origin of the Nov 8 TypeScript scaffold references; not in this repo. |
| `repr0bated/subsidiary` `ui/src/lib/shell/ModelModePicker.svelte` + `ui/src/lib/app/session.ts` | Separate Subsidiary UI: POSTs `{provider_id, model_id}` to `/exchange/v1` → host maps to `chat_router.SetSelection`. |

**Needed in odbus-verified (not done here):** retire ChatLink Node workers so
responder wakes exec `/usr/local/bin/chat-route --process-pending-turn <UUID>`
(or unset `IDENTITY_CHAT_WORKERS_FILE` and keep only the wake→relay→chat-route
path). Do not leave both stacks active.

## (b) Active chat path now

```
Browser (Svelte / AI SDK)
  └─ door CallMethod → chat_response.submit_turn / get_turn_response
       └─ base snapshots mode + native provider/model, commits human turn
            └─ content-free responder wake
                 └─ relay launches: chat-route --process-pending-turn UUID
                      └─ FUSE: claim → generate_pending_turn → tools → respond_to_user
```

Retired for this container: host `ChatService` listener, synthetic provider,
standalone ChatLink client in the crate, TypeScript Chat_Route / Node worker
in this repo. Staging: `deploy/container/stage-chat-payload.sh`.

## (c) Model picker selection (writer → storage → reader)

### Writer (this repo)

| Step | File:line | Action |
|---|---|---|
| UI draft/apply | `src/svelte/ModelPicker.svelte` | Calls `runtime.applyRoute` |
| Runtime | `src/svelte/runtime.svelte.ts` | `adapter.selectRoute` |
| Apply | `src/chat/door-chat-adapter.ts` (`selectRoute`) | `applyCatalogModelBinding` |
| Door write | `src/chat/native-routing.ts` | `chat_router.apply_catalog_model_binding` `{provider_id, model_id}` with `cap.software.threetched.catalog.selection.set@v1` |
| Confirm | same file | `resolve_catalog_model_binding` + `cap.software.threetched.model.binding.read@v1` |
| Initial read | `src/chat/router-committed-route.ts` | `chat_router.GetState` → map to catalog (`cap.software.threetched.state.read@v1`) |

### Storage (host / odbus-verified)

`apply_catalog_model_binding` / `SetSelection` mutate threetched native config
and publish router state (`selected_provider` / `selected_model` on SHM).
Subsidiary's exchange point is an alternate writer of the same host selection.

### Capture at submit (host)

`odbus-verified` `runtime_chat_conversations.rs` (~495–603): on `submit_turn`,
`current_exact_selection()` pins `provider` (native reference) + `model` into
`PendingTurnRequest` with `native_config_digest`.

### Reader (this repo's Rust)

`crates/op-chat-interface/src/responder.rs` (~39–65): `get_pending_turn` → uses
`request.provider` / `request.model` in context; generation is
`chat_response.generate_pending_turn`, which the host runs under the pinned
native route (digest mismatch refuses without replay).

### Fix in this PR

UI/capability constants were still using pre-rename
`cap.software.tched-router.*` / `cap.software.3tched-router.*`. Sealed schema
requires `cap.software.threetched.*`. Updated writers/readers and tests so
Apply/GetState match the live seal. Grants already listed the threetched ids.

## (d) VPS deploy steps (runit, not systemd)

Do not run against the live VPS from this agent. Operator checklist:

1. **Build artifacts (offline / CI):**
   - Browser: `npm ci && npm run build` → `dist/`
   - Responder: `cargo build --release --locked` in `crates/op-chat-interface` → `target/release/chat-route` (ELF)
2. **Stage into offline snapshot:**  
   `sh deploy/container/stage-chat-payload.sh SNAPSHOT_ROOT path/to/chat-route dist`  
   Installs `/usr/local/bin/chat-route`, UI under `/usr/local/share/3tched/chat/`, and
   `CHAT_UI_{DIR,MOUNT,BINARY_MOUNT}` under `/etc/op-dbus/env/`.
3. **Host runit services** (under `deploy/container/runit/`):
   - `ovsbr0-network` — OVS + door networking
   - `opdbus-egress-proxyd` — egress proxy
   - `3tched-container-root` — mount + start Incus container  
   Manage with `sv`, not systemd units from older docs.
4. **Stop / retire:** any Node identity-chat worker started by ChatLink
   (`IDENTITY_CHAT_WORKERS_FILE`). Leave ChatLink unconfigured or pointed at
   Rust only (odbus-verified change).
5. **Start / verify:** `sv start` the three runit services above; confirm
   container has the staged ELF; submit a turn and confirm
   `chat-route --process-pending-turn` is the process that claims it.
