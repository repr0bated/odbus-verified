# Kiroween 2026 — personal project

This repository is Jeremy Hobson's personal project, entered under his own
name (GitHub `repr0bated`). It is not a company, startup, or organizational
submission. The work is for individual use: one person, one identity, one
container.

**Deadline:** Friday, December 4, 2026, 2:00 PM PT / 5:00 PM ET (America/New_York).

## What it is

A personal, identity-bound control plane.

- **A container is an identity.** The running container, its committed identity
  sled, and its sealed credential are one principal — not a shared host login
  with a container attached after the fact.
- **Personal memory is per-identity.** Memory lives in that identity's own
  namespaces, kept separate from other identities and from the host.
- **Control-plane mode is container-scoped.** When Administrative (control-plane)
  mode is selected in a container, the choice is settled at pick time: personal
  memory plus administrator rights *inside that container only* — never
  host-wide. Later turns can narrow those permissions; they cannot widen them
  to host administration.

This project uses the pre-existing backend from 3tched — the identity layer,
schema, grants, and runtime already in this repository — as prior work. The
Kiroween submission is the personal work built on that backend during the
submission period.

## Using this repository

Start with the [root README](README.md) and the [verified workspace
guide](docs/src/getting-started/verified-workspace.md). Kiro specs and
steering used during the build are in `.kiro/specs/` and `.kiro/steering/` at
the repository root. A project hook at `.kiro/hooks/rust-fmt-on-save.json`
runs `cargo fmt` after Kiro saves a Rust file, using the current
`.kiro/hooks/*.json` v1 format.
