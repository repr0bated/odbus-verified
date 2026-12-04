# FRR on the ovsbr0 BGP transit (owner, 2026-12-01)

- `ovsbr0-mesh-gw` (runit): internal OVS port `ovs-gw` on `ovsbr0`, address
  `10.100.0.1/24` (peering subnet). The OVS port persists; the address is
  re-applied every boot.
- `frr` (runit): `frrinit.sh start` (watchfrr: zebra, mgmtd, bgpd, staticd).
  Install: `apt-get install frr`, `bgpd=yes` in `/etc/frr/daemons`,
  `frr.conf` here -> `/etc/frr/frr.conf` (owner frr, 0640).
- BGP AS 65001, router-id 10.100.0.1, peer 10.100.0.2 (AS 65002, not yet
  present), advertises `100.64.0.0/10` (`no bgp network import-check`: the
  Mesh range lives in WARP's table, not main).

## Cloudflare Mesh node (owner, 2026-12-03)

The host's own WARP is Mesh connector `antix1-mesh` (token/id under
`/etc/cloudflare-mesh/`). CloudflareWARP stays a kernel L3 tun, **not** an
OVS port. `ovsbr0-warp-port` still exists under `/etc/sv/ovsbr0-warp-port` but
is disabled with a `down` file: enslaving the tun fed Ethernet frames into a
device that expects bare IP and broke WARP's connectivity check.

Host door VIP `10.0.0.2/32` lives on `ovsbr0` (internal port). Keep it
**secondary** to the public/DHCP address so WARP does not treat `10.0.0.2` as
a required tunnel exclusion (`/etc/sv/ovsbr0-host/run`).

Cloudflare teamnet routes (fixed 2026-12-03):
- `10.0.0.2/32` -> `antix1-mesh` (was wrongly `10.0.0.0/24` -> antix1-mesh)
- `10.0.0.1/32` -> `3tched-decoy`

Client Mesh Network Profile include includes `10.0.0.2/32` so browsers can
hairpin to the door. Connector profile keeps `10.0.0.0/31` for `.0`/`.1`.

Decoy (`cf-mesh` netns) needs `/usr/local/sbin/mesh-routes` after WARP is up
(fail-closed table 28062). Also `mesh-wg-routes.service`: `rp_filter=0` on
`mesh-wg` and `100.96.0.0/12 via 192.168.250.2` so Mesh-sourced packets to
`10.0.0.1` are not dropped by strict reverse-path filter.

## Browser entry 10.0.0.2:8080 (owner, 2026-12-03)

The identity is the container; 127.0.0.1 is that container's localhost. Each
identity's UI is `https://<label>.perspective.3tched.com:8080/`, `<label>` =
its session_id AES-encrypted under /etc/op-dbus/secrets/browser-label.key;
`*.perspective.3tched.com` resolves to 10.0.0.2. The host bridge itself binds
the shared entry (`/etc/op-dbus/env/OP_BROWSER_INGRESS_LISTEN` = 10.0.0.2:8080)
and pushes the untouched socket over that identity's lungs connection to its
door on 127.0.0.1:8443, where TLS ends. No socat, no mux, no plain-HTTP relay:
`opdbus-door-alias-{8080,443,8085}` and `op-web-entry` are unlinked from
runsvdir (dirs kept with `down`). Page, chat POST and its streamed chunks all
use that one origin.

WireGuard clients end on Decoy `wg-opdbus` and reach 10.0.0.2 over the Mesh.
Decoy `/etc/wireguard/wgcf-door.nft` (loaded by `wgcf-ingress.conf`): 443 is
DNATed to 10.0.0.2:8080 (no-port URL), 8080/8085/8090 pass untranslated, and
chain `mesh_out` masquerades them out `mesh-wg` so replies return. Not in this
repo; backup `wgcf-door.nft.pre-<ts>` beside it on Decoy.
