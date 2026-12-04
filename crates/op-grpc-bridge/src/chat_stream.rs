//! The live buffer of one `ai_sdk` chat turn, keyed by its operation id.
//!
//! The bridge answers the SDK's model requests inside the turn's single
//! operation (`runtime_chat`). With streaming on, each provider text delta is
//! appended here as it arrives, and the turn's status moves from `generating`
//! to `judging` when JEV takes the whole answer. A bridge-hosted 3tchedFS mount
//! serves this buffer to its own caller through the turn's `call` file while
//! the call runs (`LocalExecutor::progress`); nothing is pushed anywhere.
//!
//! The buffer is shown before JEV's verdict. The receipt stays the only
//! answer: its text (or JEV's rejection) replaces what was streamed.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use uuid::Uuid;

/// Live turns kept at once; the oldest is dropped past this.
const LIVE_TURNS: usize = 256;
/// A turn left open longer than this is dropped (its call has ended).
const STALE: Duration = Duration::from_secs(15 * 60);
/// Same bound as one model reply's text.
const TEXT_LIMIT: usize = 256 * 1024;

struct Turn {
    status: &'static str,
    step: usize,
    text: String,
    revision: u64,
    touched: Instant,
}

static TURNS: LazyLock<Mutex<HashMap<Uuid, Turn>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// `OP_CHAT_STREAM=off|0|false|disabled` turns streaming off: the provider is
/// asked for one whole reply and the turn publishes nothing while it runs.
pub(crate) fn enabled() -> bool {
    !std::env::var("OP_CHAT_STREAM").is_ok_and(|value| {
        matches!(value.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "disabled")
    })
}

/// Open the buffer for one turn; it closes when the guard drops.
pub(crate) fn open(operation: Uuid) -> TurnGuard {
    if let Ok(mut turns) = TURNS.lock() {
        turns.retain(|_, turn| turn.touched.elapsed() < STALE);
        if turns.len() >= LIVE_TURNS
            && let Some(oldest) = turns.iter().min_by_key(|(_, turn)| turn.touched).map(|(id, _)| *id)
        {
            turns.remove(&oldest);
        }
        turns.insert(operation, Turn { status: "starting", step: 0, text: String::new(), revision: 0, touched: Instant::now() });
    }
    TurnGuard(operation)
}

pub(crate) struct TurnGuard(Uuid);
impl Drop for TurnGuard {
    fn drop(&mut self) {
        if let Ok(mut turns) = TURNS.lock() {
            turns.remove(&self.0);
        }
    }
}

fn with(operation: Uuid, change: impl FnOnce(&mut Turn)) {
    if let Ok(mut turns) = TURNS.lock()
        && let Some(turn) = turns.get_mut(&operation)
    {
        change(turn);
        turn.revision += 1;
        turn.touched = Instant::now();
    }
}

/// A new model request: its text starts empty.
pub(crate) fn step(operation: Uuid, step: usize) {
    with(operation, |turn| {
        turn.status = "generating";
        turn.step = step;
        turn.text.clear();
    });
}

/// One provider text delta. Past the bound the delta is dropped from the live
/// view only; the receipt still carries the whole answer.
pub(crate) fn delta(operation: Uuid, text: &str) {
    with(operation, |turn| {
        if turn.text.len() + text.len() <= TEXT_LIMIT {
            turn.text.push_str(text);
        }
    });
}

/// JEV is judging the whole answer.
pub(crate) fn judging(operation: Uuid) {
    with(operation, |turn| turn.status = "judging");
}

/// The model is defining components the canvas used and the catalog lacks.
pub(crate) fn composing(operation: Uuid) {
    with(operation, |turn| turn.status = "composing");
}

/// The progress document a reader of the turn's `call` file sees while it runs.
pub(crate) fn snapshot(operation: Uuid) -> Option<Vec<u8>> {
    let turns = TURNS.lock().ok()?;
    let turn = turns.get(&operation)?;
    serde_json::to_vec(&json!({
        "stream": {
            "status": turn.status,
            "step": turn.step,
            "revision": turn.revision,
            "text": turn.text,
        }
    }))
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turn_buffer_follows_steps_and_closes() {
        let operation = Uuid::new_v4();
        assert!(snapshot(operation).is_none());
        let guard = open(operation);
        step(operation, 1);
        delta(operation, "Hel");
        delta(operation, "lo");
        let live: serde_json::Value = serde_json::from_slice(&snapshot(operation).unwrap()).unwrap();
        assert_eq!(live["stream"]["text"], "Hello");
        assert_eq!(live["stream"]["status"], "generating");
        step(operation, 2);
        judging(operation);
        let live: serde_json::Value = serde_json::from_slice(&snapshot(operation).unwrap()).unwrap();
        assert_eq!(live["stream"]["text"], "");
        assert_eq!(live["stream"]["step"], 2);
        assert_eq!(live["stream"]["status"], "judging");
        drop(guard);
        assert!(snapshot(operation).is_none());
    }
}
