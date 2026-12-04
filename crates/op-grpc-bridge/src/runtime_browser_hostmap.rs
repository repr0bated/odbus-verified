//! Friendly-name host map for a dedicated browser entry (kiroween: `0.0.0.0:88`).
//!
//! The listen address is a bind, not a DNS target. A named host (TLS SNI or
//! HTTP `Host`) maps to a fixed identity `session_id`. Any other name falls
//! through to the encrypted SNI-label path (`<label>.<OP_BROWSER_UI_DOMAIN>`).

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use op_network::browser_label::{self, LabelKey};
use serde::Deserialize;

const FORMAT: &str = "opdbus.browser-ingress-hosts.v1";
const UNMATCHED_ENCRYPTED: &str = "encrypted_sni_label";
const DEFAULT_HOSTMAP_PATHS: &[&str] = &[
    "/etc/op-dbus/browser-ingress-hosts.json",
    "/usr/local/share/op-dbus/browser-ingress-hosts.json",
    "/usr/share/op-dbus/browser-ingress-hosts.json",
];

#[derive(Debug, Deserialize)]
struct HostMapFile {
    format: String,
    listen: String,
    unmatched: String,
    hosts: Vec<HostMapEntryFile>,
}

#[derive(Debug, Deserialize)]
struct HostMapEntryFile {
    host: String,
    session_id: String,
    #[serde(default)]
    principal_id: Option<String>,
    #[serde(default)]
    container: Option<String>,
}

/// Named-host → identity table plus the bind address for the entry listener.
#[derive(Clone, Debug)]
pub(crate) struct HostMap {
    pub listen: SocketAddr,
    hosts: HashMap<String, String>,
}

impl HostMap {
    pub(crate) fn from_json(bytes: &[u8]) -> Result<Self> {
        let parsed: HostMapFile =
            serde_json::from_slice(bytes).context("browser host-map JSON is invalid")?;
        ensure!(
            parsed.format == FORMAT,
            "browser host-map format must be {FORMAT}"
        );
        ensure!(
            parsed.unmatched == UNMATCHED_ENCRYPTED,
            "browser host-map unmatched must be {UNMATCHED_ENCRYPTED}"
        );
        let listen: SocketAddr = parsed
            .listen
            .trim()
            .parse()
            .context("browser host-map listen is not host:port")?;
        ensure!(
            listen.port() != 0,
            "browser host-map listen port must be non-zero"
        );
        ensure!(
            !listen.ip().is_unspecified() || listen.port() != 0,
            "browser host-map listen is not a valid bind address"
        );

        let mut hosts = HashMap::new();
        for entry in parsed.hosts {
            let host = normalize_host(&entry.host);
            ensure!(!host.is_empty(), "browser host-map host must be non-empty");
            ensure!(
                !host.starts_with("0.0.0.0"),
                "browser host-map host cannot be a wildcard bind address"
            );
            let session = canonical_uuid(&entry.session_id, "session_id")?;
            if let Some(principal) = entry
                .principal_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let _ = canonical_uuid(principal, "principal_id")?;
            }
            if let Some(container) = entry.container.as_deref() {
                ensure!(
                    !container.trim().is_empty(),
                    "browser host-map container must be non-empty"
                );
            }
            ensure!(
                hosts.insert(host.clone(), session).is_none(),
                "browser host-map has a duplicate host {host}"
            );
        }
        Ok(Self { listen, hosts })
    }

    pub(crate) fn session_for_host(&self, name: &str) -> Option<&str> {
        self.hosts.get(&normalize_host(name)).map(String::as_str)
    }

    pub(crate) fn len(&self) -> usize {
        self.hosts.len()
    }
}

fn canonical_uuid(value: &str, field: &str) -> Result<String> {
    let parsed = uuid::Uuid::parse_str(value)
        .with_context(|| format!("browser host-map {field} is not a UUID"))?;
    let canonical = parsed.to_string();
    ensure!(
        canonical == value,
        "browser host-map {field} is not canonical lowercase UUID form"
    );
    Ok(canonical)
}

pub(crate) fn normalize_host(name: &str) -> String {
    let name = name.trim().trim_end_matches('.').to_ascii_lowercase();
    match name.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            host.to_string()
        }
        _ => name,
    }
}

/// Path from `OP_BROWSER_HOSTMAP_PATH`, else the first default path that exists.
pub(crate) fn host_map_path() -> Result<Option<PathBuf>> {
    match std::env::var_os("OP_BROWSER_HOSTMAP_PATH") {
        Some(value) if !value.is_empty() => Ok(Some(PathBuf::from(value))),
        _ => Ok(DEFAULT_HOSTMAP_PATHS
            .iter()
            .map(Path::new)
            .find(|path| path.is_file())
            .map(Path::to_path_buf)),
    }
}

pub(crate) fn load_host_map() -> Result<Option<HostMap>> {
    let Some(path) = host_map_path()? else {
        return Ok(None);
    };
    ensure!(
        path.is_file(),
        "browser host-map path is not a file: {}",
        path.display()
    );
    let bytes = std::fs::read(&path)
        .with_context(|| format!("read browser host-map {}", path.display()))?;
    HostMap::from_json(&bytes)
        .with_context(|| format!("parse browser host-map {}", path.display()))
        .map(Some)
}

/// Named hosts in the map win. Anything else uses the encrypted SNI-label path.
pub(crate) fn resolve_ingress_session(
    server_name: &str,
    map: Option<&HostMap>,
    key: &LabelKey,
    domain: &str,
) -> Option<String> {
    let name = normalize_host(server_name);
    if let Some(session) = map.and_then(|map| map.session_for_host(&name)) {
        return Some(session.to_owned());
    }
    let label = browser_label::label_of(&name, domain)?;
    key.session_id(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KIROWEEN_JSON: &str = r#"{
        "format": "opdbus.browser-ingress-hosts.v1",
        "listen": "0.0.0.0:88",
        "unmatched": "encrypted_sni_label",
        "hosts": [{
            "host": "kiroween.3tched.com",
            "session_id": "9f8cb45a-7462-3ad1-1f6f-900f9b4a4efd",
            "principal_id": "8e5c6d49-20f9-385e-6930-a3aa01a64d76",
            "container": "kiroween"
        }]
    }"#;

    fn map() -> HostMap {
        HostMap::from_json(KIROWEEN_JSON.as_bytes()).unwrap()
    }

    #[test]
    fn parses_kiroween_entry_on_unspecified_port_88() {
        let map = map();
        assert_eq!(map.listen, "0.0.0.0:88".parse().unwrap());
        assert_eq!(
            map.session_for_host("kiroween.3tched.com"),
            Some("9f8cb45a-7462-3ad1-1f6f-900f9b4a4efd")
        );
        assert_eq!(
            map.session_for_host("KIROWEEN.3tched.com:88"),
            Some("9f8cb45a-7462-3ad1-1f6f-900f9b4a4efd")
        );
        assert_eq!(map.session_for_host("other.3tched.com"), None);
    }

    #[test]
    fn repo_config_matches_the_schema_instance() {
        let bytes = include_bytes!("../../../deploy/config/browser-ingress-hosts.json");
        let map = HostMap::from_json(bytes).expect("repo host-map must parse");
        assert_eq!(map.listen, "0.0.0.0:88".parse().unwrap());
        assert_eq!(map.len(), 1);
        assert_eq!(
            map.session_for_host("kiroween.3tched.com"),
            Some("9f8cb45a-7462-3ad1-1f6f-900f9b4a4efd")
        );
    }

    #[test]
    fn rejects_wrong_format_or_unmatched() {
        let bad = KIROWEEN_JSON.replace(FORMAT, "other.v1");
        assert!(HostMap::from_json(bad.as_bytes()).is_err());
        let bad = KIROWEEN_JSON.replace(UNMATCHED_ENCRYPTED, "drop");
        assert!(HostMap::from_json(bad.as_bytes()).is_err());
    }

    #[test]
    fn named_host_wins_over_encrypted_label_path() {
        let map = map();
        let key = LabelKey::from_bytes([7u8; 16]);
        let domain = browser_label::DEFAULT_UI_DOMAIN;
        assert_eq!(
            resolve_ingress_session("kiroween.3tched.com", Some(&map), &key, domain).as_deref(),
            Some("9f8cb45a-7462-3ad1-1f6f-900f9b4a4efd")
        );

        let session = "5970fa9a-14fd-4d52-a530-e710614b8e04";
        let label = key.label(session).unwrap();
        let sni = format!("{label}.{domain}");
        assert_eq!(
            resolve_ingress_session(&sni, Some(&map), &key, domain).as_deref(),
            Some(session)
        );
        assert_eq!(
            resolve_ingress_session("unknown.3tched.com", Some(&map), &key, domain),
            None
        );
    }

    #[test]
    fn normalize_strips_trailing_dot_and_port() {
        assert_eq!(
            normalize_host("Kiroween.3tched.com."),
            "kiroween.3tched.com"
        );
        assert_eq!(
            normalize_host("kiroween.3tched.com:88"),
            "kiroween.3tched.com"
        );
    }
}
