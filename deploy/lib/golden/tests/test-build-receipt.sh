#!/bin/bash
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
export GOLDEN_HOST_MOUNT=$tmp/disk GOLDEN_WORK=$tmp/disk/@opdbus-system-a GOLDEN_ROOT=$tmp/disk/@upper GOLDEN_FSID=fixture GOLDEN_WORK_UUID=fixture GOLDEN_UPPER_UUID=fixture
GOLDEN_LIB=1 source "$here/../golden.sh"
resolve_layout
# Isolate SOURCE_REPO under the fixture disk so pin/digest checks stay local.
SOURCE_REPO=$tmp/src
export GOLDEN_SOURCE_REPO=$SOURCE_REPO
mkdir -p "$SOURCE_REPO/crates" "$SOURCE_REPO/vendor/kiroween-ui/ui" "$SOURCE_REPO/deploy/config" \
    "$WORK$NATIVE_ARTIFACT_DIR" "$WORK/opt/op-build" "$WORK/usr/share/op-dbus/plugin-blobs" "$ROOT"
printf '[workspace]\nmembers=[]\n' >"$SOURCE_REPO/Cargo.toml"
printf '# lock\n' >"$SOURCE_REPO/Cargo.lock"
printf 'retained dirty source\n' >"$SOURCE_REPO/source.rs"
real_repo=$(CDPATH='' cd -- "$here/../../../.." && pwd)
cp -a -- "$real_repo/vendor/kiroween-ui/golden.pin.json" "$SOURCE_REPO/vendor/kiroween-ui/golden.pin.json"
cp -a -- "$real_repo/vendor/kiroween-ui/ui/package-lock.json" "$SOURCE_REPO/vendor/kiroween-ui/ui/package-lock.json"
cp -a -- "$real_repo/deploy/config/kiroween-ui-source.schema.json" "$SOURCE_REPO/deploy/config/"
cp -a -- "$real_repo/deploy/config/kiroween-ui-manifest.schema.json" "$SOURCE_REPO/deploy/config/"
for binary in op-grpc-bridge 3tched-fs opblob chat-route; do printf '#!/bin/sh\nexit 0\n' >"$WORK$NATIVE_ARTIFACT_DIR/$binary"; chmod 0755 "$WORK$NATIVE_ARTIFACT_DIR/$binary"; done
digest=$(source_digest "$SOURCE_REPO")
commit=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa
record_build_receipt "$digest" "$commit" false
printf '{"plugins":{}}\n' >"$WORK/usr/share/op-dbus/plugin-blobs/.manifest.json"
catsha=$(sha256sum "$WORK/usr/share/op-dbus/plugin-blobs/.manifest.json" | cut -d' ' -f1)
jq -n --arg commit "$commit" --arg digest "$digest" --arg hash "$catsha" '{exit:0,source_commit:$commit,source_digest:$digest,catalog_manifest_sha256:$hash}' >"$WORK/opt/op-build/catalog-seal-receipt.json"
# Fixture the default kiroween GUI contract that cut/activate require.
ui_configure_source
mkdir -p "$WORK$UI_HOST_STAGE/assets" "$WORK$UI_GUEST_STAGE/assets" "$WORK$(dirname -- "$UI_MANIFEST_PATH")"
printf '<html>fixture</html>\n' >"$WORK$UI_HOST_STAGE/index.html"
printf 'a\n' >"$WORK$UI_HOST_STAGE/assets/app.js"
cp -a -- "$WORK$UI_HOST_STAGE/." "$WORK$UI_GUEST_STAGE/"
uitree=$(ui_tree_sha256 "$WORK$UI_HOST_STAGE")
jq -n --arg tree "$uitree" \
  '{format:"opdbus.kiroween-ui-repo.v1",
    source:{provider:"vendored",repo_url:"https://github.com/repr0bated/subsidiary",
            path:"vendor/kiroween-ui/ui",
            lockfile_sha256:"5b4a44ce6c43854bb3f4d4b69fc1aa33e092eb60904051d26a68f014fbe27437",
            worktree:"vendored",palette:"wave"},
    artifact:{tree_sha256:$tree,host_base:"/usr/local/share/op-dbus/dashboard",
              guest_base:"/usr/local/share/op-browser-ui"}}' >"$WORK$UI_MANIFEST_PATH"
ui_record_on_receipt
verify_release_inputs "$WORK" "$SOURCE_REPO"
# Mutate a required source input so the digest gate fires.
printf 'changed\n' >>"$SOURCE_REPO/Cargo.toml"
if (verify_release_inputs "$WORK" "$SOURCE_REPO") 2>/dev/null; then echo 'accepted changed source' >&2; exit 1; fi
printf '[workspace]\nmembers=[]\n' >"$SOURCE_REPO/Cargo.toml"
printf 'stale\n' >>"$WORK$NATIVE_ARTIFACT_DIR/op-grpc-bridge"
if (verify_release_inputs "$WORK" "$SOURCE_REPO") 2>/dev/null; then echo 'accepted stale artifact' >&2; exit 1; fi
# A caller-supplied pair must be preserved and verified together.
mkdir -p "$WORK/opt/custom"
printf 'capture\n' >"$WORK/opt/custom/threetched"; chmod 0755 "$WORK/opt/custom/threetched"
sha=$(sha256sum "$WORK/opt/custom/threetched" | cut -d' ' -f1)
printf '{"artifact":{"sha256":"%s"}}\n' "$sha" >"$WORK/opt/custom/manifest.json"
THREETCHED_CAPTURE_BIN=/opt/custom/threetched THREETCHED_CAPTURE_MANIFEST=/opt/custom/manifest.json capture_pair
[[ $CAPTURE_BIN == /opt/custom/threetched && $CAPTURE_MANIFEST == /opt/custom/manifest.json ]]
if (THREETCHED_CAPTURE_BIN=/opt/custom/threetched THREETCHED_CAPTURE_MANIFEST= capture_pair) 2>/dev/null; then echo 'accepted unpaired capture' >&2; exit 1; fi
# The actual existing lifecycle lock is held, rather than a second dispatcher.
exec 9>"$ROOT/.golden.lock"; flock -n 9; require_lifecycle_lock
APPLY=1 WITH_BUILD=0
assert_no_cargo() { die 'fixture Cargo owner is active'; }
if (do_cut) 2>/dev/null; then echo 'cut accepted active Cargo' >&2; exit 1; fi
[[ ! -f $CANDIDATE_STATE ]]
echo 'provenance/capture/lock regressions passed'
