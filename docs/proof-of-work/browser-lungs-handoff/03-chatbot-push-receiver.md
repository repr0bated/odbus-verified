# Task 3 — Chatbot moves to browser push (repo only)

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Change

- `30-provision-container.sh`: chatbot identities get `OP_UI_LISTEN` (push path)
  like other containers. Framed `tunnel` device only when
  `OP_CHATBOT_TUNNEL_LEGACY` is set.
- `op-tunnel-door/run`: control `tunnel.sock` → `10.0.0.2:8090` only when
  `OP_TUNNEL_CONTROL_LEGACY` is set; splice fallback only with
  `OP_BROWSER_SPLICE_FALLBACK`. Default: idle; bridge owns `BrowserV1`.

## Rollback

- Guest: write `/etc/op-dbus/env/OP_TUNNEL_CONTROL_LEGACY` and restore tunnel
  device; or `OP_BROWSER_SPLICE_FALLBACK` for lungs splice to `:8443`.
- New provision: `OP_CHATBOT_TUNNEL_LEGACY=1` keeps the tunnel disk.

## Not verified live

No host/container mutation. After Golden: run `37-browser-receiver.sh` on the
stopped chatbot (certs + idle receiver unit), refresh bridge, start, confirm
`RegisterBrowserReceiver` and alias/SNI push.
