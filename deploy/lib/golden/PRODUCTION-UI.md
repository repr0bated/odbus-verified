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
| Host SPA | `/usr/local/share/op-dbus/dashboard` → flipped to `dashboard-release` | op-web static root |
| Guest SPA | `/usr/local/share/op-browser-ui` | Container UI door (`CHAT_UI_DIR`) |
| Compliance | `/usr/local/share/op-dbus/dashboard/compliance` | Door `/compliance` — **preserved** across UI sync |

Golden stages the **same SPA** to host and guest. Host `compliance/` is never
wiped by `ui_sync_tree`.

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

# What op-web actually serves
sv status op-web
readlink -f /usr/local/share/op-dbus/dashboard-release
ls /usr/local/share/op-dbus/dashboard-release/index.html
# Compliance must still be present beside the SPA:
ls /usr/local/share/op-dbus/dashboard/compliance 2>/dev/null || \
  ls /usr/local/share/op-dbus/dashboard-release/compliance 2>/dev/null

# Guest UI
incus exec 3tchedChatbot -- ls /usr/local/share/op-browser-ui/index.html
incus exec 3tchedChatbot -- cat /etc/op-dbus/env/CHAT_UI_DIR /etc/op-dbus/env/OP_UI_LISTEN
```

## Golden dry-run

```sh
./activate-golden.sh build          # plan includes kiroween pop-art build/stage
./activate-golden.sh cut            # snapshot plan mentions staged UI
./activate-golden.sh activate       # plan lists UI swap + dashboard-release
```

Do not pass `--apply` from a Cloud Agent; owner runs apply on the VPS.
