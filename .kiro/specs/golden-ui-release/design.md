# Design: Golden UI stage

## Mechanism

Extend the permanent Golden path (`deploy/lib/golden/golden.sh`), not the
retired `/opt/op-dbus/golden` payload stager. After Cargo records
`execution-receipt.json`, `ui-stage.sh` builds the pinned 3tched.com commit
into the build OS. Cut snapshots that OS. Activate copies the host dashboard
tree into the versioned release dir and flips
`/usr/local/share/op-dbus/dashboard-release` inside the existing
catalog/overlay/service transaction so auto-rollback covers GUI + backend.

Guest seed path (15 → 16 → 17) remains the admission path for new identity
roots. Finalize copies the guest browser-ui tree from the build OS when
present. Optional `chat-route` install waits for the workspace artifact after
the crate move; this design does not touch `crates/op-chat-interface`.

## Why not only the guest seed?

Host op-web serves `dashboard-release` today. Guests serve
`/usr/local/share/op-browser-ui`. One pinned build must populate both. Seed
finalize covers new guests; host activate covers the live dashboard. Existing
running guests still need an explicit refresh path (outside this change).

## Schema authority

JSON Schemas under `deploy/config/` define pin and staged-manifest shapes.
Shell validators implement the same required fields (no runtime Python
jsonschema dependency on the build OS). Receipt `ui` fields are generated from
the staged manifest after validation.
