# Kiroween pop-art chat canvas UI (hackathon import)

Hackathon development import of the Svelte chat-canvas UI from
[repr0bated/subsidiary](https://github.com/repr0bated/subsidiary) (checked out
on the VPS as `/srv/git/kiroween`). Personal work of Jeremy Hobson for the
Kiroween 2026 hackathon. Apache-2.0.

This tree is **not** the Golden-pinned production GUI. Golden continues to
build and stage [3tched.com](https://github.com/repr0bated/3tched.com) via
`vendor/3tched-ui/source.pin.json` (see `deploy/lib/golden/PRODUCTION-UI.md`).
This vendor path holds the subsidiary pop-art chat canvas so the hackathon
branch carries the UI source next to the backend that serves it.

## Provenance

Pinned at subsidiary `main` commit recorded in `source.pin.json`.

Lineage for the pop-art look (source repo dates, not rewritten):

| Source SHA | Original date (America/New_York) | Summary |
| --- | --- | --- |
| `b76ddf55990e4db1a06e406a0c120d7c33ec3d26` | 2026-11-24 20:30:30 -0500 | Comic pop-art look; sealed-component catalog; `/preview` |
| `2a6d1d291e30048e45b39575b6257e2e8744a2c0` | 2026-11-25 20:58:03 -0500 | Docs/spec/comments say **pop-art** only (legal rename) |
| later `ui/` commits through the pin | through pin date | Shell layout, door client, comic registry, fonts, chat fixes |

Do not use or restore any artist or country name for this style. The look is
generic 1960s comic pop art drawn for this project.

**Palette (owner, 2026-11-29):** BIG WAVE from the mockup
`docs/design/pop-art-mockup/app/src/lib/data/themes.ts` theme id `wave`
(primary `#0055FF`, secondary `#00D4FF`, accent `#FFE600`, bg `#F0F8FF`),
applied the same way subsidiary `4a43fba` remapped CSS tokens in
`ui/src/lib/comic/comic.css` and `ui/src/lib/shell/ChatCanvas.svelte`.

## Layout

| Path | Role |
| --- | --- |
| `ui/` | Svelte 5 + Vite static chat canvas (`subsidiary-chat-canvas`) |
| `ui/src/lib/comic/` | Pop-art CSS, bursts, speech balloon, receipt card, OFL fonts |
| `ui/src/lib/catalog/` | `catalogFromSealed` / comic component registration |
| `ui/src/routes/preview/` | Labelled sample render through the real Renderer |

Related docs imported alongside this tree:

- `.kiro/specs/chat-canvas-ui/` — chat canvas spec from subsidiary
- `docs/design/pop-art-mockup/` — reference-only shell mockup (not served)

## Build (local / guest)

```sh
cd vendor/kiroween-ui/ui
npm ci
npm run build
```

Requires Node 22+ (see `ui/.nvmrc`). Live serve path is the container UI door /
`CHAT_UI_DIR`, not Golden's host `dashboard-release`.
