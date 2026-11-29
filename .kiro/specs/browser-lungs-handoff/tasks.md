# Tasks — `browser-lungs-handoff`

Branch `hackathon/kiroween` only. Do **not** create another branch or open a PR.
Author every commit as `Jeremy Hobson <jeremy@3tched.com>`. Every commit ends
with the trailer `Hackathon: kiroween` and includes `[kiroween hackathon]` in
the subject. One commit per task; proof of work per task under
`docs/proof-of-work/browser-lungs-handoff/`. After each finished task:
`git pull --rebase origin hackathon/kiroween`, then
`git push origin HEAD:hackathon/kiroween` (never force). Every pushed HEAD must
compile on its own.

**Tests / cargo:** owner may request focused tests for a task (e.g. alias path).
Otherwise none until after Golden deployment (AGENTS.md). No architecture
rewrite. No deploy, no Golden build, no live-host / VPS changes in this session
— code, docs and provisioning scripts only.

**Model (owner 2026-11-29):** PUSH. Host peeks SNI → decrypts label →
`ReceiveBrowser(fd)` on the identity's lungs connection. TLS ends in the
container. The host trigger already exists (release 381 / `1d0e7db`); do not
add an op-web-side Deliver.

- [x] 0. Confirm TLS-in-container (D2) and rewrite this spec for the live SNI-label PUSH path (no waiters, no plain HTTP, no op-web socket hand). Update `design.md`, `requirements.md`, and this file. PoW: `00-tls-push-spec.md`.
- [x] 1. Record the existing host trigger end-to-end (ingress → SNI peek → label decrypt → `BrowserReceivers` → `ReceiveBrowser`) against req 1.1/2.1. No new host-trigger code unless a real gap is found. PoW: `01-host-trigger-verified.md`.
- [x] 2. Container door serves each pushed fd with `container_ui_door::router` under TLS; retire the `127.0.0.1:8443` loopback listener + splice with a clear removal/rollback path if anything still needs 8443. PoW: `02-door-serves-pushed-fd.md`.
- [x] 2b. Plain-port alias: claim at RegisterBrowserReceiver; `OP_BROWSER_ALIAS_LISTEN` (default `<ingress-ip>:8085`); same ReceiveBrowser push; 8080 unchanged; unit tests for hit/miss/conflict. PoW: `02b-plain-port-alias.md`.
- [x] 3. Move the chatbot container from `tunnel.sock` → `127.0.0.1:8090` to the push receiver in provisioning and code (repo only). PoW: `03-chatbot-push-receiver.md`.
- [x] 4. Investigate missing `/run/mounts/opdbus/lungs` on kiroween (LXD subsidiary). Fix in-repo if clearly a provisioning/contract bug; otherwise report. PoW: `04-kiroween-lungs-mount.md`.
- [ ] 5. Optional: remove op-web leftover static compliance page / fake `/compliance/api` if still present (compliance lives on the door since `bc9b029`). PoW: `05-op-web-compliance-cleanup.md`.
- [ ] 6. Golden deploy and live check — **owner OK only**; not this session.
- [ ] 7. Remove retired relay/waiter/identity-port paths (D5) once push-to-router is the only live browser path. PoW: `07-retire-relay-paths.md`.
- [ ] 8. Final proof of work rollup and `HANDOFF.md` update. PoW: `08-handoff.md`.
