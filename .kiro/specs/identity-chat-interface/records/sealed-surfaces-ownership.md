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
| Host Golden `chat-route` | Optional install when release artifact exists | `deploy/provisioning/17-finalize-golden-runtime.sh` | **wired** once `target/release/chat-route` is in Golden artifacts |

## Golden delivery for `chat-route` (investigation; no Golden run)

- Host Golden swaps `op-chat-responder` (`activate-services.tsv`), which wakes
  the guest and execs `/usr/local/bin/chat-route`.
- `17-finalize-golden-runtime.sh` installs `/usr/local/bin/chat-route` when the
  release artifact is present (workspace member now supplies it). Offline
  container staging remains `deploy/container/stage-chat-payload.sh`.
- Release build: `cargo build --release -p op-chat-interface --bin chat-route`.
  Do not treat a Golden without that artifact as proof the guest has
  `chat-route`.

## Recommended cut / deploy order

1. Land odbus commit on `hackathon/kiroween` (Node ChatLink retire + crate move).
2. Build/seal/activate host Golden when operator requests (includes bridge +
   responder + `chat-route` when the artifact is in the release tree).
3. Only then commit/push the 3tched.com GUI-only cleanup on `dev` so live
   containers are not left without a buildable Chat_Route source.

## 3tched.com cleanup (held, uncommitted on `dev`)

Unsafe to push before step 2. Working tree on `/agent/repos/3tched.com` `dev`
currently holds (not committed):

- delete `crates/op-chat-interface/**`
- `AGENTS.md` / `README.md` say GUI-only; Chat_Route lives in odbus-verified
- `deploy/container/stage-chat-payload.sh` becomes a stub pointing at odbus

Restore with `git restore` / `git checkout -- .` if the working tree must stay
clean; re-apply after Golden ships the moved binary.
