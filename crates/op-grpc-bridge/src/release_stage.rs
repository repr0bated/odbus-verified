//! Release stage, set by the Golden operator at deployment
//! (`golden.sh activate --stage development|production`, written to
//! `/etc/op-dbus/env/OP_RELEASE_STAGE`, root:root 0600). The environment
//! variable of the same name, when set, takes precedence.
//!
//! Owner (2026-12-01): human approval of chat mutations is activated only in
//! production. In development the backend approves the proposal itself; the
//! proposal, its digest and the consume step are still recorded, so the
//! responder path is identical in both stages. Absent means development; any
//! value other than `development` or `production` fails closed to production.
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleaseStage {
    Development,
    Production,
}

pub(crate) const ENV: &str = "OP_RELEASE_STAGE";
pub(crate) const FILE: &str = "/etc/op-dbus/env/OP_RELEASE_STAGE";

pub(crate) fn parse(value: Option<&str>) -> ReleaseStage {
    match value.map(str::trim) {
        None | Some("") | Some("development") => ReleaseStage::Development,
        _ => ReleaseStage::Production,
    }
}

pub(crate) fn current() -> ReleaseStage {
    static STAGE: OnceLock<ReleaseStage> = OnceLock::new();
    *STAGE.get_or_init(|| {
        let stage = match std::env::var(ENV) {
            Ok(value) => parse(Some(&value)),
            Err(_) => from_file(FILE),
        };
        tracing::info!(?stage, "release stage");
        stage
    })
}

/// Absent file: development. A file that is not a root-owned 0600 regular
/// file, or cannot be read, fails closed to production.
fn from_file(path: &str) -> ReleaseStage {
    use std::os::unix::fs::MetadataExt;
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => ReleaseStage::Development,
        Ok(meta) if meta.file_type().is_file() && meta.uid() == 0 && meta.gid() == 0
            && meta.mode() & 0o7777 == 0o600 && meta.len() <= 32 =>
        {
            match std::fs::read_to_string(path) {
                Ok(value) => parse(Some(&value)),
                Err(_) => ReleaseStage::Production,
            }
        }
        _ => ReleaseStage::Production,
    }
}

/// Whether a chat mutation waits for the asking human's approval.
pub(crate) fn human_approval_required() -> bool {
    current() == ReleaseStage::Production
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_is_development_and_unknown_fails_closed() {
        assert_eq!(parse(None), ReleaseStage::Development);
        assert_eq!(parse(Some("development")), ReleaseStage::Development);
        assert_eq!(parse(Some("production")), ReleaseStage::Production);
        assert_eq!(parse(Some("prod")), ReleaseStage::Production);
        assert_eq!(parse(Some("Development")), ReleaseStage::Production);
    }
}
