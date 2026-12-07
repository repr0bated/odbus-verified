//! The live state of one chat turn (`chat_sdk.Turn`), keyed by its operation
//! id: the typed AI SDK UI message stream parts it has produced so far, and
//! its cancel signal.
//!
//! `gateway_chat` maps each ZeroClaw `/ws/chat` frame to a part as it
//! arrives. A bridge-hosted 3tchedFS mount serves the parts to its own caller
//! through the turn's `call` file while the call runs
//! (`LocalExecutor::progress`), and cancels the turn when that caller asks on
//! the same descriptor (`LocalExecutor::cancel`). Nothing is pushed anywhere
//! and nothing outlives the call: the receipt is the turn's record.
//!
//! A text or reasoning delta is appended to the part before it when that part
//! has the same type, so only the last part grows and the document stays
//! close to the size of the text. The view is always a prefix of the turn:
//! once a part no longer fits, no later part is shown, and the reader takes
//! the rest of the answer from the receipt.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::watch;
use uuid::Uuid;

/// Live turns kept at once; the oldest is dropped past this.
const LIVE_TURNS: usize = 256;
/// A turn left open longer than this is dropped (its call has ended).
const STALE: Duration = Duration::from_secs(15 * 60);
/// Bound on one turn's parts as JSON, well under the 1 MiB a mount reads.
const LIVE_BYTES: usize = 256 * 1024;

struct Turn {
    parts: Vec<Value>,
    bytes: usize,
    full: bool,
    publish: bool,
    revision: u64,
    touched: Instant,
    /// The document for `revision`, built on the first read after a change.
    document: Option<(u64, Vec<u8>)>,
    cancel: watch::Sender<bool>,
}

static TURNS: LazyLock<Mutex<HashMap<Uuid, Turn>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// `OP_CHAT_STREAM=off|0|false|disabled` turns the live view off: the turn
/// publishes no parts while it runs and the receipt carries the answer.
pub(crate) fn enabled() -> bool {
    !std::env::var("OP_CHAT_STREAM").is_ok_and(|value| {
        matches!(value.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "disabled")
    })
}

/// Open the live state of one turn; it closes when the guard drops. A turn
/// can be cancelled even when the live view is off.
pub(crate) fn open(operation: Uuid) -> TurnGuard {
    let (cancel, cancelled) = watch::channel(false);
    if let Ok(mut turns) = TURNS.lock() {
        turns.retain(|_, turn| turn.touched.elapsed() < STALE);
        if turns.len() >= LIVE_TURNS
            && let Some(oldest) = turns.iter().min_by_key(|(_, turn)| turn.touched).map(|(id, _)| *id)
        {
            turns.remove(&oldest);
        }
        turns.insert(
            operation,
            Turn {
                parts: Vec::new(),
                bytes: 0,
                full: false,
                publish: enabled(),
                revision: 0,
                touched: Instant::now(),
                document: None,
                cancel,
            },
        );
    }
    TurnGuard { operation, cancelled }
}

pub(crate) struct TurnGuard {
    operation: Uuid,
    cancelled: watch::Receiver<bool>,
}

impl TurnGuard {
    /// Append one UI message stream part to the live view.
    pub(crate) fn push(&self, part: Value) {
        let Ok(mut turns) = TURNS.lock() else { return };
        let Some(turn) = turns.get_mut(&self.operation) else { return };
        if !turn.publish || turn.full {
            return;
        }
        let delta = match part["type"].as_str() {
            Some("text-delta" | "reasoning-delta") => part["delta"].as_str().map(str::to_owned),
            _ => None,
        };
        let size = match &delta {
            Some(delta) => escaped_len(delta),
            None => serde_json::to_string(&part).map_or(usize::MAX, |text| text.len()),
        };
        if turn.bytes.saturating_add(size) > LIVE_BYTES {
            turn.full = true;
            return;
        }
        turn.bytes += size;
        if let Some(delta) = &delta
            && let Some(last) = turn.parts.last_mut()
            && last["type"] == part["type"]
            && let Some(Value::String(text)) = last.get_mut("delta")
        {
            text.push_str(delta);
        } else {
            turn.parts.push(part);
        }
        turn.revision += 1;
        turn.touched = Instant::now();
    }

    /// Resolves once the turn's caller cancels it.
    pub(crate) async fn cancelled(&self) {
        let mut cancelled = self.cancelled.clone();
        let evicted = cancelled.wait_for(|cancelled| *cancelled).await.map(|_| ()).is_err();
        if evicted {
            // Evicted from the live table: nothing can cancel it any more.
            std::future::pending::<()>().await;
        }
    }
}

impl Drop for TurnGuard {
    fn drop(&mut self) {
        if let Ok(mut turns) = TURNS.lock() {
            turns.remove(&self.operation);
        }
    }
}

/// A delta's length as JSON string content: quotes, backslashes and control
/// characters are escaped (at most six bytes each).
fn escaped_len(text: &str) -> usize {
    text.len() + text.bytes().filter(|byte| *byte < 0x20 || matches!(byte, b'"' | b'\\')).count() * 5
}

/// Cancel a running turn. `false` when no turn with this operation id runs.
pub(crate) fn cancel(operation: Uuid) -> bool {
    let Ok(turns) = TURNS.lock() else { return false };
    let Some(turn) = turns.get(&operation) else { return false };
    turn.cancel.send_replace(true);
    true
}

/// The progress document a reader of the turn's `call` file sees while it
/// runs: `{"stream": {"revision", "parts"}}`.
pub(crate) fn snapshot(operation: Uuid) -> Option<Vec<u8>> {
    let mut turns = TURNS.lock().ok()?;
    let turn = turns.get_mut(&operation)?;
    if !turn.publish {
        return None;
    }
    if turn.document.as_ref().is_none_or(|(revision, _)| *revision != turn.revision) {
        let document = serde_json::to_vec(&json!({
            "stream": { "revision": turn.revision, "parts": turn.parts }
        }))
        .ok()?;
        turn.document = Some((turn.revision, document));
    }
    turn.document.as_ref().map(|(_, document)| document.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(operation: Uuid) -> Value {
        let live: Value = serde_json::from_slice(&snapshot(operation).unwrap()).unwrap();
        live["stream"]["parts"].clone()
    }

    #[test]
    fn deltas_coalesce_and_the_turn_closes() {
        let operation = Uuid::new_v4();
        assert!(snapshot(operation).is_none());
        let turn = open(operation);
        turn.push(json!({"type": "text-delta", "delta": "Hel"}));
        turn.push(json!({"type": "text-delta", "delta": "lo"}));
        turn.push(json!({"type": "tool-input-available", "toolCallId": "t1", "toolName": "x", "input": {}}));
        turn.push(json!({"type": "text-delta", "delta": "!"}));
        let live = parts(operation);
        assert_eq!(live.as_array().unwrap().len(), 3);
        assert_eq!(live[0]["delta"], "Hello");
        assert_eq!(live[2]["delta"], "!");
        drop(turn);
        assert!(snapshot(operation).is_none());
        assert!(!cancel(operation));
    }

    #[test]
    fn the_view_stays_a_prefix_past_its_bound() {
        let operation = Uuid::new_v4();
        let turn = open(operation);
        turn.push(json!({"type": "text-delta", "delta": "a".repeat(LIVE_BYTES)}));
        turn.push(json!({"type": "text-delta", "delta": "b"}));
        turn.push(json!({"type": "finish"}));
        let live = parts(operation);
        assert_eq!(live.as_array().unwrap().len(), 1);
        assert!(!live[0]["delta"].as_str().unwrap().ends_with('b'));
    }

    #[tokio::test]
    async fn cancel_reaches_the_running_turn() {
        let operation = Uuid::new_v4();
        let turn = open(operation);
        assert!(cancel(operation));
        tokio::time::timeout(Duration::from_secs(1), turn.cancelled()).await.unwrap();
    }
}
