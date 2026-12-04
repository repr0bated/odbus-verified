# Design — `browser-lungs-handoff`

Status: CONFIRMED (owner, 2026-11-29). Requirements: `requirements.md` in this directory.
Supersedes the 2026-11-26 DRAFT waiter/`AcceptBrowser` sketch. The live model is **PUSH**.

## Path (live on host release 381 / `1d0e7db`)

```
browser ──TLS ClientHello──▶ shared ingress OP_BROWSER_INGRESS_LISTEN
                             (host op-grpc-bridge, e.g. 100.96.0.5:8080)
                    │ peek server_name only (no bytes consumed)
                    │ decrypt first label under perspective.3tched.com
                    │   with OP_BROWSER_LABEL_KEY → session_id
                    ▼
host BrowserReceivers[session_id]
  (identity that called BindCurrentContainer + RegisterBrowserReceiver)
                    │ ReceiveBrowser(h) over that identity's lungs connection
                    │ host closes its fd copy; does not read the stream
                    ▼
container BrowserV1 receiver ──▶ TLS terminates in the container UI door
                    │
                    ▼
container_ui_door::router + the container's own 3tchedFS mount
```

Identity comes from login / the committed sled `session_id`. Login
(`activate_human_session_on_login`) starts the container. Nothing after login
selects the container. The SNI label only *names* the already-chosen session;
it is not a second lookup table.

## Decisions

### D1. Transport: the existing lungs connection (PUSH)
- The container connects to `lungs.sock`, binds (`BindCurrentContainer`), and
  registers once (`RegisterBrowserReceiver`). The host indexes that connection
  by `session_id` in `BrowserReceivers`.
- The host **pushes** each accepted socket with `ReceiveBrowser(h)` on
  `org.opdbus.v1.BrowserV1`. Nothing in the container waits or polls for a
  browser. No `AcceptBrowser` waiter.
- zbus carries Unix fds on the peer-to-peer lungs connection.
- Commits: `410d358` (push), `7396d2d` (container receiver + `BrowserUri`),
  `ed530ee` (provisioning receiver). Earlier waiter sketches are retired.

### D2. TLS ends in the container (CONFIRMED)
- The shared host entry peeks the TLS ClientHello `server_name` without
  consuming bytes (`op_network::tls_sni::peek_server_name`, including ECH
  GREASE — `d1d53fd`). The host never decrypts application data.
- The handed socket still carries the full TLS ClientHello; the container UI
  door terminates TLS with its perspective (or own) certificate and serves
  `container_ui_door::router`.
- **Not** plain HTTP. The 2026-11-26 DRAFT that said plain HTTP is wrong and
  superseded. Code already requires the local TLS door at `127.0.0.1:8443` for
  the splice path; the end state serves the handed fd with that same TLS
  router and retires the loopback splice (task 3).

### D3. The login decides; the identity is the container
- Login establishes the identity and starts the container. The UI URI
  `https://<label>.perspective.3tched.com:8080/` embeds the encrypted
  `session_id` (`browser_label::LabelKey`, `f85250c` lineage / `6e39494`).
- After login, nothing the browser sends selects the container except the SNI
  label that decrypts back to that same `session_id`. No OpenFlow login route.
  No address/port second check.

### D4. Host side (already implemented — do not duplicate)
- `runtime_browser_ingress::BrowserIngress` owns the shared `:8080` socket when
  `OP_BROWSER_INGRESS_LISTEN` is set. It peeks SNI → decrypts label →
  `BrowserHandoff::push(session_id, stream)` → `ReceiveBrowser(fd)`.
- op-web remains the login surface (`127.0.0.1:8081` / entry via decoy). It does
  **not** hand sockets and must not grow a parallel Deliver/Receive path.
- No receiver or failed push: the socket is closed. Never another identity.

### D6. Plain-port alias (owner 2026-11-29)
- At `RegisterBrowserReceiver`, the identity also claims
  `OP_BROWSER_ALIAS_PORT` (default 8085), or the port of
  `OP_BROWSER_ALIAS_LISTEN` when that is set. **First wins**; same session may
  refresh; another session is refused (SNI registration still succeeds).
- Host binds `OP_BROWSER_ALIAS_LISTEN`, or when unset and ingress is set,
  `<ingress-ip>:<alias-port>`. No SNI peek: listen port → alias table →
  `ReceiveBrowser(fd)`. Bytes untouched; TLS still ends in the container.
- The `:8080` SNI-label path is unchanged.

### D5. Removal after hand-off is the only live path
Retire once push-to-router is live and verified:
- `serve_browser_from_env` / identity-port path (`OP_BROWSER_DOOR`, ports 20000+)
- `/run/opdbus/tunnel-browser/browser.sock` waiters (`BrowserWaiterIdentity`)
- chatbot `tunnel.sock` + `op-tunnel-door --door 127.0.0.1:8090` (move to push)
- loopback splice to `127.0.0.1:8443` once the door serves handed fds with TLS
- socat relay, `PortSelector`, `BrowserSelector::select`

Keep a clear removal / rollback path while any of those still have callers.

## Found while reading
- `kiroween` (LXD subsidiary) create payload has root/sled/run/tunnel-browser
  only — no `lungs` disk (`31-provision-subsidiary.sh`, `lxd.rs` four-device
  check). That matches the observed missing `/run/mounts/opdbus/lungs`. Fix is
  a repo provisioning/contract change (task 5), not a live host edit here.
