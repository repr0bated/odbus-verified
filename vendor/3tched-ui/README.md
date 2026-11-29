# Pinned 3tched.com UI for Golden

Golden builds, stages, and activates the Svelte/Vite GUI from
[repr0bated/3tched.com](https://github.com/repr0bated/3tched.com) at the commit
recorded in `source.pin.json`. The pin is validated against
`deploy/config/3tched-ui-source.schema.json`. The staged release writes
`usr/share/op-dbus/ui-manifests/3tched-ui.json` validated against
`deploy/config/3tched-ui-manifest.schema.json`.

This pin replaces the retired vendored archive under
`vendor/3tched-json-render-ui/` for Golden. That archive remains historical
only; do not restore it into the permanent Golden path.

Update the pin by changing `source.commit` (and branch if needed) after an
owner-approved UI review, then run a Golden dry-run to confirm the plan
records the new commit before `--apply`.
