# Design Document — `system-graph-refresh` — V1

Status: DRAFT FOR OWNER REVIEW (2026-12-06).

## D1. Trigger
New `crates/op-grpc-bridge/src/system_graph_auto.rs`, spawned once at bridge
start when `OP_SYSTEM_GRAPH_AUTO_REFRESH` is not `0` and the chatbot session
bootstraps (`bootstrap_control_plane_chatbot_identity` → `Some`).
- Wake sources: `core.rs` `state_tx` (`StateChange`, committed public SHM
  state) and the catalog `RegistryEvent` broadcast (`grpc_server.rs`), plus
  one wake at start.
- Coalescing: a single task with `tokio::select!` over the receivers and a
  deadline: first wake sets `due = now + 30 s`; further wakes move `due` to
  `now + 30 s` but never past `first_wake + 5 min`. A lagged receiver counts as
  a wake. No interval timer runs while there are no wakes.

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
| `crates/op-grpc-bridge/src/lib.rs`, bridge startup (`server.rs`/`main`) | module + spawn |
| `deploy/runit/op-grpc-bridge/run` | read `OP_SYSTEM_GRAPH_AUTO_REFRESH` from `/etc/op-dbus/env/` |

## Grants
The chatbot needs `cap.data.cozo.system-graph.read@v1` and
`cap.data.cozo.system-graph.refresh@v1`. Its full-grants design
(memory/owner 2026-11-17) suggests it already holds them; task 1 checks.
