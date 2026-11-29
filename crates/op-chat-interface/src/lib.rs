//! Identity-bound chat interface backend (Chat_Route).
//!
//! Owner architecture (2026-11-29): every sealed surface and this Chat_Route
//! crate live in odbus-verified. The browser UI stays in 3tched.com (GUI-only)
//! and consumes sealed schemas/capabilities from the blob. Spec records:
//! `.kiro/specs/identity-chat-interface/`.
//!
//! Core rules:
//! - All op-dbus access is direct local file I/O on the identity's mounted
//!   3tchedFS views (a runtime mirror of SHM), never a subprocess CLI call
//!   and never another identity's mount.
//! - Credentials are obtained and used behind the FUSE operation surface.
//!   Raw credential material never enters this crate (Secret_Guard, task 3).
//! - The headless `chat-route --process-pending-turn` entrypoint binds no
//!   listener and accepts only backend-issued responder assignments.
//! - `--diagnose-receipt` opens the mount once and prints the typed receipt
//!   failure or bound identity for operators.
//!
//! Tool_Registry is RETIRED (owner, 2026-11-09): there is no tool
//! registry and no registry pattern in this crate. A tool IS a plug-in —
//! when the identity-chat needs tools, each is implemented as a
//! one-file plugin (one .rs + one schema JSON, `*State` contract,
//! per-method `*Input`/`*Output` pairs, `dispatch_*_method`, `*_schema()`,
//! fail-closed), never as a registry, registry table or registry lookup.
//! `ToolKey` below names a plugin method (`plugin/method`); it is a
//! plugin identifier, not a registry key. The `registry` module and the
//! `RegistryEntry`/`RegistrySnapshot` types were removed with the
//! retirement; the credential registry in `guard` (Secret_Guard needles)
//! is a different component and stays.

pub mod chain;
pub mod errors;
pub mod gate;
pub mod guard;
pub mod profile;
pub mod state;
pub mod status;
pub mod types;
pub mod validation;
pub mod mounted;
pub mod responder;

pub use errors::{ErrorKind, TypedError};

