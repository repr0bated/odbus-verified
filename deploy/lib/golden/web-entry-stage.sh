# Sourced by golden.sh. Stage and activate the plain-HTTP browser entry
# (op-web-entry) so http://10.0.0.2:8080 reaches the TLS door on :8090 for
# every path: the door keeps /compliance* and hands everything else to the
# container UI door Axum app (127.0.0.1:8443's). op-web (127.0.0.1:8081) is
# retired as a browser backend but stays installed. Covers the live
# empty-:8080 symptom (browser-ingress closing plain HTTP) and avoids browsers
# opening https://10.0.0.2:8090 directly.
#
# Build: copy helper + runit unit into the build OS.
# Activate: install onto the host, free 10.0.0.2:8080 from SNI ingress, enable.

WEB_ENTRY_HELPER_REL=deploy/runit/libexec-3tched/http-entry-relay.py
WEB_ENTRY_UNIT_REL=deploy/runit/op-web-entry
WEB_ENTRY_HELPER_HOST=/usr/local/libexec/3tched/http-entry-relay.py
WEB_ENTRY_SV_HOST=${GOLDEN_SV_DIR:-/etc/sv}/op-web-entry
WEB_ENTRY_ENABLED_HOST=${GOLDEN_ENABLED_DIR:-/etc/runit/runsvdir/default}/op-web-entry
WEB_ENTRY_INGRESS_FILE=/etc/op-dbus/env/OP_BROWSER_INGRESS_LISTEN
WEB_ENTRY_INGRESS_SNI_ALT=100.96.0.5:8080

web_entry_stage_into_os() {
    # web_entry_stage_into_os <os-root>: place helper + unit inside a golden OS.
    local root=$1 src unit
    src=${SOURCE_REPO:-}
    [[ -n $src && -f $src/$WEB_ENTRY_HELPER_REL && -f $src/$WEB_ENTRY_UNIT_REL/run ]] ||
        die "web-entry sources absent under $src"
    install -d -m 0755 -- "$root/usr/local/libexec/3tched" \
        "$root/etc/sv/op-web-entry/log" \
        "$root/usr/share/op-dbus/etc/opdbus"
    install -m 0755 -- "$src/$WEB_ENTRY_HELPER_REL" "$root$WEB_ENTRY_HELPER_HOST"
    for component in run check log/run; do
        [[ -f $src/$WEB_ENTRY_UNIT_REL/$component ]] || continue
        install -d -m 0755 -- "$(dirname -- "$root/etc/sv/op-web-entry/$component")"
        install -m 0755 -- "$src/$WEB_ENTRY_UNIT_REL/$component" \
            "$root/etc/sv/op-web-entry/$component"
    done
    # Inventory pin so receipt/operators can see the unit is part of the OS.
    if [[ -f $src/deploy/runit/enabled-services ]]; then
        install -m 0644 -- "$src/deploy/runit/enabled-services" \
            "$root/usr/share/op-dbus/etc/opdbus/enabled-services"
    fi
    log "staged plain-HTTP web entry into OS ($root$WEB_ENTRY_HELPER_HOST, $root/etc/sv/op-web-entry)"
}

do_web_entry_build() {
    [[ -n ${WORK:-} ]] || die 'web-entry build requires WORK'
    if [[ ${APPLY:-0} != 1 ]]; then
        would "stage op-web-entry helper+unit into build OS $WORK"
        return
    fi
    web_entry_stage_into_os "$WORK"
}

web_entry_free_shared_port() {
    # Move SNI push off 10.0.0.2:8080 so the plain-HTTP entry can bind it.
    local current backup
    [[ -f $WEB_ENTRY_INGRESS_FILE && ! -L $WEB_ENTRY_INGRESS_FILE ]] || return 0
    current=$(tr -d '\n' <"$WEB_ENTRY_INGRESS_FILE")
    [[ $current == 10.0.0.2:8080 ]] || return 0
    backup=$WEB_ENTRY_INGRESS_FILE.pre-web-entry
    [[ -e $backup ]] || cp -a -- "$WEB_ENTRY_INGRESS_FILE" "$backup"
    printf '%s\n' "$WEB_ENTRY_INGRESS_SNI_ALT" >"$WEB_ENTRY_INGRESS_FILE.tmp"
    chmod 0600 "$WEB_ENTRY_INGRESS_FILE.tmp"
    chown 0:0 "$WEB_ENTRY_INGRESS_FILE.tmp"
    mv -T -- "$WEB_ENTRY_INGRESS_FILE.tmp" "$WEB_ENTRY_INGRESS_FILE"
    log "moved OP_BROWSER_INGRESS_LISTEN 10.0.0.2:8080 -> $WEB_ENTRY_INGRESS_SNI_ALT (backup $backup)"
    # Bridge must rebind before op-web-entry can own :8080.
    if [[ -e ${ACT_ENABLED_DIR:-/etc/runit/runsvdir/default}/op-grpc-bridge ]]; then
        "$ACT_SV" -w "${ACT_RESTART_WAIT:-90}" restart \
            "${ACT_ENABLED_DIR:-/etc/runit/runsvdir/default}/op-grpc-bridge" </dev/null ||
            die 'failed to restart op-grpc-bridge after moving browser ingress off 10.0.0.2:8080'
    fi
}

act_ensure_web_entry() {
    # Install helper+unit from the live release OS (fallback: SOURCE_REPO),
    # enable under runsvdir, free :8080, start and health-check.
    local os helper_src unit_src
    if [[ ${APPLY:-0} != 1 ]]; then
        would "install/enable op-web-entry on host ($WEB_ENTRY_SV_HOST -> $WEB_ENTRY_ENABLED_HOST); free 10.0.0.2:8080 from SNI ingress if needed"
        return
    fi
    [[ $(id -u) == 0 ]] || die 'act_ensure_web_entry --apply must run as root'
    os=$(act_live_os 2>/dev/null || true)
    if [[ -n $os && -f $os$WEB_ENTRY_HELPER_HOST && -f $os/etc/sv/op-web-entry/run ]]; then
        helper_src=$os$WEB_ENTRY_HELPER_HOST
        unit_src=$os/etc/sv/op-web-entry
    elif [[ -n ${SOURCE_REPO:-} && -f $SOURCE_REPO/$WEB_ENTRY_HELPER_REL && -f $SOURCE_REPO/$WEB_ENTRY_UNIT_REL/run ]]; then
        # Live OS is read-only; host install may use the source tree when this
        # release was cut before web-entry staging landed in the OS snapshot.
        helper_src=$SOURCE_REPO/$WEB_ENTRY_HELPER_REL
        unit_src=$SOURCE_REPO/$WEB_ENTRY_UNIT_REL
    else
        die 'op-web-entry sources absent from live OS and SOURCE_REPO'
    fi

    install -d -m 0755 -- /usr/local/libexec/3tched "$WEB_ENTRY_SV_HOST/log"
    install -m 0755 -- "$helper_src" "$WEB_ENTRY_HELPER_HOST"
    for component in run check log/run; do
        [[ -f $unit_src/$component ]] || continue
        install -d -m 0755 -- "$(dirname -- "$WEB_ENTRY_SV_HOST/$component")"
        install -m 0755 -- "$unit_src/$component" "$WEB_ENTRY_SV_HOST/$component"
    done

    web_entry_free_shared_port

    if [[ ! -e $WEB_ENTRY_ENABLED_HOST && ! -L $WEB_ENTRY_ENABLED_HOST ]]; then
        ln -s "$WEB_ENTRY_SV_HOST" "$WEB_ENTRY_ENABLED_HOST"
        log "enabled op-web-entry -> $WEB_ENTRY_ENABLED_HOST"
    fi

    # The door (op-grpc-bridge) must already be healthy (activate flips it earlier).
    "$ACT_SV" start "$WEB_ENTRY_ENABLED_HOST" </dev/null || true
    if ! "$ACT_SV" -w "${ACT_RESTART_WAIT:-90}" restart "$WEB_ENTRY_ENABLED_HOST" </dev/null; then
        die 'op-web-entry failed to restart'
    fi
    if [[ -x $WEB_ENTRY_SV_HOST/check ]]; then
        "$WEB_ENTRY_SV_HOST/check" || die 'op-web-entry check failed'
    fi
    log "op-web-entry active: plain HTTP http://10.0.0.2:8080 -> door :8090 (/compliance* on door; rest -> container UI door)"
}

act_print_web_entry_plan() {
    printf '\n  web entry: install/enable op-web-entry (10.0.0.2:8080 -> door :8090; /compliance* on door, rest -> container UI door 127.0.0.1:8443 app; op-web :8081 not a backend)\n'
    printf '    helper:  %s\n' "$WEB_ENTRY_HELPER_HOST"
    printf '    unit:    %s (enabled at %s)\n' "$WEB_ENTRY_SV_HOST" "$WEB_ENTRY_ENABLED_HOST"
    printf '    ingress: if OP_BROWSER_INGRESS_LISTEN is 10.0.0.2:8080, move to %s and restart bridge\n' \
        "$WEB_ENTRY_INGRESS_SNI_ALT"
}
