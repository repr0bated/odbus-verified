# Requirements Document — Automated system graph refresh as the control-plane chatbot — V1

Status: DRAFT FOR OWNER REVIEW (2026-12-06).
Spec id: `system-graph-refresh`. Related: `zeroclaw-gateway-chat` task 11a
(needs a current graph), WISHLIST OD-99, SIGNALS 2026-10-06 (graph stale at
its Sep 30 revision 1).

## Introduction

The Cozo system graph (`cozo.*_system_graph`, relations
`system_graph_{nodes,edges,state}`) is refreshed only when someone calls
`cozo.refresh_system_graph` by hand, so it goes stale. Owner (2026-12-06):
"need to get the graph to be automated, should be control plane chatbot
identity".

What a refresh captures today (`system_graph_dispatch.rs`,
`system_graph_projection.rs`): the manifest-pinned sealed catalog plus
committed public SHM state, projected into nodes and edges. No host scan, no
private state, no caller-supplied topology.

## Glossary
- **Chatbot identity**: the control-plane chatbot, container `3tchedChatbot`,
  whose session the bridge derives from `OP_CONTROL_PLANE_CHATBOT_WIREGUARD_PUBKEY`
  (`MutationEngine::bootstrap_control_plane_chatbot_identity`).
- **Graph-relevant change**: a new catalog manifest (seal, publish,
  activation) or a commit of public SHM state for any plugin.

## Requirements

### Requirement 1: Event-driven, not polled
1. WHEN a graph-relevant change is committed THEN the bridge SHALL schedule a
   refresh. There SHALL be no timer-only polling.
2. Changes SHALL be coalesced: one refresh after 30 s with no further change,
   and at most one refresh per 5 minutes while changes keep arriving.
3. WHEN the bridge starts THEN it SHALL schedule one refresh, so a graph
   missed while the bridge was down is caught up.

### Requirement 2: Runs as the chatbot identity
1. Each refresh SHALL be one `cozo.refresh_system_graph` call entering
   `Runtime::call` as the chatbot identity, admitted by the chatbot's own grant
   `cap.data.cozo.system-graph.refresh@v1`, through the tracker, with a
   receipt.
2. IF the chatbot identity is not configured or not admitted THEN no refresh
   SHALL run, and the bridge SHALL log the reason once per start. It SHALL NOT
   fall back to another identity.
3. The refresh SHALL use the public graph scope (the chatbot is not a
   subsidiary). No private state SHALL enter the graph.

### Requirement 3: Revisions and failures
1. The call SHALL pass the current revision from `cozo.system_graph_status`.
   On a revision conflict it SHALL read the status again and retry once.
2. A failed or uncertain refresh SHALL NOT be retried beyond Requirement 3.1;
   the next change schedules the next attempt.
3. The last refresh time, revision and outcome SHALL be readable from
   `cozo.system_graph_status` (no new store).

### Requirement 4: Visible and controllable
1. The automation SHALL be on by default and switchable off with
   `/etc/op-dbus/env/OP_SYSTEM_GRAPH_AUTO_REFRESH` (`0`/`1`).
2. Each automated refresh SHALL be distinguishable in its receipt as
   automated (origin `system_graph_auto_refresh`).

## Success criteria
1. After a release activation, `cozo.list_system_graphs` shows a new revision
   within 1 minute, with the chatbot as the caller in the receipt.
2. Changing one plugin's public state produces exactly one refresh after the
   quiet period; a burst of changes produces at most one per 5 minutes.
3. With the chatbot identity absent, no refresh runs and nothing else changes.

## Out of scope (deferred)
- Extending what the graph captures (binaries, services, containers, Btrfs,
  Qdrant — OD-99's remaining inventories). This spec only keeps the existing
  capture current.
- Source call graphs (Rust call sites). The graph is plugin-level.

## Open question
1. The bridge makes the call on the chatbot's behalf using the chatbot
   session it already derives at startup; the chatbot container itself does
   not initiate it (3tchedFS has no change notification a container could wait
   on). Is a bridge-originated call as the chatbot acceptable, or must the
   call come from inside `3tchedChatbot`?
