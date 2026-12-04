# Provenance — ui-networking-authoritative (hackathon import)

Imported from [repr0bated/subsidiary](https://github.com/repr0bated/subsidiary)
`main` for the Kiroween hackathon branch of odbus-verified. Spec-only: the
matching host/bridge code for the later push-only / SNI-label revisions already
landed on `hackathon/kiroween` as `6e39494`‥`d1d53fd` (and follow-ups). This
directory was missing from odbus-verified and is restored here so the branch
carries the authoritative design docs next to that code.

| Source SHA | Original date (America/New_York) | Summary |
| --- | --- | --- |
| `506d847` … early drafts | 2026-11-27 | Spec written from inside the identity |
| `e130762b332451381f8e0e7c4acd1cd7a2a7844d` | 2026-11-27 22:08:33 -0500 | Push only; host pushes `ReceiveBrowser` fd; no waiters |
| `f85250c0e66fe78b82a00b7552edc897bb464a05` | 2026-11-27 22:52:53 -0500 | SNI label carries encrypted `session_id` under `perspective.3tched.com` |
| `273a97c9796a2202a25864fd65514d0dfdf6d30e` | 2026-11-28 00:20:05 -0500 | UI URI via `LungsV1.BrowserUri`; cert issuance/renewal |
| `a69a9546c8742109cd7d3a731700f1a64b9f51ee` | 2026-11-28 05:46:59 -0500 | Support default browser ClientHellos |

Tree pin matches subsidiary `efd7dbfc6fe83fa779ded22f7d84d2050b6396ae`
(2026-11-28 21:38:43 -0500). Do not edit `.kiro/specs/browser-lungs-handoff/`
from this import — that path has a separate owner on this branch.
