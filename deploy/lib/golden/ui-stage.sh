# Sourced by golden.sh. Builds the selected GUI into the permanent build OS,
# records it on the execution receipt, and swaps it with the backend under the
# same activation/auto-rollback transaction.
#
# Default source (Kiroween hackathon): vendored pop-art at vendor/kiroween-ui/
# (BIG WAVE palette). Explicit fallback: GOLDEN_UI_SOURCE=3tched.com uses the
# external 3tched.com pin (off by default). Dry-run is the default (APPLY=0).

UI_HOST_STAGE=/usr/local/share/op-dbus/dashboard
UI_GUEST_STAGE=/usr/local/share/op-browser-ui
ACT_UI_LIVE=${GOLDEN_UI_LIVE:-/usr/local/share/op-dbus/dashboard-release}

# Selectable sources. Default is the vendored kiroween pop-art canvas.
ui_source_id() {
    local raw
    raw=$(setting GOLDEN_UI_SOURCE kiroween)
    case $raw in
        kiroween|kiroween-ui|pop-art|popart) printf 'kiroween' ;;
        3tched.com|3tched|threetched.com) printf '3tched.com' ;;
        *) die "unknown GOLDEN_UI_SOURCE='$raw' (want kiroween or 3tched.com)" ;;
    esac
}

ui_configure_source() {
    case $(ui_source_id) in
        kiroween)
            UI_PIN_REL=vendor/kiroween-ui/golden.pin.json
            UI_SOURCE_SCHEMA_REL=deploy/config/kiroween-ui-source.schema.json
            UI_MANIFEST_SCHEMA_REL=deploy/config/kiroween-ui-manifest.schema.json
            UI_MANIFEST_PATH=/usr/share/op-dbus/ui-manifests/kiroween-ui.json
            UI_MANIFEST_FORMAT=opdbus.kiroween-ui-repo.v1
            UI_LABEL='kiroween pop-art (BIG WAVE)'
            ;;
        3tched.com)
            UI_PIN_REL=vendor/3tched-ui/source.pin.json
            UI_SOURCE_SCHEMA_REL=deploy/config/3tched-ui-source.schema.json
            UI_MANIFEST_SCHEMA_REL=deploy/config/3tched-ui-manifest.schema.json
            UI_MANIFEST_PATH=/usr/share/op-dbus/ui-manifests/3tched-ui.json
            UI_MANIFEST_FORMAT=opdbus.3tched-ui-repo.v1
            UI_LABEL='3tched.com (explicit fallback)'
            ;;
    esac
}

ui_pin_path() { ui_configure_source; printf '%s/%s' "$SOURCE_REPO" "$UI_PIN_REL"; }
ui_source_schema_path() { ui_configure_source; printf '%s/%s' "$SOURCE_REPO" "$UI_SOURCE_SCHEMA_REL"; }
ui_manifest_schema_path() { ui_configure_source; printf '%s/%s' "$SOURCE_REPO" "$UI_MANIFEST_SCHEMA_REL"; }

ui_validate_pin() {
    local pin=$1
    ui_configure_source
    [[ -f $pin && ! -L $pin ]] || die "UI pin absent: $pin"
    case $(ui_source_id) in
        kiroween)
            jq -e '
              .format == "opdbus.kiroween-ui-source.v1"
              and .provider == "vendored"
              and .source.repo_url == "https://github.com/repr0bated/subsidiary"
              and .source.path == "vendor/kiroween-ui/ui"
              and .source.lockfile == "vendor/kiroween-ui/ui/package-lock.json"
              and (.source.lockfile_sha256 | test("^[0-9a-f]{64}$"))
              and .build.command == "npm run build"
              and .build.out_dir == "build"
              and (.build.node_max_old_space_mb | type == "number" and . >= 512 and . <= 4096)
              and (.build.default_jobs | type == "number" and . >= 1 and . <= 2)
              and .artifacts.host_dashboard == "/usr/local/share/op-dbus/dashboard"
              and .artifacts.guest_browser_ui == "/usr/local/share/op-browser-ui"
              and .artifacts.manifest == "/usr/share/op-dbus/ui-manifests/kiroween-ui.json"
            ' "$pin" >/dev/null || die "UI pin failed kiroween schema contract: $pin"
            ;;
        3tched.com)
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
            ' "$pin" >/dev/null || die "UI pin failed 3tched.com schema contract: $pin"
            ;;
    esac
}

ui_validate_manifest() {
    local manifest=$1
    ui_configure_source
    [[ -f $manifest && ! -L $manifest ]] || die "UI manifest absent: $manifest"
    case $(ui_source_id) in
        kiroween)
            jq -e '
              .format == "opdbus.kiroween-ui-repo.v1"
              and .source.provider == "vendored"
              and (.source.repo_url | type == "string" and length > 0)
              and (.source.path | type == "string" and length > 0)
              and (.source.lockfile_sha256 | test("^[0-9a-f]{64}$"))
              and .source.worktree == "vendored"
              and (.artifact.tree_sha256 | test("^[0-9a-f]{64}$"))
              and .artifact.host_base == "/usr/local/share/op-dbus/dashboard"
              and .artifact.guest_base == "/usr/local/share/op-browser-ui"
            ' "$manifest" >/dev/null || die "UI manifest failed kiroween schema contract: $manifest"
            ;;
        3tched.com)
            jq -e '
              .format == "opdbus.3tched-ui-repo.v1"
              and (.source.repo_url | type == "string" and length > 0)
              and (.source.branch | type == "string" and length > 0)
              and (.source.commit | test("^[0-9a-f]{40}$"))
              and .source.worktree == "pinned-commit"
              and (.artifact.tree_sha256 | test("^[0-9a-f]{64}$"))
              and .artifact.host_base == "/usr/local/share/op-dbus/dashboard"
              and .artifact.guest_base == "/usr/local/share/op-browser-ui"
            ' "$manifest" >/dev/null || die "UI manifest failed 3tched.com schema contract: $manifest"
            ;;
    esac
}

ui_tree_sha256() {
    # Hash the SPA payload only. Exclude host-only siblings such as compliance/
    # (door serves /compliance from dashboard/compliance; Golden must not fold
    # that tree into the UI digest or require it on the guest).
    local root=$1 rel
    [[ -d $root && ! -L $root ]] || die "UI tree absent: $root"
    (
        CDPATH='' cd -- "$root" || exit 1
        find . -type f ! -path './compliance' ! -path './compliance/*' -print | sort |
            while IFS= read -r rel; do
                sha256sum -- "$rel"
            done
    ) | sha256sum | cut -d' ' -f1
}

ui_repo_path() {
    # External checkout used only for the 3tched.com fallback.
    local fallback=/srv/git/3tched.com
    normalize_path "$(setting GOLDEN_UI_REPO "$fallback")"
}

ui_vendored_path() {
    printf '%s/vendor/kiroween-ui/ui' "$SOURCE_REPO"
}

ui_jobs() {
    local pin_jobs default
    pin_jobs=$(jq -er '.build.default_jobs' "$(ui_pin_path)")
    default=$pin_jobs
    if [[ ${JOBS:-} =~ ^[1-9][0-9]*$ ]]; then
        if (( JOBS < default )); then default=$JOBS; fi
    fi
    if (( default > 2 )); then default=2; fi
    printf '%s' "$default"
}

ui_require_3tched_repo_at_pin() {
    local repo=$1 commit=$2
    [[ -d $repo && -f $repo/package.json && ! -L $repo/package.json ]] ||
        die "UI repository missing package.json: $repo"
    [[ $(git -c safe.directory="$repo" -C "$repo" rev-parse --verify HEAD) == "$commit" ]] ||
        die "UI repository HEAD differs from pin $commit (at $repo); check out the pinned commit before --apply"
    grep -q '"@json-render/svelte"' "$repo/package.json" && grep -q '"svelte"' "$repo/package.json" ||
        die "UI repository is not the Svelte/@json-render/svelte app: $repo"
}

ui_require_vendored_at_pin() {
    local root=$1 pin=$2 lock want got
    [[ -d $root && -f $root/package.json && -f $root/package-lock.json ]] ||
        die "vendored UI missing package.json/lock at $root"
    grep -q '"@json-render/svelte"' "$root/package.json" && grep -q '"svelte"' "$root/package.json" ||
        die "vendored UI is not the Svelte/@json-render/svelte app: $root"
    lock=$SOURCE_REPO/$(jq -er .source.lockfile "$pin")
    [[ -f $lock ]] || die "vendored UI lockfile absent: $lock"
    want=$(jq -er .source.lockfile_sha256 "$pin")
    got=$(sha256sum -- "$lock" | cut -d' ' -f1)
    [[ $got == "$want" ]] || die "vendored UI lockfile sha256 mismatch (pin=$want got=$got)"
}

plan_ui_build() {
    local pin jobs mem
    pin=$(ui_pin_path)
    ui_validate_pin "$pin"
    jobs=$(ui_jobs)
    mem=$(jq -er .build.node_max_old_space_mb "$pin")
    would "validate UI pin $UI_PIN_REL against $UI_SOURCE_SCHEMA_REL (source=$(ui_source_id))"
    case $(ui_source_id) in
        kiroween)
            would "build $UI_LABEL from vendored $(jq -er .source.path "$pin") (lock=$(jq -er .source.lockfile_sha256 "$pin"); jobs=$jobs, NODE_OPTIONS=--max-old-space-size=$mem, npm ci --prefer-offline)"
            ;;
        3tched.com)
            would "build $UI_LABEL at pinned $(jq -er .source.branch "$pin")@$(jq -er .source.commit "$pin") from $(ui_repo_path) (jobs=$jobs, NODE_OPTIONS=--max-old-space-size=$mem)"
            ;;
    esac
    would "stage host assets at $WORK$UI_HOST_STAGE and guest assets at $WORK$UI_GUEST_STAGE (preserve dashboard/compliance)"
    would "write $WORK$UI_MANIFEST_PATH (format $UI_MANIFEST_FORMAT)"
    would "record ui block on execution-receipt.json"
}

# Sync a built SPA into a destination directory (replace SPA payload only).
# Explicitly preserves sibling trees such as compliance/ under the host dashboard.
ui_sync_tree() {
    local src=$1 dest=$2
    [[ -f $src/index.html && -d $src/assets ]] || die "UI dist incomplete: $src"
    install -d -m 0755 -- "$dest"
    if [[ -d $dest/assets ]]; then rm -rf -- "$dest/assets"; fi
    find "$dest" -mindepth 1 -maxdepth 1 ! -name assets -print0 2>/dev/null |
        while IFS= read -r -d '' entry; do
            case ${entry##*/} in
                compliance)
                    # Door serves /compliance from dashboard/compliance; never wipe it.
                    continue ;;
                index.html|preview.html|*.js|*.css|*.svg|*.png|*.ico|*.woff*|*.map|robots.txt|favicon.*)
                    rm -rf -- "$entry" ;;
            esac
        done
    cp -a -- "$src/." "$dest/"
    [[ -f $dest/index.html && -d $dest/assets ]] || die "UI sync incomplete: $dest"
}

ui_npm_ci() {
    local dir=$1
    # Prefer a fully offline install from the vendored lockfile; fall back to
    # prefer-offline so a warm npm cache still avoids network surprises.
    if npm --prefix "$dir" ci --offline --no-audit --no-fund; then
        return 0
    fi
    log 'npm ci --offline failed; retrying with --prefer-offline'
    npm --prefix "$dir" ci --prefer-offline --no-audit --no-fund ||
        die "npm ci failed for UI at $dir"
}

ui_run_npm_build() {
    local dir=$1 mem=$2 jobs=$3 owner
    owner=$(stat -c %U "$dir")
    if [[ $(id -u) == 0 && $owner != root ]]; then
        chown -R "$owner" "$dir"
        sudo -n -u "$owner" -- env "HOME=$(getent passwd "$owner" | cut -d: -f6)" \
            "PATH=/usr/local/bin:$PATH" \
            "NODE_OPTIONS=--max-old-space-size=$mem" \
            "UV_THREADPOOL_SIZE=$jobs" \
            "SVELTEKIT_BASE_PATH=" \
            "BACKEND_REPO=$SOURCE_REPO" \
            npm --prefix "$dir" run build || die "UI build failed in $dir"
    else
        PATH="/usr/local/bin:$PATH" \
            NODE_OPTIONS="--max-old-space-size=$mem" \
            UV_THREADPOOL_SIZE="$jobs" \
            SVELTEKIT_BASE_PATH='' \
            BACKEND_REPO="$SOURCE_REPO" \
            npm --prefix "$dir" run build || die "UI build failed in $dir"
    fi
}

do_ui_build_kiroween() {
    local pin=$1 jobs=$2 mem=$3 tmp dist tree manifest_tmp host_dest guest_dest man_dest root lock_sha provenance palette
    root=$(ui_vendored_path)
    ui_require_vendored_at_pin "$root" "$pin"
    command -v npm >/dev/null 2>&1 || die 'npm is required to build the vendored UI'
    command -v node >/dev/null 2>&1 || die 'node is required to build the vendored UI'
    tmp=$(mktemp -d /tmp/golden-ui.XXXXXX)
    # Expand now and clear after firing: a RETURN trap set in a function stays
    # installed and would re-fire in the caller, where local tmp is unset (set -u).
    trap "rm -rf -- '$tmp'; trap - RETURN" RETURN
    cp -a -- "$root/." "$tmp/" || die "cannot copy vendored UI from $root"
    rm -rf -- "$tmp/node_modules" "$tmp/build" "$tmp/dist" "$tmp/.svelte-kit"
    log "building $UI_LABEL from vendored tree (jobs=$jobs, heap=${mem}m, prefer-offline npm ci)"
    ui_npm_ci "$tmp"
    ui_run_npm_build "$tmp" "$mem" "$jobs"
    dist=$tmp/$(jq -er .build.out_dir "$pin")
    [[ -f $dist/index.html && -d $dist/assets ]] || die "UI build produced no $(jq -er .build.out_dir "$pin")/index.html"
    host_dest=$WORK$UI_HOST_STAGE
    guest_dest=$WORK$UI_GUEST_STAGE
    man_dest=$WORK$UI_MANIFEST_PATH
    # Seed an empty compliance sibling on first stage so sync preserve logic is exercised.
    install -d -m 0755 -- "$host_dest/compliance"
    ui_sync_tree "$dist" "$host_dest"
    ui_sync_tree "$dist" "$guest_dest"
    [[ -d $host_dest/compliance ]] || die 'host UI sync removed compliance/'
    tree=$(ui_tree_sha256 "$host_dest")
    [[ $(ui_tree_sha256 "$guest_dest") == "$tree" ]] || die 'host and guest UI SPA trees diverge after sync'
    [[ -f $guest_dest/index.html ]] || die 'guest UI missing index.html'
    lock_sha=$(jq -er .source.lockfile_sha256 "$pin")
    provenance=$(jq -er '.source.provenance_commit // empty' "$pin")
    palette=$(jq -er '.palette // "wave"' "$pin")
    install -d -m 0755 -- "$(dirname -- "$man_dest")"
    manifest_tmp=$(mktemp "$WORK/usr/share/op-dbus/ui-manifests/.kiroween-ui.XXXXXX")
    jq -n --arg url "$(jq -er .source.repo_url "$pin")" --arg path "$(jq -er .source.path "$pin")" \
        --arg lock "$lock_sha" --arg tree "$tree" --arg prov "$provenance" --arg palette "$palette" \
        '{format:"opdbus.kiroween-ui-repo.v1",
          source:({provider:"vendored",repo_url:$url,path:$path,lockfile_sha256:$lock,worktree:"vendored",palette:$palette}
                  + (if $prov == "" then {} else {provenance_commit:$prov} end)),
          artifact:{tree_sha256:$tree,host_base:"/usr/local/share/op-dbus/dashboard",guest_base:"/usr/local/share/op-browser-ui"}}' \
        >"$manifest_tmp"
    ui_validate_manifest "$manifest_tmp"
    chmod 0644 "$manifest_tmp"
    sync -f "$manifest_tmp"
    mv -T -- "$manifest_tmp" "$man_dest"
    sync -f "$(dirname -- "$man_dest")"
    log "staged $UI_LABEL tree_sha256=$tree into host+guest paths (compliance preserved)"
}

do_ui_build_3tched() {
    local pin=$1 jobs=$2 mem=$3 commit branch repo owner tmp dist tree manifest_tmp host_dest guest_dest man_dest
    commit=$(jq -er .source.commit "$pin")
    branch=$(jq -er .source.branch "$pin")
    repo=$(ui_repo_path)
    ui_require_3tched_repo_at_pin "$repo" "$commit"
    [[ -d $repo/node_modules ]] || die "UI node_modules missing at $repo (npm ci there once; Golden reuses it read-only)"
    command -v npm >/dev/null 2>&1 || die 'npm is required to build the pinned UI'
    command -v node >/dev/null 2>&1 || die 'node is required to build the pinned UI'
    owner=$(stat -c %U "$repo")
    tmp=$(mktemp -d /tmp/golden-ui.XXXXXX)
    # Expand now and clear after firing: a RETURN trap set in a function stays
    # installed and would re-fire in the caller, where local tmp is unset (set -u).
    trap "rm -rf -- '$tmp'; trap - RETURN" RETURN
    git -c safe.directory="$repo" -C "$repo" archive --format=tar "$commit" | tar -x -C "$tmp" ||
        die "cannot export pinned UI commit $commit from $repo"
    ln -s "$repo/node_modules" "$tmp/node_modules"
    log "building $UI_LABEL from pinned $branch@$commit (jobs=$jobs, heap=${mem}m)"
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
    install -d -m 0755 -- "$host_dest/compliance"
    ui_sync_tree "$dist" "$host_dest"
    ui_sync_tree "$dist" "$guest_dest"
    [[ -d $host_dest/compliance ]] || die 'host UI sync removed compliance/'
    tree=$(ui_tree_sha256 "$host_dest")
    [[ $(ui_tree_sha256 "$guest_dest") == "$tree" ]] || die 'host and guest UI SPA trees diverge after sync'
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
    log "staged $UI_LABEL $commit tree_sha256=$tree into host+guest paths"
}

do_ui_build() {
    local pin jobs mem
    pin=$(ui_pin_path)
    ui_validate_pin "$pin"
    [[ -f $(ui_source_schema_path) && -f $(ui_manifest_schema_path) ]] ||
        die 'UI JSON schemas absent from source repository'
    if [[ $APPLY != 1 ]]; then plan_ui_build; return; fi
    jobs=$(ui_jobs)
    mem=$(jq -er .build.node_max_old_space_mb "$pin")
    case $(ui_source_id) in
        kiroween) do_ui_build_kiroween "$pin" "$jobs" "$mem" ;;
        3tched.com) do_ui_build_3tched "$pin" "$jobs" "$mem" ;;
    esac
}

verify_ui_stage() {
    local base=$1 receipt_ui manifest host guest tree pin_id
    ui_configure_source
    manifest=$base$UI_MANIFEST_PATH
    host=$base$UI_HOST_STAGE
    guest=$base$UI_GUEST_STAGE
    [[ -f $manifest ]] || die "release missing UI manifest: $manifest"
    ui_validate_manifest "$manifest"
    [[ -f $host/index.html && -d $host/assets ]] || die "release missing host UI: $host"
    [[ -f $guest/index.html && -d $guest/assets ]] || die "release missing guest UI: $guest"
    tree=$(ui_tree_sha256 "$host")
    [[ $tree == "$(jq -er .artifact.tree_sha256 "$manifest")" ]] || die 'host UI tree differs from manifest'
    [[ $(ui_tree_sha256 "$guest") == "$tree" ]] || die 'guest UI SPA tree differs from host'
    case $(ui_source_id) in
        kiroween)
            pin_id=$(jq -er .source.lockfile_sha256 "$(ui_pin_path)")
            [[ $(jq -er .source.lockfile_sha256 "$manifest") == "$pin_id" ]] ||
                die "staged UI lockfile sha differs from current pin $pin_id"
            ;;
        3tched.com)
            pin_id=$(jq -er .source.commit "$(ui_pin_path)")
            [[ $(jq -er .source.commit "$manifest") == "$pin_id" ]] ||
                die "staged UI commit differs from current pin $pin_id"
            ;;
    esac
    if [[ -f $base/opt/op-build/execution-receipt.json ]]; then
        receipt_ui=$(jq -c '.ui // empty' "$base/opt/op-build/execution-receipt.json")
        [[ -n $receipt_ui ]] || die 'execution receipt missing ui block'
        jq -ne --argjson ui "$receipt_ui" --arg fmt "$UI_MANIFEST_FORMAT" --arg tree "$tree" \
            '$ui.format==$fmt and $ui.tree_sha256==$tree' \
            >/dev/null || die 'execution receipt ui block mismatches staged assets'
    fi
}

ui_record_on_receipt() {
    local receipt=$WORK/opt/op-build/execution-receipt.json manifest=$WORK$UI_MANIFEST_PATH tmp
    ui_configure_source
    [[ -f $receipt && -f $manifest ]] || die 'UI receipt recording requires execution receipt and UI manifest'
    ui_validate_manifest "$manifest"
    tmp=$(mktemp "$WORK/opt/op-build/.execution-receipt.XXXXXX")
    case $(ui_source_id) in
        kiroween)
            jq --argjson ui "$(jq -c '{format,provider:.source.provider,lockfile_sha256:.source.lockfile_sha256,tree_sha256:.artifact.tree_sha256,repo_url:.source.repo_url,path:.source.path,palette:(.source.palette // "wave")}' "$manifest")" \
                '.ui=$ui' "$receipt" >"$tmp"
            jq -e '.exit==0 and (.ui.lockfile_sha256|test("^[0-9a-f]{64}$")) and (.ui.tree_sha256|test("^[0-9a-f]{64}$"))' "$tmp" >/dev/null ||
                die 'failed to attach kiroween ui block to execution receipt'
            ;;
        3tched.com)
            jq --argjson ui "$(jq -c '{format,commit:.source.commit,tree_sha256:.artifact.tree_sha256,repo_url:.source.repo_url,branch:.source.branch}' "$manifest")" \
                '.ui=$ui' "$receipt" >"$tmp"
            jq -e '.exit==0 and (.ui.commit|test("^[0-9a-f]{40}$")) and (.ui.tree_sha256|test("^[0-9a-f]{64}$"))' "$tmp" >/dev/null ||
                die 'failed to attach 3tched.com ui block to execution receipt'
            ;;
    esac
    chmod 0644 "$tmp"; sync -f "$tmp"
    mv -T -- "$tmp" "$receipt"; sync -f "$WORK/opt/op-build"
}

act_ui_release_dir() {
    local rid=$1
    printf '%s/%s/ui' "$ACT_RELEASES" "$rid"
}

act_print_ui_plan() {
    local rid src man tree cur resolved cursha new pin
    ui_configure_source
    rid=$(act_release_id || true)
    src=$(act_live_os)
    man=$src$UI_MANIFEST_PATH
    pin=${SOURCE_REPO:+$SOURCE_REPO/$UI_PIN_REL}
    printf '\n  UI (%s): swap with backend under the same auto-rollback\n' "$UI_LABEL"
    printf '    source:        %s (GOLDEN_UI_SOURCE; default kiroween)\n' "$(ui_source_id)"
    printf '    pin: %s\n' "${pin:-$UI_PIN_REL}"
    if [[ -f $man ]]; then
        case $(ui_source_id) in
            kiroween)
                printf '    lockfile_sha:  %s\n' "$(jq -r .source.lockfile_sha256 "$man")"
                printf '    palette:       %s\n' "$(jq -r '.source.palette // "wave"' "$man")"
                ;;
            3tched.com)
                printf '    staged commit: %s\n' "$(jq -r .source.commit "$man")"
                ;;
        esac
        printf '    tree_sha256:   %s\n' "$(jq -r .artifact.tree_sha256 "$man")"
        printf '    host stage:    %s%s (compliance/ preserved)\n' "$src" "$UI_HOST_STAGE"
        printf '    guest stage:   %s%s (seed/import path)\n' "$src" "$UI_GUEST_STAGE"
    else
        printf '    staged:        ABSENT (build/cut must stage the selected GUI first)\n'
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
    ui_configure_source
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
AT_FDCWD = -100
RENAME_EXCHANGE = 1 << 1
try:
    os.renameat2(AT_FDCWD, sys.argv[1], AT_FDCWD, sys.argv[2], flags=RENAME_EXCHANGE)
except (AttributeError, OSError, NotImplementedError):
    sys.exit(1)
PY
        then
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
    local rid=$1 path=$ACT_PREFIX$ACT_UI_LIVE new sha prev=${ACT_UI_PREV:-} id_field
    ui_configure_source
    new=$(act_ui_release_dir "$rid")
    [[ -L $path ]] || die "UI live path is not a golden symlink: $path"
    [[ $(readlink -f -- "$path") == "$(readlink -f -- "$new")" ]] || die "UI live path does not resolve to $new"
    sha=$(ui_tree_sha256 "$new")
    case $(ui_source_id) in
        kiroween)
            id_field=$(jq -er .source.lockfile_sha256 "$(act_live_os)$UI_MANIFEST_PATH")
            act_ledger_put .projections.ui "$(jq -nc --arg p "$path" --arg t "$new" --arg prev "$prev" --arg sha "$sha" \
                --arg lock "$id_field" --arg src "$(ui_source_id)" \
                '{path:$p,target:$t,previous:$prev,tree_sha256:$sha,source:$src,lockfile_sha256:$lock}')"
            ;;
        3tched.com)
            id_field=$(jq -er .source.commit "$(act_live_os)$UI_MANIFEST_PATH")
            act_ledger_put .projections.ui "$(jq -nc --arg p "$path" --arg t "$new" --arg prev "$prev" --arg sha "$sha" \
                --arg commit "$id_field" --arg src "$(ui_source_id)" \
                '{path:$p,target:$t,previous:$prev,tree_sha256:$sha,source:$src,commit:$commit}')"
            ;;
    esac
    log "projected UI: $path -> $new (previous ${prev:-absent}) tree_sha256=$sha"
}
