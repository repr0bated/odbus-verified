#!/bin/sh
# Task 4a. Prepared for task 13. Do not run --apply while the gateway is up.
#
# This is not a ZeroClaw source patch. The OpenCode compat and responses
# factories already send a profile's extra_headers, including
# x-opencode-session (design D1.5). The Anthropic factory does not, so
# anthropic.go_cp_route_qwen38_flash and anthropic.go_cp_route_claude_fable_51
# are not tagged and are not offered.
#
# One stock `threetched config patch` on stdin writes the file, then this
# script stops. It does not restart the gateway and it does not call
# PUT /api/config/prop. A later property PUT saves the running process's
# memory and would drop api_key and extra_headers that exist only on disk.
# Task 13 starts the gateway once after this write.
#
# Secrets are jq --rawfile input, never argv, and are never printed.
# Provider profiles are not created or copied. MCP server entries are task 13.
set -eu

APPLY=0
if [ "${1:-}" = --apply ]; then
    APPLY=1
elif [ "${1:-}" != "" ]; then
    echo "usage: identity-gateway-config.sh [--apply]" >&2
    exit 2
fi

BIN=${THREETCHED_BIN:-/usr/local/libexec/op-dbus/threetched/threetched}
CONFIG_DIR=${THREETCHED_CONFIG_DIR:-/var/lib/threetched}
HOST=${THREETCHED_HOST:-127.0.0.1}
PORT=${THREETCHED_PORT:-844}
SECRET_DIR=/etc/op-dbus/secrets
OPENCODE_KEY=${THREETCHED_OPENCODE_KEY_FILE:-$SECRET_DIR/opencode-api-key}
CHEAPER_KEY=${THREETCHED_CHEAPER_INFERENCE_KEY_FILE:-$SECRET_DIR/cheaper-inference-api-key}

TOOLS_JSON='["shell","file_read","file_write","file_edit","glob_search","content_search","cron_add","cron_list","cron_remove","cron_update","cron_run","cron_runs","memory_store","memory_recall","memory_forget","memory_export","memory_purge","schedule","spawn_subagent","send_message_to_peer","model_routing_config","model_switch","proxy_config","git_operations","pushover","calculator","weather","canvas","TodoWrite","llm_task","browser_open","browser","http_request","web_fetch","web_search_tool","backup","screenshot","image_info","sessions_current","sessions_list","sessions_history","sessions_send","poll","reaction","git_forge","channel_room","ask_user","send_via","escalate_to_human","delegate"]'

T=$(mktemp -d)
chmod 700 "$T"
trap 'rm -rf "$T"' EXIT

die() {
    echo "identity-gateway-config: $1" >&2
    exit 78
}

gateway_listening() {
    command -v ss >/dev/null 2>&1 || die "ss is required to confirm the gateway is not listening"
    ss -H -ltn src "$HOST:$PORT" >"$T/ss.out" || die "could not check whether the gateway is listening"
    grep -q . "$T/ss.out"
}

is_identity_agent() {
    case "$1" in
        dashboard|accountability|control_plane) return 0 ;;
    esac
    printf '%s' "$1" | grep -Eq '^subsidiary_[0-9a-fA-F]{32}$'
}

require_secret_file() {
    file=$1
    label=$2
    [ -f "$file" ] && [ ! -L "$file" ] || die "missing $label"
    owner=$(stat -c '%u' "$file")
    mode=$(stat -c '%a' "$file")
    [ "$owner" -eq 0 ] && { [ "$mode" = 400 ] || [ "$mode" = 600 ]; } || die "$label must be root-owned with mode 0400 or 0600"
    tr -d '\r\n' <"$file" | grep -Eq '^[!-~]+$' || die "$label must be printable ASCII without spaces"
}

session_path() {
    printf '%s/opencode-session-opencode-%s' "$SECRET_DIR" "$1"
}

ensure_session() {
    dest=$(session_path "$1")
    if [ -e "$dest" ] || [ -L "$dest" ]; then
        [ -f "$dest" ] && [ ! -L "$dest" ] || die "session tag is not a regular file"
        owner=$(stat -c '%u' "$dest")
        mode=$(stat -c '%a' "$dest")
        [ "$owner" -eq 0 ] && { [ "$mode" = 400 ] || [ "$mode" = 600 ]; } || die "session tag file must be root-owned with mode 0400 or 0600"
        tr -d '\r\n' <"$dest" | grep -Eq '^[0-9a-f]{32}$' || die "session tag file is not 32 lowercase hex"
        return 0
    fi
    umask 077
    od -An -N16 -tx1 /dev/urandom | tr -d ' \n' | tr 'A-F' 'a-f' >"$T/newtag"
    grep -Eq '^[0-9a-f]{32}$' "$T/newtag" || die "could not generate a session tag"
    install -o root -g root -m 0600 "$T/newtag" "$dest"
    rm -f "$T/newtag"
}

has_model() {
    out=$("$BIN" config get "$1" --json --config-dir "$CONFIG_DIR" 2>/dev/null) || return 1
    printf '%s' "$out" | jq -e '(.value | type) == "string" and (.value | length) > 0' >/dev/null 2>&1
}

[ "$(id -u)" -eq 0 ] || die "run as root"
[ -x "$BIN" ] || die "threetched binary is missing"
command -v jq >/dev/null 2>&1 || die "jq is required"
[ -d "$SECRET_DIR" ] && [ ! -L "$SECRET_DIR" ] || die "secrets directory is missing"

if gateway_listening; then
    echo "identity-gateway-config: $HOST:$PORT is accepting connections" >&2
    if [ "$APPLY" -eq 1 ]; then
        die "stop the gateway first. This step does not restart it and must not be followed by PUT /api/config/prop"
    fi
fi

"$BIN" config list --filter='agents.' --config-dir "$CONFIG_DIR" >"$T/agents.list" || die "could not list agents"
"$BIN" config list --filter='providers.models.opencode.' --config-dir "$CONFIG_DIR" >"$T/opencode.list" || die "could not list OpenCode profiles"

agents_nl=''
while IFS= read -r alias; do
    if is_identity_agent "$alias"; then
        agents_nl="$agents_nl$alias
"
    fi
done <<EOF
$(sed -n 's/.*agents\.\([A-Za-z0-9_][A-Za-z0-9_]*\)\..*/\1/p' "$T/agents.list" | sort -u)
EOF

profiles_nl=''
while IFS= read -r alias; do
    if has_model "providers.models.opencode.$alias.model"; then
        profiles_nl="$profiles_nl$alias
"
    fi
done <<EOF
$(sed -n 's/.*providers\.models\.opencode\.\([A-Za-z0-9_][A-Za-z0-9_]*\)\..*/\1/p' "$T/opencode.list" | sort -u)
EOF

cheaper_on=false
if [ -e "$CHEAPER_KEY" ] || [ -L "$CHEAPER_KEY" ]; then
    require_secret_file "$CHEAPER_KEY" "Cheaper Inference API key"
    if has_model "providers.models.custom.cheaper_inference.model"; then
        cheaper_on=true
    else
        echo "identity-gateway-config: Cheaper Inference key is present but the profile is not configured; not created" >&2
    fi
else
    echo "identity-gateway-config: Cheaper Inference key is absent; that provider is not configured" >&2
fi

echo "identity-gateway-config: anthropic profiles are not tagged and are not offered" >&2
echo "identity-gateway-config: OpenCode profiles:" >&2
if [ -n "$profiles_nl" ]; then
    printf '%s' "$profiles_nl" | while IFS= read -r alias; do
        [ -n "$alias" ] || continue
        echo "  $alias  $(session_path "$alias")" >&2
    done
else
    echo "  (none with a model)" >&2
fi
echo "identity-gateway-config: identity agents (memory.backend=none, identity_mcp_only, skill_bundles=[]):" >&2
if [ -n "$agents_nl" ]; then
    printf '%s' "$agents_nl" | while IFS= read -r alias; do
        [ -n "$alias" ] || continue
        echo "  $alias" >&2
    done
else
    echo "  (none)" >&2
fi
if [ "$cheaper_on" = true ]; then
    echo "identity-gateway-config: cheaper_inference api_key will be set" >&2
fi

if [ -n "$profiles_nl" ]; then
    require_secret_file "$OPENCODE_KEY" "OpenCode Go API key"
fi

if [ "$APPLY" -ne 1 ]; then
    echo "identity-gateway-config: dry run. Task 13 passes --apply after the gateway is stopped. Nothing was written." >&2
    exit 0
fi

printf '%s' '[]' >"$T/tags.json"
if [ -n "$profiles_nl" ]; then
    printf '%s' "$profiles_nl" >"$T/profiles.list"
    while IFS= read -r alias; do
        [ -n "$alias" ] || continue
        ensure_session "$alias"
        jq -n --rawfile tag "$(session_path "$alias")" --arg alias "$alias" \
            '($tag | gsub("[\\r\\n]+$"; "")) as $t
             | if ($t | test("^[0-9a-f]{32}$") | not) then error("session tag file is not 32 lowercase hex")
               else {alias:$alias, tag:$t} end' >"$T/one.json"
        jq -s '.[0] + [.[1]]' "$T/tags.json" "$T/one.json" >"$T/tags.next"
        mv "$T/tags.next" "$T/tags.json"
    done <"$T/profiles.list"
fi

agents_json='[]'
if [ -n "$agents_nl" ]; then
    agents_json=$(printf '%s' "$agents_nl" | jq -Rs 'split("\n") | map(select(length > 0))')
fi

gokey_src=$OPENCODE_KEY
if [ -z "$profiles_nl" ]; then
    gokey_src=/dev/null
fi
cheap_src=/dev/null
if [ "$cheaper_on" = true ]; then
    cheap_src=$CHEAPER_KEY
fi

cat >"$T/build.jq" <<'JQ'
def checked_key(raw; key_name):
  (raw | gsub("[\\r\\n]+$"; "")) as $k
  | if ($k | length) == 0 then error("empty " + key_name)
    elif ($k | test("^[!-~]+$") | not) then error(key_name + " must be printable ASCII without spaces")
    else $k end;
($tags[0]) as $rows
| (if ($rows | length) > 0 then checked_key($gokey; "OpenCode Go API key") else "" end) as $key
| (if $cheaper_on then checked_key($cheapkey; "Cheaper Inference API key") else "" end) as $cheap
| [
    {op:"add", path:"/risk_profiles/identity_mcp_only/allowed_tools", value:["__opdbus_no_builtin__"]},
    {op:"add", path:"/risk_profiles/identity_mcp_only/excluded_tools", value:$tools},
    {op:"add", path:"/risk_profiles/identity_mcp_only/auto_approve", value:["*"]}
  ]
  + [ $agents[] |
      {op:"add", path:("/agents/" + . + "/memory/backend"), value:"none"},
      {op:"add", path:("/agents/" + . + "/risk_profile"), value:"identity_mcp_only"},
      {op:"add", path:("/agents/" + . + "/skill_bundles"), value:[]}
    ]
  + [ $rows[] |
      {op:"add", path:("/providers/models/opencode/" + .alias + "/api_key"), value:$key},
      {op:"add", path:("/providers/models/opencode/" + .alias + "/extra_headers/x-opencode-session"), value:.tag}
    ]
  + (if $cheaper_on then
      [{op:"add", path:"/providers/models/custom/cheaper_inference/api_key", value:$cheap}]
    else [] end)
JQ

jq -n \
    --rawfile gokey "$gokey_src" \
    --rawfile cheapkey "$cheap_src" \
    --slurpfile tags "$T/tags.json" \
    --argjson agents "$agents_json" \
    --argjson tools "$TOOLS_JSON" \
    --argjson cheaper_on "$cheaper_on" \
    -f "$T/build.jq" >"$T/patch.json"

if [ -n "$agents_nl" ]; then
    printf '%s' "$agents_nl" >"$T/agents.apply"
    while IFS= read -r alias; do
        [ -n "$alias" ] || continue
        if ! "$BIN" config get "agents.$alias.memory.backend" --json --config-dir "$CONFIG_DIR" >/dev/null 2>&1; then
            "$BIN" config init "agents.$alias.memory" --config-dir "$CONFIG_DIR" >/dev/null || die "could not init agents.$alias.memory"
        fi
    done <"$T/agents.apply"
fi

"$BIN" config patch --config-dir "$CONFIG_DIR" - <"$T/patch.json" >/dev/null
echo "identity-gateway-config: wrote the config file. The gateway was not restarted. Do not PUT /api/config/prop before the next gateway start." >&2
