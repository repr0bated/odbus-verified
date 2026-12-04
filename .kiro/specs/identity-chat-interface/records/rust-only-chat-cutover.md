# Rust-only chat cutover (odbus-verified host)

Recorded 2026-11-29 on `hackathon/kiroween`. Companion write-up:
`3tched.com` `.kiro/specs/container-chat/records/rust-only-chat-cutover.md`
(commit `b01b681` on `dev`).

## Change

Host ChatLink no longer spawns Node identity-chat workers from
`IDENTITY_CHAT_WORKERS_FILE`.

| Before | After |
|---|---|
| `chat_link.rs` loaded workers JSON, spawned one Node child per principal, NDJSON `identity-chat-worker/1` | `ChatLinkService::from_env` **fails closed** if `IDENTITY_CHAT_WORKERS_FILE` is set; when unset, ChatLink binds but `Exchange` returns `FailedPrecondition` naming the Rust path |
| Dual stacks possible | Single turn path: `chat_response.submit_turn` → `publish_responder_wake` → `/run/opdbus/lungs/chat-responder.sock` → `chat-route --process-pending-turn <UUID>` |

Proto `ChatLink` / `ChatLinkRequest` / `ChatLinkChunk` remain generated from
`proto/operation.proto` (no hand-rolled schemas). Size limits on the door stay.

## Operator host cleanup

1. Unset / remove `IDENTITY_CHAT_WORKERS_FILE` from bridge env (e.g. under
   `/etc/op-dbus/env/`). Leaving it set prevents door bind.
2. Redeploy `op-grpc-bridge` (this change). Container needs
   `op-chat-responder` + `/usr/local/bin/chat-route` built from
   `crates/op-chat-interface` in this repo (see `deploy/container/stage-chat-payload.sh`).
3. Confirm logs:
   - bridge bind: `ChatLink Node workers retired; turns route only via Rust chat-route responder wake`
   - after submit: `Rust-only chat turn queued for chat-route --process-pending-turn`
   - responder: `completed chat turn <uuid>` (from `deploy/provisioning/chat-responder/wake.rs`)

## Related moves (same cut)

- `op-chat-interface` (incl. 605376b mounted receipt + `--diagnose-receipt`) lives
  in this workspace. Sealed UiSurfaces and `threetched.*` caps remain in
  `chat_router` — see `sealed-surfaces-ownership.md`.

## Tests

- `chat_link::tests::{from_env_refuses_retired_node_workers_file, source_never_spawns_node_workers, …}`
- `responder_wake::tests::turn_wake_path_is_rust_chat_route_only`
- `tracker_hub_tests::real_egress_sites_are_the_audited_set` — `Command::new(` no longer lists `chat_link.rs`
- `op-chat-interface` mounted receipt mapper + `--diagnose-receipt` (from 605376b)
