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
