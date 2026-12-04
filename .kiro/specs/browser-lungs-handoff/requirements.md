# Requirements — `browser-lungs-handoff`

Status: CONFIRMED (owner, 2026-11-29). Branch `hackathon/kiroween`; every commit
carries the trailer `Hackathon: kiroween`. Supersedes
`.kiro/specs/openflow-browser-route/` (rejected) and the 2026-11-26 DRAFT that
described lungs `AcceptBrowser` waiters and plain-HTTP hand-off.

## Why

The browser must reach its own container's UI door directly: a pass-through of
the accepted TCP socket, not a relay and not a remote desktop. The login already
decides the identity and the identity is the container, so nothing looks the
container up again after login.

## Live model (PUSH + TLS-in-container)

Verified in source on `hackathon/kiroween` (host release 381 / `1d0e7db`):

- Host `op-grpc-bridge` shared browser ingress
  (`OP_BROWSER_INGRESS_LISTEN`, e.g. `100.96.0.5:8080`) peeks the TLS
  ClientHello `server_name` without consuming bytes.
- The first DNS label under `perspective.3tched.com` decrypts with the host
  label key to the identity's `session_id`.
- `BrowserReceivers` holds the lungs connection that called
  `BindCurrentContainer` + `RegisterBrowserReceiver`; the host calls
  `ReceiveBrowser(fd)` on that connection only.
- TLS application data ends in the container. The host does not read the stream
  after the peek and closes its fd copy after the push.
- Login / `activate_human_session_on_login` starts the container; identity is
  the sled `session_id`.

Pieces that stay as they are:
- **The lungs socket** `/run/opdbus/lungs/lungs.sock` (host), bind-mounted
  read-only into Incus identity containers at `/run/mounts/opdbus/lungs`
  (`deploy/provisioning/30-provision-container.sh`). Peer-to-peer D-Bus
  (`runtime_lungs.rs`).
- **The container**: only `lo`; UI door TLS; internet by eBPF egress.
- **Login**: op-web (host `127.0.0.1:8081`); decoy forwards the public entry.
  op-web does not hand browser sockets.

## Glossary

- **Hand-off / push**: the host passes the browser's accepted TCP socket (the
  file descriptor) to the identity's container over its bound lungs connection
  as a D-Bus Unix fd via `ReceiveBrowser`.
- **Receiver**: the container export of `org.opdbus.v1.BrowserV1` registered
  once; the host pushes sockets to it. Not a pending waiter.

## Requirements

### 1. The socket is handed, not relayed
1.1 AFTER the login has decided the identity, THE host SHALL push the browser's
    socket to that identity's container over the identity's bound lungs
    connection as a D-Bus Unix fd (`ReceiveBrowser`). The host SHALL NOT read,
    copy or relay application bytes afterwards (SNI peek only).
1.2 THE host SHALL push a socket only to the lungs connection bound and
    registered for that `session_id`. No binding/receiver: the socket is closed.
    No fallback to another container.
1.3 THE container SHALL serve the handed socket with its UI door TLS and
    `container_ui_door::router` (same router as the former `127.0.0.1:8443`
    listener). TLS SHALL terminate in the container.

### 2. No second lookup
2.1 THE identity SHALL come from the login / committed sled `session_id` only.
    The SNI label SHALL decrypt to that same `session_id`; nothing else the
    browser sends SHALL select the container.
2.2 THE identity is the container: login alone decides which container receives
    the socket.

### 2b. Plain-port alias (optional second entry)
2b.1 THE host MAY bind a second listener (`OP_BROWSER_ALIAS_LISTEN`, defaulting
     to the ingress IP on port `OP_BROWSER_ALIAS_PORT` / 8085) that pushes by
     alias table without reading TLS bytes.
2b.2 THE alias table SHALL be keyed by listen port → `session_id`, claimed at
     `RegisterBrowserReceiver`. First claim wins; conflicts SHALL be rejected
     deterministically; the same identity MAY refresh.
2b.3 THE `:8080` SNI-label path SHALL remain behaviorally unchanged.

### 3. Nothing else changes
3.1 The lungs socket, peer identification and binding, shared ingress address,
    the container's loopback and its eBPF egress SHALL stay as they are unless a
    later owner-approved removal retires a superseded path.
3.2 The UI door's admission SHALL stay as it is: every call is a write to the
    container's own 3tchedFS call file.

### 4. Removal
4.1 ONCE hand-off is the only live browser path, the relay / waiter / identity-port
    paths SHALL be removed: `serve_browser_from_env`, `OP_BROWSER_DOOR` ports
    20000+, `tunnel-browser` waiters, chatbot `tunnel.sock`→8090, the loopback
    splice to `127.0.0.1:8443`, socat, `PortSelector`, `BrowserSelector::select`.

### 5. Safety
5.1 No `ovs-*` command, no `lxc exec` data path, no new NIC, no new public
    listener in the container beyond the existing UI door contract.
5.2 The deploy and the first live hand-off verification SHALL wait for the
    owner's OK (Golden after this source lands).
5.3 Tests and cargo checks run after deployment only, on the owner's request
    (AGENTS.md / tasks.md). No deploy, Golden build, or live-host mutation from
    this coding session.
