# Task 2 — Container door serves pushed fds with TLS

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Change

- `tls_door`: extract `serve_upgradeable_stream` + `UpgradeableDoor::take` so one
  handed TCP socket gets the same TLS + upgrade path as the loopback listener.
- `container_ui_browser_push`: container bridge connects to host lungs, exports
  `BrowserV1`, `BindCurrentContainer` + `RegisterBrowserReceiver`, and on
  `ReceiveBrowser` serves the fd with TLS + `container_ui_door::router`.
- `UiDoor::serve`: starts the push receiver (reconnects on lungs flap) and keeps
  the `127.0.0.1:8443` loopback unless `OP_UI_RETIRE_LOOPBACK=1`.
- `37-browser-receiver.sh` + `op-tunnel-door/run`: idle the splice unit by
  default; `OP_BROWSER_SPLICE_FALLBACK` restores `op-tunnel-door --lungs-socket`
  (`browser_fd.rs` retained for rollback).

## Verified

- Source path review against the live SNI push (task 1).
- `cargo check -p op-grpc-bridge --lib` on this Cloud Agent VM reached the
  bridge build-script and then failed: no installed
  `/usr/local/libexec/op-dbus/threetched/threetched` (capture required). The
  antiX/Debian (runit) Golden host already has that binary; this change does
  not alter capture.
- No deploy / Golden / live-host mutation.

## Rollback

1. Set guest `/etc/op-dbus/env/OP_BROWSER_SPLICE_FALLBACK` and restore
   `browser-receiver-run.pre-*` / unit that execs `op-tunnel-door --lungs-socket`.
2. Leave `OP_UI_LISTEN=127.0.0.1:8443` and do not set `OP_UI_RETIRE_LOOPBACK`.
3. After push is confirmed live, set `OP_UI_RETIRE_LOOPBACK=1` to drop loopback.
