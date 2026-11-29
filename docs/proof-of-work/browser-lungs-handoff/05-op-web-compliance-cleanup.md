# Task 5 — op-web compliance leftovers (optional)

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Result

**No code change.** `crates/op-web` has no `/compliance` SPA mount and no
`/compliance/api` catch-all. `routes/mod.rs` only notes that compliance lives
on the door (`op-grpc-bridge`, since `bc9b029`). `deploy/runit/op-web` has no
`CC_COMPLIANCE_*` wiring in-tree.

Leftover static trees under a live dashboard root (if any) are host filesystem
state, not this repo — out of scope (no live-host edits).
