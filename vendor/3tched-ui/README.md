# Pinned 3tched.com UI for Golden (explicit fallback)

As of the Kiroween hackathon, Golden's **default** GUI is the vendored pop-art
canvas at `vendor/kiroween-ui/` (see that tree's `golden.pin.json`). This
3tched.com pin is retained as an **opt-in fallback**:

```sh
GOLDEN_UI_SOURCE=3tched.com ./activate-golden.sh build
```

When selected, Golden builds, stages, and activates the Svelte/Vite GUI from
[repr0bated/3tched.com](https://github.com/repr0bated/3tched.com) at the commit
recorded in `source.pin.json`. The pin is validated against
`deploy/config/3tched-ui-source.schema.json`. The staged release writes
`usr/share/op-dbus/ui-manifests/3tched-ui.json` validated against
`deploy/config/3tched-ui-manifest.schema.json`.

This pin replaced the retired vendored archive under
`vendor/3tched-json-render-ui/` for Golden. That archive remains historical
only; do not restore it into the permanent Golden path.

Update the pin by changing `source.commit` (and branch if needed) after an
owner-approved UI review, then run a Golden dry-run with
`GOLDEN_UI_SOURCE=3tched.com` before `--apply`.
