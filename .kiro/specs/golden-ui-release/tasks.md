# Tasks: Golden UI release

- [x] 1. Add pin + JSON schemas under `vendor/3tched-ui` and `deploy/config`
- [x] 2. Implement `deploy/lib/golden/ui-stage.sh` (plan/build/verify/activate helpers)
- [x] 3. Wire build receipt, cut verification, activate flip, transaction rollback
- [x] 4. Extend `17-finalize-golden-runtime.sh` for guest UI + optional chat-route
- [x] 5. Document in `deploy/lib/golden/README.md` and `PRODUCTION-UI.md`
- [x] 6. Dry-run/schema tests under `deploy/lib/golden/tests/`
- [ ] 7. Owner: VPS confirmation commands in `PRODUCTION-UI.md`, then Golden `--apply`
- [ ] 8. After chat-route crate lands in this repo: confirm finalize installs the binary
