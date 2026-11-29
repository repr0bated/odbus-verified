# Task 4 — Kiroween missing lungs mount (repo bug)

Date: 2026-11-29. Branch: `hackathon/kiroween`. Author: Jeremy Hobson.

## Cause

LXD subsidiary create (`31-provision-subsidiary.sh` + `runtime_platform/lxd.rs`)
declared **four** devices: root, sled, run, tunnel-browser. It never added the
host lungs bind (`/run/opdbus/lungs` → `/run/mounts/opdbus/lungs`). Incus
identity containers from `30-provision-container.sh` already get that disk.
That matches the observed kiroween guest view: `plugin-blobs` /
`tunnel-browser` without `lungs`.

Native admission already allows the lungs source/path pair
(`runtime_identity_native.rs`); only the create payload omitted it.

## Fix (repo)

- Subsidiary create payload adds `lungs` (readonly host lungs dir).
- Bridge create validation: five fixed devices including `lungs`.

## Existing kiroween (live — owner / deploy)

Not mutated here. After Golden, add the device on a **stopped** kiroween
through the supported LXD/Incus path (or recreate via sealed create), then
start. Example shape (operator, not this session):

```text
name=lungs type=disk
source=/run/opdbus/lungs
path=/run/mounts/opdbus/lungs
readonly=true
```

Confirm guest sees `/run/mounts/opdbus/lungs/lungs.sock` before expecting
`RegisterBrowserReceiver` / alias push.
