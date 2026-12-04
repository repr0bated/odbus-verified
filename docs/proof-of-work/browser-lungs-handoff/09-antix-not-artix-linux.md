# Correction — target OS is antiX/Debian (runit), not Artix Linux

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Scope searched

- `.kiro/specs/browser-lungs-handoff/**`
- `docs/proof-of-work/browser-lungs-handoff/**`
- `HANDOFF.md` (browser-lungs rows)
- Provisioning/deploy scripts touched for this handoff
  (`30-provision-container.sh`, `31-provision-subsidiary.sh`,
  `37-browser-receiver.sh`, `runit/op-tunnel-door/run`,
  `deploy/runit/op-grpc-bridge/run`)

## Hits that meant Artix Linux (fixed)

| File | Change |
| --- | --- |
| `docs/proof-of-work/browser-lungs-handoff/02-door-serves-pushed-fd.md` | "Artix Golden hosts" → "antiX/Debian (runit) Golden host" |
| `docs/proof-of-work/browser-lungs-handoff/02b-plain-port-alias.md` | "run on the Artix host" → "antiX/Debian (runit) host" + `sv` / `/etc/sv` note |

## Unsure / left alone

None in the searched paths. No `pacman`, OpenRC, s6, or dinit assumptions in
this handoff's PoW/specs/scripts. No hostname-`artix` (Debian desktop) string
appeared in these files.
