//! Prints test vectors that tie the perspective key to the event chain, for
//! the browser verifier's tests: a binding event, a few spoken answers (each
//! recorded as a chain event, then signed), and every event's canonical bytes.
//!
//! The key comes from a fixed TEST seed so the vectors are stable. Never use
//! it for a real identity.
//!
//!   cargo run -p op-identity --example perspective_vectors > vectors.json

use op_identity::perspective::{PerspectiveKey, text_hash};
use op_state_store::event_chain::{ChainConfig, Decision, EventChain, OperationType};
use simd_json::json;

const PRINCIPAL: &str = "lab";
const NETWORK: &str = "https://lab.example/lab_desk";
const TEST_WG_KEY: &str = "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=";

fn main() -> anyhow::Result<()> {
    let key = PerspectiveKey::from_secret_bytes(&[0x3e; 32]);
    let binding = key.bind(PRINCIPAL, TEST_WG_KEY)?;
    let mut chain = EventChain::new(ChainConfig::default());

    let (bound_key, bound_wg, bound_sig) = (
        binding.perspective_key.clone(),
        binding.wg_public_key.clone(),
        binding.sig.clone(),
    );
    chain.record(
        PRINCIPAL.to_string(),
        "perspective".to_string(),
        "1".to_string(),
        OperationType::Custom("bind".to_string()),
        NETWORK.to_string(),
        vec![],
        Decision::Allow,
        &json!({
            "perspective_key": bound_key,
            "wg_public_key": bound_wg,
            "sig": bound_sig,
        }),
    );

    let answers = [
        "I am the Northgate Calibration Lab.",
        "Quote: torque wrench calibration, 3 working days, 85.00 USD.",
        "Unicode: Ångström, 東京, emoji \u{1F9EA}, quotes \"x\" and a backslash \\.",
        &"Long answer that crosses one Keccak block. ".repeat(8),
        "",
    ];
    let mut speeches = Vec::new();
    for (i, text) in answers.iter().enumerate() {
        let (public_key, hashed) = (key.public_b64url(), text_hash(text));
        let event = chain.record(
            PRINCIPAL.to_string(),
            "perspective".to_string(),
            "1".to_string(),
            OperationType::Custom("speak".to_string()),
            NETWORK.to_string(),
            vec![],
            Decision::Allow,
            &json!({
                "network": NETWORK,
                "perspective_key": public_key,
                "text_hash": hashed,
            }),
        );
        let at = format!("2026-12-20T15:04:{:02}Z", i);
        let envelope = key.speak(PRINCIPAL, NETWORK, event.event_id, &event.prev_hash, text, &at)?;
        envelope.verify_text(text)?;
        speeches.push(serde_json::json!({ "text": text, "envelope": envelope }));
    }

    let mut events = Vec::new();
    for event in chain.events() {
        let canonical = event
            .canonical_bytes()
            .ok_or_else(|| anyhow::anyhow!("event {} has no canonical bytes", event.event_id))?;
        events.push(serde_json::json!({
            "event_id": event.event_id,
            "prev_hash": event.prev_hash,
            "event_hash": event.event_hash,
            "canonical": canonical,
        }));
    }
    let verification = chain.verify_chain();
    anyhow::ensure!(verification.valid, "chain does not verify: {:?}", verification);

    let keccak_inputs = [
        String::new(),
        "abc".to_string(),
        "genesis".to_string(),
        "Ångström 東京 \u{1F9EA}".to_string(),
        "a".repeat(135),
        "a".repeat(136),
        "a".repeat(137),
    ];
    let keccak_strings: Vec<serde_json::Value> = keccak_inputs
        .iter()
        .map(|s| serde_json::json!({ "input": s, "keccak256": text_hash(s) }))
        .collect();
    let out = serde_json::json!({
        "note": "TEST vectors from a fixed seed. Never use this key for a real identity.",
        "genesis_hash": text_hash("genesis"),
        "binding": binding,
        "events": events,
        "speeches": speeches,
        "keccak_strings": keccak_strings,
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
