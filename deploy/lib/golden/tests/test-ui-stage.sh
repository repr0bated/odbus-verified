#!/usr/bin/env bash
# Dry-run / schema regressions for the Golden UI stage.
# Default source is vendored kiroween pop-art; 3tched.com is an explicit fallback.
# No npm network required for these checks (vendored pin/schema only).
set -euo pipefail
HERE=$(CDPATH='' cd -- "$(dirname -- "$(readlink -f -- "$0")")" && pwd)
REPO=$(CDPATH='' cd -- "$HERE/../../../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

export GOLDEN_HOST_MOUNT=$tmp/disk
export GOLDEN_WORK=$tmp/disk/@opdbus-system-a
export GOLDEN_ROOT=$tmp/disk/@upper
export GOLDEN_FSID=fixture GOLDEN_WORK_UUID=fixture GOLDEN_UPPER_UUID=fixture
export GOLDEN_SOURCE_REPO=$REPO
# Default: kiroween pop-art primary.
unset GOLDEN_UI_SOURCE || true
GOLDEN_LIB=1 source "$HERE/../golden.sh"
resolve_layout
JOBS=1 APPLY=0

mkdir -p "$WORK" "$ROOT"

# --- primary: kiroween ---
ui_validate_pin "$(ui_pin_path)"
test "$(ui_source_id)" = kiroween
test -f "$(ui_source_schema_path)"
test -f "$(ui_manifest_schema_path)"
test "$(jq -er .source.lockfile_sha256 "$(ui_pin_path)")" = 5b4a44ce6c43854bb3f4d4b69fc1aa33e092eb60904051d26a68f014fbe27437
test "$(ui_jobs)" = 1
# Lockfile on disk matches the pin.
test "$(sha256sum -- "$REPO/vendor/kiroween-ui/ui/package-lock.json" | cut -d' ' -f1)" = \
    "$(jq -er .source.lockfile_sha256 "$(ui_pin_path)")"

out=$(plan_ui_build 2>&1)
case $out in
    *"would: validate UI pin vendor/kiroween-ui/golden.pin.json"*) ;;
    *) printf 'missing kiroween pin plan line\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"kiroween pop-art"*) ;;
    *) printf 'missing kiroween label in plan\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"host assets at"*"usr/local/share/op-dbus/dashboard"*) ;;
    *) printf 'missing host stage plan\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"guest assets at"*"usr/local/share/op-browser-ui"*) ;;
    *) printf 'missing guest stage plan\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"preserve dashboard/compliance"*) ;;
    *) printf 'missing compliance preserve note\n%s\n' "$out" >&2; exit 1 ;;
esac

do_ui_build >/dev/null
test ! -e "$WORK$UI_HOST_STAGE"
test ! -e "$WORK$UI_GUEST_STAGE"

# Manifest schema contract (kiroween).
man=$tmp/manifest.json
jq -n \
  '{format:"opdbus.kiroween-ui-repo.v1",
    source:{provider:"vendored",repo_url:"https://github.com/repr0bated/subsidiary",
            path:"vendor/kiroween-ui/ui",
            lockfile_sha256:"5b4a44ce6c43854bb3f4d4b69fc1aa33e092eb60904051d26a68f014fbe27437",
            worktree:"vendored",palette:"wave"},
    artifact:{tree_sha256:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              host_base:"/usr/local/share/op-dbus/dashboard",
              guest_base:"/usr/local/share/op-browser-ui"}}' >"$man"
ui_validate_manifest "$man"
if (jq '.format="bad"' "$man" >"$man.bad" && ui_validate_manifest "$man.bad") 2>/dev/null; then
    echo 'accepted invalid UI manifest' >&2
    exit 1
fi

# ui_sync_tree must preserve compliance/.
spa=$tmp/spa
mkdir -p "$spa/assets" "$tmp/dest/compliance"
printf '<html>spa</html>\n' >"$spa/index.html"
printf 'a\n' >"$spa/assets/app.js"
printf 'keep-me\n' >"$tmp/dest/compliance/index.html"
ui_sync_tree "$spa" "$tmp/dest"
test -f "$tmp/dest/compliance/index.html"
test "$(cat "$tmp/dest/compliance/index.html")" = 'keep-me'
test -f "$tmp/dest/index.html"

# plan_build must advertise the UI step.
plan_out=$(plan_build 2>&1 || true)
case $plan_out in
    *"kiroween pop-art"*) ;;
    *) printf 'plan_build omitted kiroween UI\n%s\n' "$plan_out" >&2; exit 1 ;;
esac

# --- fallback: 3tched.com (explicit) ---
export GOLDEN_UI_SOURCE=3tched.com
ui_validate_pin "$(ui_pin_path)"
test "$(ui_source_id)" = 3tched.com
test "$(jq -er .source.commit "$(ui_pin_path)")" = 605376bff42e87fd858fdd536e63af7728d5d10b
fb=$(plan_ui_build 2>&1)
case $fb in
    *"vendor/3tched-ui/source.pin.json"*) ;;
    *) printf 'fallback plan missing 3tched pin\n%s\n' "$fb" >&2; exit 1 ;;
esac
case $fb in
    *"3tched.com (explicit fallback)"*) ;;
    *) printf 'fallback plan missing label\n%s\n' "$fb" >&2; exit 1 ;;
esac

echo 'ui-stage dry-run/schema regressions passed'
