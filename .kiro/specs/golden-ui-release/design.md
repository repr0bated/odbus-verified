# Design: Golden UI stage

## Mechanism

Extend the permanent Golden path (`deploy/lib/golden/golden.sh`), not the
retired `/opt/op-dbus/golden` payload stager. After Cargo records
`execution-receipt.json`, `ui-stage.sh` builds the **selected** GUI into the
build OS:

- Default `GOLDEN_UI_SOURCE=kiroween`: vendored pop-art at
  `vendor/kiroween-ui/` (BIG WAVE), pin `golden.pin.json`, output `build/`.
- Explicit fallback `GOLDEN_UI_SOURCE=3tched.com`: external pin
  `vendor/3tched-ui/source.pin.json`.

Cut snapshots that OS. Activate copies the host dashboard tree into the
versioned release dir and flips
`/usr/local/share/op-dbus/dashboard-release` inside the existing
catalog/overlay/service transaction so auto-rollback covers GUI + backend.
First conversion from a real directory uses move-aside or renameat2-exchange.

Guest seed path (15 → 16 → 17) remains the admission path for new identity
roots. Finalize copies the guest browser-ui tree from the build OS when
present. Optional `chat-route` install waits for the workspace artifact after
the crate move; this design does not touch `crates/op-chat-interface`.

## Surfaces

Host op-web serves `dashboard-release`. Guests serve
`/usr/local/share/op-browser-ui`. One build populates both. Host
`dashboard/compliance` is preserved so the door's `/compliance` SPA keeps
working beside the primary GUI.

## Schema authority

JSON Schemas under `deploy/config/` define pin and staged-manifest shapes for
both sources. Shell validators implement the same required fields (no runtime
Python jsonschema dependency on the build OS). Receipt `ui` fields are
generated from the staged manifest after validation.
