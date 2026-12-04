# Task 0 — TLS-in-container + PUSH spec rewrite

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Decision

TLS terminates in the container. The host shared ingress peeks ClientHello
`server_name` only and pushes the untouched socket. Plain HTTP hand-off is
rejected. Waiter/`AcceptBrowser` is rejected in favor of the live PUSH path.

## Evidence (source, no live mutation)

| Piece | Location |
| --- | --- |
| Shared ingress peeks SNI, pushes by `session_id` | `crates/op-grpc-bridge/src/runtime_browser_ingress.rs` |
| Label encrypt/decrypt (`session_id` ↔ first DNS label) | `crates/op-network/src/browser_label.rs` |
| Peek without consuming bytes (+ ECH GREASE) | `crates/op-network/src/tls_sni.rs` |
| Host `BrowserReceivers` + `ReceiveBrowser` | `crates/op-grpc-bridge/src/runtime_lungs_browser.rs` |
| Register + `BrowserUri` on lungs | `crates/op-grpc-bridge/src/runtime_lungs.rs` |
| Container receiver (current splice to `:8443`) | `crates/op-tunnel-mux/src/browser_fd.rs` |
| Provisioning receiver unit | `deploy/provisioning/37-browser-receiver.sh` |

No blocker to TLS: the host must not read application bytes before handoff, and
`peek_server_name` already satisfies that. op-web is not the socket owner and
must not gain a parallel Deliver path.

## Spec updates

- `design.md`: PUSH path, D2 CONFIRMED TLS-in-container, D4 host trigger already
  implemented, D5 removal list includes old waiters/tunnel.sock/splice.
- `requirements.md`: aligned to PUSH + TLS; glossary replaces Waiter with Receiver.
- `tasks.md`: rewritten for push model; task 0 checked; one-commit/push rules.

## Not done here

Goals 2–6 code (door serves pushed fd, chatbot cutover, lungs mount, optional
compliance cleanup, Golden). No cargo, no deploy.
