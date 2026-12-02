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
- Cloudflare side (dashboard only; local policy forbids mode switch): enroll
  as a Mesh node; Networks > Routes for the CIDRs behind ovsbr0. WARP runs in
  Include split-tunnel mode, so 10.100.0.0/24 needs no exclusion.
- `ovsbr0-warp-port` (CloudflareWARP enslaved to ovsbr0 with L2 encap flows)
  is unchanged and compatible: inbound WARP reaches LOCAL, the kernel routes.

## Cloudflare Mesh node (owner, 2026-12-01)

The host's own WARP is the Mesh node: WARP connector `antix1-mesh` (id in
/etc/cloudflare-mesh/connector-id, token /etc/cloudflare-mesh/node.token 0600;
enroll: `warp-cli --accept-tos connector new "$(cat .../node.token)"`).
No second bridge or netns (owner: all on ovsbr0). CloudflareWARP stays a
kernel L3 device, NOT an OVS port (owner: "needs to be internal port"): the
host routes between it and ovsbr0's internal port, which holds 10.0.0.2.
`ovsbr0-warp-port` (which enslaved the tun with encap flows) is disabled with
/etc/sv/ovsbr0-warp-port/down: enslaving fed Ethernet frames into the tun and
failed WARP's connectivity check.

Cloudflare (API): route 10.0.0.2/32 -> antix1-mesh. Both Mesh device profiles'
include 10.0.0.0/24 narrowed to 10.0.0.0/31 (10.0.0.2 is this node's primary
address, a required exclusion). /etc/resolv.conf is no longer immutable; WARP
manages it (127.0.2.2); containers keep their own sealed NextDNS.

## Door alias 10.0.0.2:8080 (owner, 2026-12-01)

Every container's UI is `https://<label>.perspective.3tched.com:8080/`,
`<label>` = session_id AES-encrypted under /etc/op-dbus/secrets/browser-label.key.
`*.perspective.3tched.com` resolves to 10.0.0.2, so 10.0.0.2:8080 is the alias
for all of them: runit `opdbus-door-alias-8080` passes TLS through (SNI intact)
to the bridge's label entry (OP_BROWSER_INGRESS_LISTEN, still 100.96.0.5:8080).
`opdbus-door-alias-443` does the same on 10.0.0.2:443, so
`https://<label>.perspective.3tched.com/` needs no port (owner).
The plain-HTTP relay `op-web-entry` is down (/etc/sv/op-web-entry/down).
Next bridge restart: set OP_BROWSER_INGRESS_LISTEN=10.0.0.2:8080 and drop the alias.
