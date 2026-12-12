# Task 8 — Handoff rollup

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Pushed commits (this session)

| Goal | SHA | Subject |
| --- | --- | --- |
| Spec TLS/PUSH | `9a2e75d5` | docs: confirm TLS-in-container and PUSH path |
| Host trigger PoW | `5344580c` | docs: verify existing SNI-label host push |
| Door serves fd | `88a73b3a` | feat: serve lungs-pushed browser sockets with UI TLS |
| 8085 alias | `426c90bd` | feat: plain-port browser alias on :8085 |
| Chatbot→push | `602812f1` | feat: move chatbot browser path to lungs push |
| Kiroween lungs | `ca8de255` | fix: bind host lungs into LXD subsidiaries |
| Compliance N/A + handoff | `c07b6728d445aa6808a61a00315ab60e09c11f89` | docs: compliance N/A + handoff rollup |

## Verified vs not

- Verified in source: SNI push path, TLS-in-container decision, alias claim
  semantics, subsidiary lungs omission, chatbot tunnel default retirement,
  op-web compliance already absent.
- Not verified: full `cargo test` / bridge build on this VM (no threetched
  binary for build.rs); no Golden; no VPS; existing kiroween still needs a
  live lungs device add after deploy.

## Owner decisions / next

1. Golden deploy of `hackathon/kiroween` HEAD when ready.
2. On stopped kiroween: add lungs disk (see `04-kiroween-lungs-mount.md`).
3. Optional: set `OP_UI_RETIRE_LOOPBACK=1` after push-to-router is proven live.
4. Manual 8085 recipe in `02b-plain-port-alias.md`.
