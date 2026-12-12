# Implementation Plan — `system-graph-refresh` — V1

Branch `dev`. Tests only on owner request. Commit and push after each task.

- [ ] 1. (moved to the release step: `/dev/shm/opdbus/capability-grants.json` is root-only and the chatbot mount is closed to `jeremy`) Check the chatbot's grants for `cap.data.cozo.system-graph.{read,refresh}@v1`
  (read-only, from the grants store); record in HANDOFF. Missing → prepare
  the smallest grant change for owner approval; do not apply.
- [x] 2. `system_graph_auto.rs`: `push_refresh` (D1) and the call path (D2);
  push from `commit_state_change*` and once at bridge start; behind
  `OP_SYSTEM_GRAPH_AUTO_REFRESH`. No watcher, timer or poll.
  Verify: `cargo check -p op-grpc-bridge --lib` passed 2026-12-06 (no warnings in the new code). Not tested, not deployed.
- [ ] 3. Release with `zeroclaw-gateway-chat` task 13 (or its own normal
  release if that one is later). After activation: new graph revision within
  1 minute, receipt caller = chatbot (success criterion 1).
- [ ] 4. Then run `zeroclaw-gateway-chat` task 11a against the fresh graph.
