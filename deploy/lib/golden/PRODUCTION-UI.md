# How the kiroween GUI is built and served (Golden)

Survey/update: 2026-11-29 (Kiroween hackathon). Primary GUI is the vendored
pop-art chat canvas at `vendor/kiroween-ui/` (BIG WAVE palette). The former
3tched.com pin remains an **explicit fallback** (`GOLDEN_UI_SOURCE=3tched.com`).
No VPS/`--apply` from Cloud Agents.

## What ships by default

SvelteKit + Vite + TypeScript Json Render chat canvas (subsidiary lineage),
Apache-2.0, personal work of Jeremy Hobson. Build:

| Command | Role |
| --- | --- |
| `npm ci` / `npm run build` | Production static SPA → `build/` (`index.html` + `assets/`) |
| Golden `do_ui_build` | Copies vendored tree, offline-preferring `npm ci`, builds, stages |

Pin: `vendor/kiroween-ui/golden.pin.json` (schema
`deploy/config/kiroween-ui-source.schema.json`). Lockfile sha256 is the
reproducibility gate (not an external checkout HEAD).

## Surfaces

| Surface | Path | Consumer |
| --- | --- | --- |
| Host SPA | `/usr/local/share/op-dbus/dashboard` → flipped to `dashboard-release` | Holds `compliance/`; op-web (`127.0.0.1:8081`) still reads it but is **not a browser path** |
| Plain HTTP entry | `http://10.0.0.2:8080` | `op-web-entry` → door `:8090` for every path |
| Guest SPA | `/usr/local/share/op-browser-ui` | Container UI door (`CHAT_UI_DIR`, `127.0.0.1:8443` / push) — the **only** browser Axum |
| Compliance | `/usr/local/share/op-dbus/dashboard/compliance` | Door `/compliance` — **preserved** across UI sync |

Golden stages the **same SPA** to host and guest. Host `compliance/` is never
wiped by `ui_sync_tree`.

## Browser handoff order (host)

Before 2026-11-29 a blind `8080 → 8090` byte-relay was wrong because the door
had no browser surface, and the entry went to op-web `127.0.0.1:8081`. Since
2026-11-29 (owner: one Axum service for the browser) the door hands every
browser request to the container UI door's Axum app, so the plain-HTTP path is:

```
browser --HTTP--> 10.0.0.2:8080   (runit op-web-entry / http-entry-relay.py)
           `--> HTTPS 10.0.0.2:8090  (OP_TUNNEL_DOOR → tunnel.sock → chatbot door)
                  |-- /compliance, /compliance/*  --> door compliance static
                  |-- /compliance/api/*           --> Cozo (CC_COZO_UPSTREAM)
                  `-- everything else              --> the one Axum app
                        (same axum::Router 127.0.0.1:8443 and lungs pushes
                        serve, in-process; `container_ui_door::one_app`):
                        identity-routed: native gRPC (lungs, CLI), CORS
                        preflight, any identity header
                            → door identity stack (reused, not copied):
                              all gRPC services + identity interceptor
                              reading the identity sled, CORS, exchange point
                        anonymous browser:
                          /, /chat, /demo, /gallery, /preview → index.html
                          /assets/*                         → SPA assets
                          /api/schema, /api/plugins,
                          /api/plugin-schema/:id            → mounted sealed catalog
                          /exchange/v1 (POST)               → mode/model selection
                          gRPC-Web PluginService/StateSync  → container mount
```

`/mqtt` is retired with EMQX (owner 2026-11-29): no door route.

op-web (`127.0.0.1:8081`) is retired as a browser serving path. It stays
installed and running for its other host functions (chat REST, tools, agents,
LLM, dashboards); its `door_proxy`, SPA root and `/api/schema*` /
`/api/plugin-schema` / `/api/ui-model/*` routes are simply not routed to.

Separate identity-UI push path (TLS, not plain HTTP):

```
browser --TLS+SNI--> OP_BROWSER_INGRESS_LISTEN  (must not be 10.0.0.2:8080 while entry owns it)
           → ReceiveBrowser(fd) over lungs
           → container UI door (127.0.0.1:8443 loopback until OP_UI_RETIRE_LOOPBACK)
```

Host fabric `127.0.0.1:8090` is the host bridge's own TLS listener — not the
public door and not the SPA handoff. A bridge with no UI door in-process (no
`OP_UI_LISTEN`) keeps its old door behaviour.

## Fallback (off by default)

```sh
GOLDEN_UI_SOURCE=3tched.com ./activate-golden.sh build
```

Uses `vendor/3tched-ui/source.pin.json` and `GOLDEN_UI_REPO` (default
`/srv/git/3tched.com`) exactly as before. Do not set this for the hackathon
primary path.

## Confirm on the VPS (Jeremy)

```sh
# Active pin (default kiroween)
jq -r .source.lockfile_sha256 /srv/git/odbus-verified/vendor/kiroween-ui/golden.pin.json
sha256sum /srv/git/odbus-verified/vendor/kiroween-ui/ui/package-lock.json

# op-web is still installed/running (host functions) but not a browser backend
sv status op-web
readlink -f /usr/local/share/op-dbus/dashboard-release
# Compliance must still be present:
ls /usr/local/share/op-dbus/dashboard/compliance 2>/dev/null || \
  ls /usr/local/share/op-dbus/dashboard-release/compliance 2>/dev/null

# Plain HTTP entry
sv status op-web-entry
curl -sS -o /dev/null -w '%{http_code}\n' http://10.0.0.2:8080/
curl -sS -o /dev/null -w '%{http_code}\n' http://10.0.0.2:8080/demo
curl -sS -o /dev/null -w '%{http_code}\n' http://10.0.0.2:8080/api/plugin-schema/json_render
curl -sS -o /dev/null -w '%{http_code}\n' http://10.0.0.2:8080/compliance/

# Guest UI
incus exec 3tchedChatbot -- ls /usr/local/share/op-browser-ui/index.html
incus exec 3tchedChatbot -- cat /etc/op-dbus/env/CHAT_UI_DIR /etc/op-dbus/env/OP_UI_LISTEN
```

## Golden dry-run

```sh
./activate-golden.sh build          # plan includes kiroween pop-art + op-web-entry stage
./activate-golden.sh cut            # snapshot plan mentions staged UI + web entry
./activate-golden.sh activate       # plan lists UI swap + op-web-entry install/enable
```

Activate (`act_ensure_web_entry`) installs `/usr/local/libexec/3tched/http-entry-relay.py`
and `/etc/sv/op-web-entry`, enables it under runsvdir, and if
`OP_BROWSER_INGRESS_LISTEN` is still `10.0.0.2:8080` (plain HTTP gets an empty
response from SNI peek/close), moves it to `100.96.0.5:8080` and restarts the
bridge before starting the entry. Browsers then use `http://10.0.0.2:8080`
instead of opening `https://10.0.0.2:8090` (where raw gRPC can surface as an
invalid HTTP response).

Do not pass `--apply` from a Cloud Agent; owner runs apply on the VPS.
