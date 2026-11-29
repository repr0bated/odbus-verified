# Sourced by golden.sh. Builds the pinned 3tched.com GUI into the permanent
# build OS, records it on the execution receipt, and swaps it with the
# backend under the same activation/auto-rollback transaction.
# Dry-run is the default (APPLY=0). Never mutates the external UI checkout.

UI_PIN_REL=vendor/3tched-ui/source.pin.json
UI_SOURCE_SCHEMA_REL=deploy/config/3tched-ui-source.schema.json
UI_MANIFEST_SCHEMA_REL=deploy/config/3tched-ui-manifest.schema.json
UI_HOST_STAGE=/usr/local/share/op-dbus/dashboard
UI_GUEST_STAGE=/usr/local/share/op-browser-ui
UI_MANIFEST_PATH=/usr/share/op-dbus/ui-manifests/3tched-ui.json
ACT_UI_LIVE=${GOLDEN_UI_LIVE:-/usr/local/share/op-dbus/dashboard-release}

ui_pin_path() { printf '%s/%s' "$SOURCE_REPO" "$UI_PIN_REL"; }
ui_source_schema_path() { printf '%s/%s' "$SOURCE_REPO" "$UI_SOURCE_SCHEMA_REL"; }
ui_manifest_schema_path() { printf '%s/%s' "$SOURCE_REPO" "$UI_MANIFEST_SCHEMA_REL"; }

# Structural validation derived from the JSON schemas (source of truth).
# Keeps Golden free of a Python jsonschema dependency on the build OS.
ui_validate_pin() {
    local pin=$1
    [[ -f $pin && ! -L $pin ]] || die "UI pin absent: $pin"
    jq -e '
      .format == "opdbus.3tched-ui-source.v1"
      and (.source.repo_url == "https://github.com/repr0bated/3tched.com")
      and (.source.branch | type == "string" and test("^[A-Za-z0-9._/-]+$"))
      and (.source.commit | test("^[0-9a-f]{40}$"))
      and .build.command == "npm run build"
      and (.build.node_max_old_space_mb | type == "number" and . >= 512 and . <= 4096)
      and (.build.default_jobs | type == "number" and . >= 1 and . <= 2)
      and .artifacts.host_dashboard == "/usr/local/share/op-dbus/dashboard"
      and .artifacts.guest_browser_ui == "/usr/local/share/op-browser-ui"
      and .artifacts.manifest == "/usr/share/op-dbus/ui-manifests/3tched-ui.json"
    ' "$pin" >/dev/null || die "UI pin failed schema contract: $pin"
}

ui_validate_manifest() {
    local manifest=$1
    [[ -f $manifest && ! -L $manifest ]] || die "UI manifest absent: $manifest"
    jq -e '
      .format == "opdbus.3tched-ui-repo.v1"
      and (.source.repo_url | type == "string" and length > 0)
      and (.source.branch | type == "string" and length > 0)
      and (.source.commit | test("^[0-9a-f]{40}$"))
      and .source.worktree == "pinned-commit"
      and (.artifact.tree_sha256 | test("^[0-9a-f]{64}$"))
      and .artifact.host_base == "/usr/local/share/op-dbus/dashboard"
      and .artifact.guest_base == "/usr/local/share/op-browser-ui"
    ' "$manifest" >/dev/null || die "UI manifest failed schema contract: $manifest"
}

ui_tree_sha256() {
    local root=$1 rel
    [[ -d $root && ! -L $root ]] || die "UI tree absent: $root"
    # Content + relative path only so host/guest/release copies share one digest.
    (
        CDPATH='' cd -- "$root" || exit 1
        find . -type f -print | sort |
            while IFS= read -r rel; do
                sha256sum -- "$rel"
            done
    ) | sha256sum | cut -d' ' -f1
}

ui_repo_path() {
    local fallback=/srv/git/3tched.com
    normalize_path "$(setting GOLDEN_UI_REPO "$fallback")"
}

ui_jobs() {
    local pin_jobs default
    pin_jobs=$(jq -er '.build.default_jobs' "$(ui_pin_path)")
    default=$pin_jobs
    # Cap to Golden --jobs / GOLDEN_CARGO_JOBS, never above 2 (VPS OOM).
    if [[ ${JOBS:-} =~ ^[1-9][0-9]*$ ]]; then
        if (( JOBS < default )); then default=$JOBS; fi
    fi
    if (( default > 2 )); then default=2; fi
    printf '%s' "$default"
}

ui_require_repo_at_pin() {
    local repo=$1 commit=$2
    [[ -d $repo && -f $repo/package.json && ! -L $repo/package.json ]] ||
        die "UI repository missing package.json: $repo"
    [[ $(git -c safe.directory="$repo" -C "$repo" rev-parse --verify HEAD) == "$commit" ]] ||
        die "UI repository HEAD differs from pin $commit (at $repo); check out the pinned commit before --apply"
    grep -q '"@json-render/svelte"' "$repo/package.json" && grep -q '"svelte"' "$repo/package.json" ||
        die "UI repository is not the Svelte/@json-render/svelte app: $repo"
}

plan_ui_build() {
    local pin commit branch jobs mem repo
    pin=$(ui_pin_path)
    ui_validate_pin "$pin"
    commit=$(jq -er .source.commit "$pin")
    branch=$(jq -er .source.branch "$pin")
    jobs=$(ui_jobs)
    mem=$(jq -er .build.node_max_old_space_mb "$pin")
    repo=$(ui_repo_path)
    would "validate UI pin $UI_PIN_REL against $UI_SOURCE_SCHEMA_REL"
    would "build 3tched.com GUI at pinned $branch@$commit from $repo (jobs=$jobs, NODE_OPTIONS=--max-old-space-size=$mem)"
    would "stage host assets at $WORK$UI_HOST_STAGE and guest assets at $WORK$UI_GUEST_STAGE"
    would "write $WORK$UI_MANIFEST_PATH (format opdbus.3tched-ui-repo.v1)"
    would "record ui.commit/ui.tree_sha256 on execution-receipt.json"
}

# Sync a built dist/ into a destination directory (replace contents).
ui_sync_tree() {
    local src=$1 dest=$2
    [[ -f $src/index.html && -d $src/assets ]] || die "UI dist incomplete: $src"
    install -d -m 0755 -- "$dest"
    # Replace only the SPA payload; leave sibling mounts alone on live hosts.
    if [[ -d $dest/assets ]]; then rm -rf -- "$dest/assets"; fi
    find "$dest" -mindepth 1 -maxdepth 1 ! -name assets -print0 2>/dev/null |
        while IFS= read -r -d '' entry; do
            case ${entry##*/} in index.html|*.js|*.css|*.svg|*.png|*.ico|*.woff*|*.map|robots.txt|favicon.*)
                rm -rf -- "$entry" ;;
            esac
        done
    cp -a -- "$src/." "$dest/"
    [[ -f $dest/index.html && -d $dest/assets ]] || die "UI sync incomplete: $dest"
}

do_ui_build() {
    local pin commit branch jobs mem repo owner tmp dist tree manifest_tmp host_dest guest_dest man_dest
    pin=$(ui_pin_path)
    ui_validate_pin "$pin"
    [[ -f $(ui_source_schema_path) && -f $(ui_manifest_schema_path) ]] ||
        die 'UI JSON schemas absent from source repository'
    if [[ $APPLY != 1 ]]; then plan_ui_build; return; fi
    commit=$(jq -er .source.commit "$pin")
    branch=$(jq -er .source.branch "$pin")
    jobs=$(ui_jobs)
    mem=$(jq -er .build.node_max_old_space_mb "$pin")
    repo=$(ui_repo_path)
    ui_require_repo_at_pin "$repo" "$commit"
    [[ -d $repo/node_modules ]] || die "UI node_modules missing at $repo (npm ci there once; Golden reuses it read-only)"
    command -v npm >/dev/null 2>&1 || die 'npm is required to build the pinned UI'
    command -v node >/dev/null 2>&1 || die 'node is required to build the pinned UI'
    owner=$(stat -c %U "$repo")
    tmp=$(mktemp -d /tmp/golden-ui.XXXXXX)
    trap 'rm -rf -- "$tmp"' RETURN
    git -c safe.directory="$repo" -C "$repo" archive --format=tar "$commit" | tar -x -C "$tmp" ||
        die "cannot export pinned UI commit $commit from $repo"
    ln -s "$repo/node_modules" "$tmp/node_modules"
    log "building UI assets from pinned $branch@$commit (jobs=$jobs, heap=${mem}m)"
    # Prefer /usr/local/bin/node (v22) when present; keep jobs and heap low for the VPS.
    if [[ $(id -u) == 0 && $owner != root ]]; then
        chown -R "$owner" "$tmp"
        sudo -n -u "$owner" -- env "HOME=$(getent passwd "$owner" | cut -d: -f6)" \
            "PATH=/usr/local/bin:$PATH" \
            "NODE_OPTIONS=--max-old-space-size=$mem" \
            "UV_THREADPOOL_SIZE=$jobs" \
            "SVELTEKIT_BASE_PATH=" \
            npm --prefix "$tmp" run build || die "UI build failed for pinned commit $commit"
    else
        PATH="/usr/local/bin:$PATH" \
            NODE_OPTIONS="--max-old-space-size=$mem" \
            UV_THREADPOOL_SIZE="$jobs" \
            SVELTEKIT_BASE_PATH='' \
            npm --prefix "$tmp" run build || die "UI build failed for pinned commit $commit"
    fi
    dist=$tmp/dist
    [[ -f $dist/index.html && -d $dist/assets ]] || die "UI build produced no dist/index.html for $commit"
    host_dest=$WORK$UI_HOST_STAGE
    guest_dest=$WORK$UI_GUEST_STAGE
    man_dest=$WORK$UI_MANIFEST_PATH
    ui_sync_tree "$dist" "$host_dest"
    ui_sync_tree "$dist" "$guest_dest"
    tree=$(ui_tree_sha256 "$host_dest")
    [[ $(ui_tree_sha256 "$guest_dest") == "$tree" ]] || die 'host and guest UI trees diverge after sync'
    install -d -m 0755 -- "$(dirname -- "$man_dest")"
    manifest_tmp=$(mktemp "$WORK/usr/share/op-dbus/ui-manifests/.3tched-ui.XXXXXX")
    jq -n --arg url "$(jq -er .source.repo_url "$pin")" --arg branch "$branch" \
        --arg commit "$commit" --arg tree "$tree" \
        '{format:"opdbus.3tched-ui-repo.v1",
          source:{repo_url:$url,branch:$branch,commit:$commit,worktree:"pinned-commit"},
          artifact:{tree_sha256:$tree,host_base:"/usr/local/share/op-dbus/dashboard",guest_base:"/usr/local/share/op-browser-ui"}}' \
        >"$manifest_tmp"
    ui_validate_manifest "$manifest_tmp"
    chmod 0644 "$manifest_tmp"
    sync -f "$manifest_tmp"
    mv -T -- "$manifest_tmp" "$man_dest"
    sync -f "$(dirname -- "$man_dest")"
    log "staged UI $commit tree_sha256=$tree into host+guest paths"
}

verify_ui_stage() {
    local base=$1 pin_commit receipt_ui manifest=$1$UI_MANIFEST_PATH host=$1$UI_HOST_STAGE guest=$1$UI_GUEST_STAGE tree
    [[ -f $manifest ]] || die "release missing UI manifest: $manifest"
    ui_validate_manifest "$manifest"
    [[ -f $host/index.html && -d $host/assets ]] || die "release missing host UI: $host"
    [[ -f $guest/index.html && -d $guest/assets ]] || die "release missing guest UI: $guest"
    tree=$(ui_tree_sha256 "$host")
    [[ $tree == "$(jq -er .artifact.tree_sha256 "$manifest")" ]] || die 'host UI tree differs from manifest'
    [[ $(ui_tree_sha256 "$guest") == "$tree" ]] || die 'guest UI tree differs from host'
    pin_commit=$(jq -er .source.commit "$(ui_pin_path)")
    [[ $(jq -er .source.commit "$manifest") == "$pin_commit" ]] ||
        die "staged UI commit differs from current pin $pin_commit"
    if [[ -f $base/opt/op-build/execution-receipt.json ]]; then
        receipt_ui=$(jq -c '.ui // empty' "$base/opt/op-build/execution-receipt.json")
        [[ -n $receipt_ui ]] || die 'execution receipt missing ui block'
        jq -ne --argjson ui "$receipt_ui" --arg commit "$pin_commit" --arg tree "$tree" \
            '$ui.format=="opdbus.3tched-ui-repo.v1" and $ui.commit==$commit and $ui.tree_sha256==$tree' \
            >/dev/null || die 'execution receipt ui block mismatches staged assets'
    fi
}

# Merge the UI provenance into an existing execution receipt (after cargo artifacts).
ui_record_on_receipt() {
    local receipt=$WORK/opt/op-build/execution-receipt.json manifest=$WORK$UI_MANIFEST_PATH tmp
    [[ -f $receipt && -f $manifest ]] || die 'UI receipt recording requires execution receipt and UI manifest'
    ui_validate_manifest "$manifest"
    tmp=$(mktemp "$WORK/opt/op-build/.execution-receipt.XXXXXX")
    jq --argjson ui "$(jq -c '{format,commit:.source.commit,tree_sha256:.artifact.tree_sha256,repo_url:.source.repo_url,branch:.source.branch}' "$manifest")" \
        '.ui=$ui' "$receipt" >"$tmp"
    jq -e '.exit==0 and (.ui.commit|test("^[0-9a-f]{40}$")) and (.ui.tree_sha256|test("^[0-9a-f]{64}$"))' "$tmp" >/dev/null ||
        die 'failed to attach ui block to execution receipt'
    chmod 0644 "$tmp"; sync -f "$tmp"
    mv -T -- "$tmp" "$receipt"; sync -f "$WORK/opt/op-build"
}

act_ui_release_dir() {
    local rid=$1
    printf '%s/%s/ui' "$ACT_RELEASES" "$rid"
}

act_print_ui_plan() {
    local rid src man tree cur resolved cursha new pin
    rid=$(act_release_id || true)
    src=$(act_live_os)
    man=$src$UI_MANIFEST_PATH
    pin=${SOURCE_REPO:+$SOURCE_REPO/$UI_PIN_REL}
    printf '\n  UI (3tched.com): swap with backend under the same auto-rollback\n'
    printf '    pin: %s\n' "${pin:-$UI_PIN_REL}"
    if [[ -f $man ]]; then
        printf '    staged commit: %s\n' "$(jq -r .source.commit "$man")"
        printf '    tree_sha256:   %s\n' "$(jq -r .artifact.tree_sha256 "$man")"
        printf '    host stage:    %s%s\n' "$src" "$UI_HOST_STAGE"
        printf '    guest stage:   %s%s (seed/import path)\n' "$src" "$UI_GUEST_STAGE"
    else
        printf '    staged:        ABSENT (build/cut must stage the pinned GUI first)\n'
    fi
    cur=$ACT_PREFIX$ACT_UI_LIVE
    resolved=$(readlink -f -- "$cur" 2>/dev/null || printf '%s' "$cur")
    cursha=absent
    if [[ -d $resolved ]]; then cursha=$(ui_tree_sha256 "$resolved" 2>/dev/null || printf 'unreadable'); fi
    new=$(act_ui_release_dir "${rid:-?}")
    printf '    live path:     %s -> %s  tree=%s\n' "$cur" "$resolved" "$cursha"
    printf '    new:           %s/  (copied from live slot host dashboard)\n' "$new"
    printf '    rollback:      prior symlink/target restored with service owners\n'
}

act_stage_ui() {
    local rid=$1 src=$2 stage tree man
    man=$src$UI_MANIFEST_PATH
    ui_validate_manifest "$man"
    [[ -f $src$UI_HOST_STAGE/index.html ]] || die "live slot missing host UI"
    stage=$(act_ui_release_dir "$rid")
    install -d -m 0755 -- "$stage"
    ui_sync_tree "$src$UI_HOST_STAGE" "$stage"
    tree=$(ui_tree_sha256 "$stage")
    [[ $tree == "$(jq -er .artifact.tree_sha256 "$man")" ]] || die 'staged release UI tree mismatches manifest'
    install -d -m 0755 -- "$(dirname -- "$stage")"
    install -m 0644 -- "$man" "$(dirname -- "$stage")/ui-manifest.json"
    log "staged UI release tree $stage sha256=$tree"
}

act_flip_ui() {
    # Flip only; ledger projection is recorded after act_write_ledger (same as opblob).
    # First conversion: live hosts often have a real directory at dashboard-release.
    # ln -sfn + mv -T cannot replace a directory (EISDIR), so move it aside (or
    # renameat2-exchange when available) before placing the golden symlink.
    # Rollback restores from the transaction tree snapshot / prior symlink.
    local rid=$1 path=$ACT_PREFIX$ACT_UI_LIVE new prev exchanged=0
    new=$(act_ui_release_dir "$rid")
    [[ -f $new/index.html ]] || die "staged UI missing index.html: $new"
    install -d -m 0755 -- "$(dirname -- "$path")"
    if [[ -L $path ]]; then
        prev=$(readlink -- "$path")
        act_flip "$path" "$new"
    elif [[ -d $path ]]; then
        prev=$ACT_RELEASES/pre-golden-ui-$(date +%Y%m%d-%H%M%S)
        install -d -m 0755 -- "$(dirname -- "$prev")"
        ln -sfn -- "$new" "$path.golden-new"
        if command -v python3 >/dev/null 2>&1 &&
            python3 - "$path.golden-new" "$path" <<'PY'
import os, sys
# renameat2(RENAME_EXCHANGE): swap the new symlink with the existing directory.
AT_FDCWD = -100
RENAME_EXCHANGE = 1 << 1
try:
    os.renameat2(AT_FDCWD, sys.argv[1], AT_FDCWD, sys.argv[2], flags=RENAME_EXCHANGE)
except (AttributeError, OSError, NotImplementedError):
    sys.exit(1)
PY
        then
            # path is now the symlink; path.golden-new holds the old directory.
            mv -T -- "$path.golden-new" "$prev" || die "cannot relocate exchanged prior UI directory to $prev"
            exchanged=1
        else
            rm -f -- "$path.golden-new"
            mv -T -- "$path" "$prev" || die "cannot move aside prior UI directory: $path"
            act_flip "$path" "$new"
        fi
        log "first UI conversion: prior directory at $prev (exchange=$exchanged)"
    else
        prev=
        act_flip "$path" "$new"
    fi
    ACT_UI_PREV=${prev:-}
    [[ $(readlink -f -- "$path") == "$(readlink -f -- "$new")" ]] || die "UI live path does not resolve to $new"
    log "flipped UI: $path -> $new (previous ${prev:-absent})"
}

act_project_ui() {
    # act_project_ui <rid>: record the already-flipped UI on the active ledger.
    local rid=$1 path=$ACT_PREFIX$ACT_UI_LIVE new sha prev=${ACT_UI_PREV:-}
    new=$(act_ui_release_dir "$rid")
    [[ -L $path ]] || die "UI live path is not a golden symlink: $path"
    [[ $(readlink -f -- "$path") == "$(readlink -f -- "$new")" ]] || die "UI live path does not resolve to $new"
    sha=$(ui_tree_sha256 "$new")
    act_ledger_put .projections.ui "$(jq -nc --arg p "$path" --arg t "$new" --arg prev "$prev" --arg sha "$sha" \
        --arg commit "$(jq -er .source.commit "$(act_live_os)$UI_MANIFEST_PATH")" \
        '{path:$p,target:$t,previous:$prev,tree_sha256:$sha,commit:$commit}')"
    log "projected UI: $path -> $new (previous ${prev:-absent}) tree_sha256=$sha"
}
