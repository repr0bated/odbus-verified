# Sealed surfaces ownership (GUI-only 3tched.com)

Recorded 2026-11-29. Target: 3tched.com is GUI-only with no sealed surfaces;
everything sealed lives in odbus-verified.

## Inventory

| Surface | 3tched.com (was / stays) | odbus-verified (authority) | Action |
|---|---|---|---|
| Chat_Route crate (`op-chat-interface`, `chat-route`) | `crates/op-chat-interface/**` (incl. 605376b mounted receipt + `--diagnose-receipt`) | `crates/op-chat-interface/**` | **moved** into workspace |
| Shell / Chat / Models / gRPC UiSurface defaults | UI reads `ListUiSurfaces` | `crates/op-plugins/src/state_plugins/chat_router.rs` `ui_surfaces` | **already in odbus** |
| `cap.software.threetched.catalog.selection.set@v1` (+ related `threetched.*`) | TS string constants in `src/chat/*` (GUI invoke only) | Declared in `chat_router.rs`; grants in `deploy/security/capability-grants.json` | **already in odbus** (GUI keeps string refs) |
| Door / PluginService protos | Verbatim copy `proto/operation.proto` → `src/grpc/gen` | `crates/op-grpc-bridge/proto/operation.proto` (generated types) | GUI keeps copy; regenerate from odbus |
| `chat_response` / turn wake | Consumed by chat-route + UI | `op-plugins` + `op-grpc-bridge` `responder_wake` / `runtime_chat_conversations` | **already in odbus** |
| ChatLink Node workers | n/a | `chat_link.rs` retired 2026-11-29 | **retired** |
| Offline stage of `chat-route` + UI dist | `deploy/container/stage-chat-payload.sh` | `deploy/container/stage-chat-payload.sh` | **moved** |
| Host Golden UI | Built from 3tched.com / kiroween-ui into dashboard | `deploy/lib/golden` UI stage | **wire-delivery** (UI) |
| Guest Golden `chat-route` | Required in release artifacts; installed into new seeds | `17-finalize-golden-runtime.sh` + receipt gate | **wired** |
| Existing guest refresh | Stopped container rootfs | `35-refresh-binaries.sh` → `/usr/local/bin/chat-route` | **wired** |

## Golden delivery for `chat-route` (investigation; no Golden run)

- Workspace `cargo build --workspace --release` emits `chat-route`.
- Host Golden receipt **requires** the artifact; host `bin/` staging
  **excludes** it (guest-only). Activate swaps host `op-chat-responder`, which
  Incus-execs guest `/usr/local/bin/chat-route`.
- New seeds: `17-finalize-golden-runtime.sh` **requires** and installs
  `/usr/local/bin/chat-route`. Existing guests: `35-refresh-binaries.sh` with
  `BIN_CHAT_ROUTE` (default `$REPO/target/release/chat-route`). Offline
  snapshot path remains `deploy/container/stage-chat-payload.sh`.
- Hard exclusions (`3tched-fs`, `threetched*`, …) unchanged.

## Recommended cut / deploy order

1. Land odbus commit on `hackathon/kiroween` (Node ChatLink retire + crate move).
2. Operator Golden: `./activate-golden.sh` from this commit (builds workspace,
   seals, finalizes seed with `chat-route`, activates host services).
3. Existing `3tchedChatbot`: stop + `35-refresh-binaries.sh` if not recreated
   from the new seed.
4. Only then commit/push the 3tched.com GUI-only cleanup on `dev`.

## 3tched.com cleanup (held, uncommitted on `dev`)

Unsafe to push before step 2. Working tree on `/agent/repos/3tched.com` `dev`
currently holds (not committed):

- delete `crates/op-chat-interface/**`
- `AGENTS.md` / `README.md` say GUI-only; Chat_Route lives in odbus-verified
- `deploy/container/stage-chat-payload.sh` becomes a stub pointing at odbus

Restore with `git restore` / `git checkout -- .` if the working tree must stay
clean; re-apply after Golden ships the moved binary.
