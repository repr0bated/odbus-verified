//! Secret_Guard (spec task 3): fails closed on credential material in
//! outbound items. The unwired request-intake, stream and record-writer
//! helpers were removed on 2026-11-30 (no callers). Property-test tasks
//! 3.2/3.4/3.6/3.8 are deferred — the owner directed no testing or
//! verification until after deployment.

pub mod credential_registry;
pub mod secret_guard;

pub use credential_registry::CredentialRegistry;
pub use secret_guard::{GuardErrorKind, GuardVerdict, OutputChannel, SecretGuard};
