# How 3tched.com is built and served today (read-only survey)

Survey date: 2026-11-29. Source: `https://github.com/repr0bated/3tched.com`
branch `dev` at `605376bff42e87fd858fdd536e63af7728d5d10b` (cloned read-only for
this note). No VPS commands were run from this Cloud Agent.

## What it is

SvelteKit + Vite + TypeScript Json Render chat/GUI. Build scripts:

| Command | Role |
| --- | --- |
| `npm run build` / `vite build` | Production static SPA → `dist/` |
| `npm run publish:op-web` | `scripts/publish-op-web.sh`: build + rsync into `OP_WEB_STATIC_DIR` |
| `npm run dev` | Local Vite |

Publish defaults: `OP_WEB_STATIC_DIR=/usr/local/share/op-dbus/dashboard`,
`URL_PREFIX=/` for the dashboard root (or `LANDING=prod|live|3tched`). Live
op-web on the host uses `OP_WEB_STATIC_DIR=/usr/local/share/op-dbus/dashboard-release`
(`deploy/runit/op-web/run`). When that path is a read-only release mount, the
publisher stages an overlay under `/var/lib/op-dbus/dashboard-overlay-<stamp>`
and bind-mounts `assets/` + `index.html` — a runtime override, not a Golden
release.

The picker and catalog selection live in the Svelte app (`ModelPicker`,
mounted catalog / door `CallMethod`); schemas remain the sealed plugin catalog
in odbus-verified. Shipping the GUI in Golden is how those surfaces reach the
host and guest together with the backend.

## Host serve path

- Binary: `op-web-server` (crate `op-web`), runit service `op-web`.
- After browser-ingress work: bind `127.0.0.1:8081`; shared `:8080` is bridge
  ingress. Static fallback: `ServeDir` on `OP_WEB_STATIC_DIR`.
- Door traffic: same-origin connector / TLS door `:8090` (identity metadata
  unchanged).

## Guest / 3tchedChatbot path

- Container UI door serves assets from `CHAT_UI_DIR` (default
  `/usr/local/share/op-browser-ui`) when `OP_UI_LISTEN` is set (often
  `127.0.0.1:8443`).
- Template finish (`deploy/lxd/finish-resolute-template.sh`) and
  `37-browser-receiver.sh` install that tree.
- `chat-route` runs **inside** the container at `/usr/local/bin/chat-route`,
  woken by systemd `op-chat-responder` via
  `/usr/local/libexec/op-dbus/chat-responder-wake` (sources under
  `deploy/provisioning/chat-responder/` and
  `deploy/workspace-image/op-chat-responder@.service`). Host runit
  `op-chat-responder` is the MQTT wake relay and must not exec `chat-route`
  on the host.
- Today `chat-route` still lives in 3tched.com `crates/op-chat-interface`.
  Another agent is moving that crate into odbus-verified on this branch;
  Golden finalize stages `chat-route` only when the release artifact exists.

## Confirm on the VPS (Jeremy)

These facts cannot be sealed from the Cloud Agent. Run on the Artix host:

```sh
# UI checkout and pin match
git -C /srv/git/3tched.com rev-parse HEAD
jq -r .source.commit /srv/git/odbus-verified/vendor/3tched-ui/source.pin.json

# What op-web actually serves
sv status op-web
tr '\n' ' ' < /etc/sv/op-web/run | tr ' ' '\n' | grep OP_WEB
readlink -f /usr/local/share/op-dbus/dashboard-release
ls /usr/local/share/op-dbus/dashboard-release/index.html

# Chatbot guest units and chat-route provenance
incus exec 3tchedChatbot -- systemctl status op-chat-responder --no-pager
incus exec 3tchedChatbot -- ls -l /usr/local/bin/chat-route
incus exec 3tchedChatbot -- sha256sum /usr/local/bin/chat-route
incus exec 3tchedChatbot -- cat /etc/op-dbus/env/CHAT_UI_DIR /etc/op-dbus/env/OP_UI_LISTEN
incus exec 3tchedChatbot -- ls /usr/local/share/op-browser-ui/index.html
```

## Golden dry-run (after this change)

```sh
./activate-golden.sh build          # plan includes pinned UI build/stage
./activate-golden.sh cut            # snapshot plan mentions staged UI
./activate-golden.sh activate       # plan lists UI swap + dashboard-release
```

Do not pass `--apply` from a Cloud Agent; owner runs apply on the VPS.
