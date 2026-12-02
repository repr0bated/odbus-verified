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

## Cloudflare Mesh node: cf-mesh (owner, 2026-12-01)

- runit `cf-mesh`: netns `cf-mesh`, veth `cfm-br` (ovsbr0 port) / `cfm0`
  10.100.0.3/24, gateway ovs-gw 10.100.0.1; a second warp-svc via
  `/usr/local/sbin/mesh-exec` (install: `deploy/runit/cf-mesh/install-host.sh`),
  state in /var/lib/cloudflare-mesh, IPC /run/cloudflare-mesh. The host WARP
  client is separate and untouched.
- NAT: inside the netns, Mesh traffic out cfm0 is masqueraded to .3 (no host
  routes needed); on the host, nft table `cfmesh-host` masquerades the
  netns' internet egress.
- Cloudflare (API, account Zero Trust): WARP connector `antix1-mesh`
  (id in /etc/cloudflare-mesh/connector-id; token /etc/cloudflare-mesh/
  node.token, 0600), Mesh IP 100.96.0.8; route 10.0.0.2/32 (the host's door
  address on ovsbr0) -> antix1-mesh (owner: "should be 10.0.0.2"). The Mesh
  profiles already include 10.0.0.0/24; inside the netns, rule priority 100
  sends 10.0.0.2 to ovs-gw ahead of WARP's tunnel rule (32765).
- Operate: `mesh-exec status|connect|disconnect`; re-enroll: `mesh-exec enroll`.
