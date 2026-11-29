# Task 2b — Plain-port alias (`:8085`)

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Change

- `BrowserReceivers`: alias table `port → session_id` with first-wins claim,
  same-session refresh, conflict refusal, release on connection close.
- `RegisterBrowserReceiver` claims the alias port when the host will bind an
  alias listener (`OP_BROWSER_ALIAS_LISTEN` port, else
  `OP_BROWSER_ALIAS_PORT` / 8085 when SNI ingress is enabled).
- `BrowserIngress::serve_alias` + `alias_listen_addr_from_env`: second listener,
  no SNI peek, `push_alias(port, stream)` → same `ReceiveBrowser(fd)`.
- Runit exports optional `OP_BROWSER_ALIAS_LISTEN` / `OP_BROWSER_ALIAS_PORT`.
- Unit tests: alias hit, miss, conflict, and SNI-style push still identity-scoped.

## Claim semantics

| State | Result |
| --- | --- |
| Port free | Claim succeeds |
| Same `session_id` | Refresh to new connection |
| Other `session_id` | Err (first wins; SNI registration kept) |
| Connection closed | Alias released |

## Manual test recipe (after Golden / on VPS — not this session)

Prereqs: host release with this commit; kiroween (or target identity) running
with UI door + browser receiver registered; WARP client can reach the entry IP.

1. Confirm host env (example):
   - `OP_BROWSER_INGRESS_LISTEN=100.96.0.5:8080` (or live entry)
   - alias either unset (derives `100.96.0.5:8085`) or
     `OP_BROWSER_ALIAS_LISTEN=100.96.0.5:8085`
2. Start / restart host `op-grpc-bridge`; confirm it binds both ports
   (`ss -lntp | rg '8080|8085'`).
3. Ensure kiroween's receiver is registered (bridge log
   `browser push receiver registered on lungs`, or guest
   `op-browser-receiver` / UiDoor push). First registrant owns 8085.
4. From a WARP client:
   ```sh
   curl -vk --resolve perspective.3tched.com:8085:<entry-ip> \
     https://perspective.3tched.com:8085/
   ```
   or open `https://<entry-ip>:8085/` (TLS name must match the container cert;
   perspective wildcard is fine when SNI is sent as `*.perspective.3tched.com`).
5. Expect: host does not terminate TLS; guest logs a received browser fd / UI
   request; UI HTML (or door response) returns. Alias miss (no registrant):
   connection closes with no bytes.
6. Confirm `:8080` SNI-label path still works unchanged for the labeled URI.

## Tests

Focused unit tests live in `runtime_lungs_browser.rs` /
`runtime_browser_ingress.rs`. This Cloud Agent VM lacks the pinned threetched
binary for `op-grpc-bridge` build.rs; run on the antiX/Debian (runit) host
after deploy (`sv` for services; `/etc/sv`, `/etc/service`):

```sh
CXXFLAGS="-include cstdint" cargo test -p op-grpc-bridge --lib \
  runtime_lungs_browser::tests alias_hit alias_miss alias_conflict default_alias
```

## Not done here

Live VPS connect; chatbot cutover; kiroween lungs device; Golden.
