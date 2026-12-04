# Task 1 — Existing host trigger verified (no new Deliver)

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Verdict

The host push trigger already matches req 1.1 / 2.1. **No op-web socket hand
and no new Deliver path were added.**

## Path (source)

1. Login / `activate_human_session_on_login` starts the human identity container
   when the sled is inactive (`identity_sled_dispatch.rs`).
2. Container `op-tunnel-door --lungs-socket` (or successor) connects to host
   lungs, `BindCurrentContainer`, `RegisterBrowserReceiver`
   (`browser_fd.rs` → `runtime_lungs.rs::register_browser_receiver`).
3. Host indexes that connection by `session_id` in `BrowserReceivers`
   (`runtime_lungs_browser.rs`).
4. Shared ingress (`OP_BROWSER_INGRESS_LISTEN`) accepts TCP
   (`runtime_browser_ingress.rs`, started from `runtime_bootstrap.rs`).
5. `peek_server_name` reads ClientHello without consuming bytes
   (`op_network::tls_sni`); ECH GREASE ignored (`d1d53fd` lineage).
6. First label under `OP_BROWSER_UI_DOMAIN` / `perspective.3tched.com`
   decrypts via `LabelKey` → `session_id` (`browser_label.rs`).
7. `BrowserHandoff::push` → `ReceiveBrowser(fd)`; failure closes the socket;
   never another identity.
8. Host does not read application data; TLS ends in the container.

## Gaps (not task 1)

- Container still splices to `127.0.0.1:8443` instead of serving the fd with
  `container_ui_door::router` under TLS (task 2).
- Chatbot still uses `tunnel.sock` → 8090 (task 3).
- LXD subsidiary create omits `lungs` disk (task 4).
- Old `serve_browser_from_env` / `OP_BROWSER_DOOR` still compiled when env set
  (retire in task 7 after cutover).

## op-web

op-web owns login and static UI on `127.0.0.1:8081`. It does not accept the
browser socket for the identity UI entry and must not grow SCM_RIGHTS / Deliver
code. Compliance comment already notes door ownership (`routes/mod.rs`).
