# Requirements: Golden ships kiroween pop-art GUI

## Requirement 1: Pinned UI source (kiroween primary)

**User Story:** As the release owner, I want each Golden release to record an
exact vendored UI lockfile so the GUI is reproducible with the backend.

### Acceptance

1. WHEN the pin file `vendor/kiroween-ui/golden.pin.json` is present, THE Golden
   System SHALL validate it against `deploy/config/kiroween-ui-source.schema.json`.
2. WHEN a successful build finishes, THE Golden System SHALL record a `ui` block
   (`lockfile_sha256`, `tree_sha256`, provider) on `execution-receipt.json`.
3. WHEN the vendored `package-lock.json` sha256 differs from the pin, THE Golden
   System SHALL refuse `--apply` build of the GUI.
4. WHEN `GOLDEN_UI_SOURCE` is unset or `kiroween`, THE Golden System SHALL use the
   vendored pop-art pin (not 3tched.com).

## Requirement 1b: Explicit 3tched.com fallback

**User Story:** As the release owner, I want the previous 3tched.com stage
available only when I opt in.

### Acceptance

1. WHEN `GOLDEN_UI_SOURCE=3tched.com`, THE Golden System SHALL use
   `vendor/3tched-ui/source.pin.json` and the external checkout rules from the
   prior contract.
2. WHEN `GOLDEN_UI_SOURCE` is unset, THE Golden System SHALL NOT require
   `/srv/git/3tched.com`.

## Requirement 2: Memory-safe GUI build

**User Story:** As the VPS operator, I want the UI build to respect job and
heap limits so the host does not OOM.

### Acceptance

1. WHEN Golden builds the GUI, THE Golden System SHALL cap worker parallelism
   at 2 and inherit a lower `--jobs` value when set.
2. WHEN Golden builds the GUI, THE Golden System SHALL set
   `NODE_OPTIONS=--max-old-space-size` from the pin (default 1536).
3. WHEN Golden builds the vendored GUI, THE Golden System SHALL copy the tree
   into a temporary directory, run `npm ci` preferring offline/`--prefer-offline`,
   and SHALL NOT modify `vendor/kiroween-ui/ui`.

## Requirement 3: Host and guest staging

**User Story:** As the release owner, I want one release tree to feed both
op-web on the host and the container browser UI door.

### Acceptance

1. WHEN the GUI build succeeds, THE Golden System SHALL stage identical SPA trees
   at `/usr/local/share/op-dbus/dashboard` and `/usr/local/share/op-browser-ui`
   inside the build OS before cut.
2. WHEN cut succeeds, THE Golden System SHALL include those trees and the active
   UI manifest under `usr/share/op-dbus/ui-manifests/` in the readonly release.
3. WHEN finalize runs on a new guest seed and the UI stage is present, THE
   Golden System SHALL install the guest tree and `CHAT_UI_DIR`.
4. WHEN syncing the host dashboard, THE Golden System SHALL preserve an existing
   `compliance/` sibling directory.

## Requirement 4: Atomic activate and rollback

**User Story:** As the operator, I want the GUI to flip with the backend and
roll back with it when health checks fail.

### Acceptance

1. WHEN activate runs with `--apply`, THE Golden System SHALL stage the UI under
   `/usr/local/libexec/op-dbus/releases/<sha12>-<id>/ui` and flip
   `dashboard-release` to that tree (including first conversion from a real
   directory via move-aside or renameat2-exchange).
2. WHEN the activation transaction journals owners, THE Golden System SHALL
   snapshot the prior UI live path.
3. WHEN activation fails after the UI flip, THE Golden System SHALL restore the
   prior UI path during transaction rollback together with service owners.

## Requirement 5: Dry-run default

**User Story:** As any agent or operator, I want plans without mutation unless
`--apply` is passed.

### Acceptance

1. WHEN Golden runs without `--apply`, THE Golden System SHALL print the UI
   build/stage/activate plan and SHALL NOT write UI assets or flip
   `dashboard-release`.
