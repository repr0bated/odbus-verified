# Requirements: Golden ships 3tched.com GUI

## Requirement 1: Pinned UI source

**User Story:** As the release owner, I want each Golden release to record an
exact 3tched.com commit so the GUI is reproducible with the backend.

### Acceptance

1. WHEN the pin file `vendor/3tched-ui/source.pin.json` is present, THE Golden
   System SHALL validate it against `deploy/config/3tched-ui-source.schema.json`.
2. WHEN a successful build finishes, THE Golden System SHALL record
   `ui.commit` and `ui.tree_sha256` on `execution-receipt.json`.
3. WHEN the UI checkout HEAD differs from the pin, THE Golden System SHALL
   refuse `--apply` build of the GUI.

## Requirement 2: Memory-safe GUI build

**User Story:** As the VPS operator, I want the UI build to respect job and
heap limits so the host does not OOM.

### Acceptance

1. WHEN Golden builds the GUI, THE Golden System SHALL cap worker parallelism
   at 2 and inherit a lower `--jobs` value when set.
2. WHEN Golden builds the GUI, THE Golden System SHALL set
   `NODE_OPTIONS=--max-old-space-size` from the pin (default 1536).
3. WHEN Golden builds the GUI, THE Golden System SHALL export the pinned commit
   into a temporary tree and SHALL NOT modify the UI worktree.

## Requirement 3: Host and guest staging

**User Story:** As the release owner, I want one release tree to feed both
op-web on the host and the container browser UI door.

### Acceptance

1. WHEN the GUI build succeeds, THE Golden System SHALL stage identical trees
   at `/usr/local/share/op-dbus/dashboard` and `/usr/local/share/op-browser-ui`
   inside the build OS before cut.
2. WHEN cut succeeds, THE Golden System SHALL include those trees and
   `usr/share/op-dbus/ui-manifests/3tched-ui.json` in the readonly release.
3. WHEN finalize runs on a new guest seed and the UI stage is present, THE
   Golden System SHALL install the guest tree and `CHAT_UI_DIR`.

## Requirement 4: Atomic activate and rollback

**User Story:** As the operator, I want the GUI to flip with the backend and
roll back with it when health checks fail.

### Acceptance

1. WHEN activate runs with `--apply`, THE Golden System SHALL stage the UI under
   `/usr/local/libexec/op-dbus/releases/<sha12>-<id>/ui` and flip
   `dashboard-release` to that tree.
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
