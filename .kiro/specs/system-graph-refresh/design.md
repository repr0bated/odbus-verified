# Design Document — `system-graph-refresh` — V1

Status: DRAFT FOR OWNER REVIEW (2026-12-06).

## D1. Push points (no watchers)
New `crates/op-grpc-bridge/src/system_graph_auto.rs` exposes one function,
`push_refresh(engine)`, and holds only an in-flight flag and the last start
time (an `AtomicBool` and an `AtomicU64`, process memory, not a store).
- `MutationEngine::commit_state_change*`: after the SHM commit returns and
  the change is public, call `push_refresh`. It returns at once: skip if in
  flight or last start < 5 min ago; otherwise set the flag and spawn the one
  call of D2, which clears the flag when it finishes.
- Bridge start: after the catalog is loaded and the chatbot session is
  bootstrapped, call `push_refresh` once.
- No subscriber on `state_tx` or `RegistryEvent`, no timer, no poll.
- Disabled when `OP_SYSTEM_GRAPH_AUTO_REFRESH=0` or the chatbot session is
  absent (checked inside `push_refresh`).

## D2. Call
At `due`: `Runtime::call(chatbot_caller, "cozo", "system_graph_status", {})`
→ revision `r`; then `Runtime::call(chatbot_caller, "cozo",
"refresh_system_graph", {"expected_revision": r})` with origin
`system_graph_auto_refresh`. On a revision-conflict error: status again, one
retry. Any other error: log once, wait for the next wake.
`chatbot_caller` is built from the bootstrapped chatbot `SessionContext`; the
existing admission checks the chatbot's grant
`cap.data.cozo.system-graph.refresh@v1` and records the receipt.

## D3. Status
`cozo.system_graph_status` already returns the namespace revision; the
receipt carries time and outcome. No new relation.

## Files
| File | Change |
|---|---|
| `crates/op-grpc-bridge/src/system_graph_auto.rs` | new |
| `crates/op-grpc-bridge/src/lib.rs`, bridge startup (`server.rs`/`main`) | module + one push at start |
| `crates/op-grpc-bridge/src/mutation_engine.rs` | `push_refresh` after public state commits |
| `deploy/runit/op-grpc-bridge/run` | read `OP_SYSTEM_GRAPH_AUTO_REFRESH` from `/etc/op-dbus/env/` |

## Grants
The chatbot needs `cap.data.cozo.system-graph.read@v1` and
`cap.data.cozo.system-graph.refresh@v1`. Its full-grants design
(memory/owner 2026-11-17) suggests it already holds them; task 1 checks.
