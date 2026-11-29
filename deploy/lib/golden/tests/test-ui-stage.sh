#!/usr/bin/env bash
# Dry-run / schema regressions for the pinned 3tched.com GUI stage.
# No npm, no VPS paths, no host mutations.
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
GOLDEN_LIB=1 source "$HERE/../golden.sh"
resolve_layout
JOBS=1 APPLY=0

mkdir -p "$WORK" "$ROOT"

# Pin and schemas must validate.
ui_validate_pin "$(ui_pin_path)"
test -f "$(ui_source_schema_path)"
test -f "$(ui_manifest_schema_path)"
test "$(jq -er .source.commit "$(ui_pin_path)")" = 605376bff42e87fd858fdd536e63af7728d5d10b
test "$(ui_jobs)" = 1

out=$(plan_ui_build 2>&1)
case $out in
    *"would: validate UI pin vendor/3tched-ui/source.pin.json"*) ;;
    *) printf 'missing pin plan line\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"605376bff42e87fd858fdd536e63af7728d5d10b"*) ;;
    *) printf 'missing pinned commit in plan\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"host assets at"*"usr/local/share/op-dbus/dashboard"*) ;;
    *) printf 'missing host stage plan\n%s\n' "$out" >&2; exit 1 ;;
esac
case $out in
    *"guest assets at"*"usr/local/share/op-browser-ui"*) ;;
    *) printf 'missing guest stage plan\n%s\n' "$out" >&2; exit 1 ;;
esac

# APPLY=0 build path must not create assets.
do_ui_build >/dev/null
test ! -e "$WORK$UI_HOST_STAGE"
test ! -e "$WORK$UI_GUEST_STAGE"

# Manifest schema contract.
man=$tmp/manifest.json
jq -n \
  '{format:"opdbus.3tched-ui-repo.v1",
    source:{repo_url:"https://github.com/repr0bated/3tched.com",branch:"dev",
            commit:"605376bff42e87fd858fdd536e63af7728d5d10b",worktree:"pinned-commit"},
    artifact:{tree_sha256:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              host_base:"/usr/local/share/op-dbus/dashboard",
              guest_base:"/usr/local/share/op-browser-ui"}}' >"$man"
ui_validate_manifest "$man"
if (jq '.format="bad"' "$man" >"$man.bad" && ui_validate_manifest "$man.bad") 2>/dev/null; then
    echo 'accepted invalid UI manifest' >&2
    exit 1
fi

# plan_build must advertise the UI step.
plan_out=$(plan_build 2>&1 || true)
case $plan_out in
    *"3tched.com GUI at pinned"*) ;;
    *) printf 'plan_build omitted UI\n%s\n' "$plan_out" >&2; exit 1 ;;
esac

echo 'ui-stage dry-run/schema regressions passed'
