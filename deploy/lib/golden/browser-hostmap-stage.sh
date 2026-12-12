# Named-host browser entry (kiroween.3tched.com on 0.0.0.0:88).
# Installs the host-map file onto the host before the bridge is flipped so the
# new binary can bind the listen address from the file. Does not start or
# restart services itself.

BROWSER_HOSTMAP_REL=deploy/config/browser-ingress-hosts.json
BROWSER_HOSTMAP_SCHEMA_REL=deploy/config/browser-ingress-hosts.schema.json
BROWSER_HOSTMAP_SHARE=/usr/share/op-dbus/browser-ingress-hosts.json
BROWSER_HOSTMAP_SCHEMA_SHARE=/usr/share/op-dbus/browser-ingress-hosts.schema.json
BROWSER_HOSTMAP_HOST=/etc/op-dbus/browser-ingress-hosts.json
BROWSER_HOSTMAP_SCHEMA_HOST=/etc/op-dbus/browser-ingress-hosts.schema.json

act_ensure_browser_hostmap() {
    local os src schema_src
    if [[ ${APPLY:-0} != 1 ]]; then
        would "install browser host-map $BROWSER_HOSTMAP_HOST (listen 0.0.0.0:88 -> kiroween identity)"
        return
    fi
    [[ $(id -u) == 0 ]] || die 'act_ensure_browser_hostmap --apply must run as root'
    os=$(act_live_os 2>/dev/null || true)
    if [[ -n $os && -f $os$BROWSER_HOSTMAP_SHARE ]]; then
        src=$os$BROWSER_HOSTMAP_SHARE
        schema_src=$os$BROWSER_HOSTMAP_SCHEMA_SHARE
    elif [[ -n ${SOURCE_REPO:-} && -f $SOURCE_REPO/$BROWSER_HOSTMAP_REL ]]; then
        src=$SOURCE_REPO/$BROWSER_HOSTMAP_REL
        schema_src=$SOURCE_REPO/$BROWSER_HOSTMAP_SCHEMA_REL
    else
        die 'browser host-map source absent from live OS and SOURCE_REPO'
    fi
    install -d -m 0755 -- /etc/op-dbus
    install -m 0644 -- "$src" "$BROWSER_HOSTMAP_HOST"
    if [[ -f $schema_src ]]; then
        install -m 0644 -- "$schema_src" "$BROWSER_HOSTMAP_SCHEMA_HOST"
    fi
    log "browser host-map installed: $BROWSER_HOSTMAP_HOST"
}
