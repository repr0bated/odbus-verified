//! Push-only automated system graph refresh (`.kiro/specs/system-graph-refresh`).
//!
//! There is no watcher, subscriber, timer or poll. The code that completes a
//! graph-relevant change pushes a refresh here: `Runtime::call` after a
//! mutating call completes, and bridge start after the catalog is loaded.
//! The refresh is one `cozo.refresh_system_graph` call through
//! `Runtime::call` as the control-plane chatbot, resolved from its committed
//! container binding exactly as its 3tchedFS mount is (no identity is minted).
//!
//! Only an in-flight flag and the last start time are kept, in process
//! memory; they rate-limit pushes and are not a store.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use op_state_store::SideEffect;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::identity_binding::CONTROL_PLANE_CHATBOT_CONTAINER;
use crate::runtime::Runtime;

/// The public graph namespace `refresh_system_graph` replaces
/// (`system_graph_projection.rs`).
const NAMESPACE: &str = "runtime:public";
/// A push is skipped when the last refresh started less than this ago.
const MIN_INTERVAL_SECS: u64 = 300;
const ENV_SWITCH: &str = "OP_SYSTEM_GRAPH_AUTO_REFRESH";
const CONFLICT: &str = "system graph revision conflict";

static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static LAST_START: AtomicU64 = AtomicU64::new(0);

fn enabled() -> bool {
    std::env::var(ENV_SWITCH).map_or(true, |value| value.trim() != "0")
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The graph's own methods never push, so a refresh cannot trigger itself.
fn is_graph_method(plugin: &str, method: &str) -> bool {
    plugin == "cozo" && method.contains("system_graph")
}

/// Push point in `Runtime::call`: a call has reached `Completed`.
/// Reads and the graph's own methods change no topology and do not push.
pub(crate) fn after_completed(runtime: &Runtime, plugin: &str, method: &str) {
    if is_graph_method(plugin, method) {
        return;
    }
    let mutates = runtime
        .pinned_method(plugin, method)
        .is_ok_and(|(_, declaration)| declaration.side_effect != SideEffect::Read);
    if mutates {
        push_refresh(runtime);
    }
}

/// Push a refresh. Returns at once; never blocks or fails the caller.
pub(crate) fn push_refresh(runtime: &Runtime) {
    if !enabled() {
        return;
    }
    let now = now_secs();
    let last = LAST_START.load(Ordering::Acquire);
    if last != 0 && now.saturating_sub(last) < MIN_INTERVAL_SECS {
        return;
    }
    if IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    LAST_START.store(now, Ordering::Release);
    let runtime = runtime.clone();
    tokio::spawn(async move {
        match refresh_as_chatbot(&runtime).await {
            Ok(revision) => {
                tracing::info!(revision, origin = "system_graph_auto_refresh", "system graph refreshed")
            }
            // Kind only: the cause chain is not logged.
            Err(error) => tracing::warn!(
                origin = "system_graph_auto_refresh",
                reason = %error,
                "system graph refresh did not complete; the next push retries"
            ),
        }
        IN_FLIGHT.store(false, Ordering::Release);
    });
}

async fn refresh_as_chatbot(runtime: &Runtime) -> Result<u64> {
    let caller = crate::runtime_fuse::resolve_container_caller(
        runtime.catalog_dir(),
        &op_core::projection_shm::shm_state_dir(),
        CONTROL_PLANE_CHATBOT_CONTAINER,
    )
    .await
    .context("control-plane chatbot has no committed container identity")?;
    // One retry after a revision conflict (requirement 3.1); nothing else is retried.
    for attempt in 0..2 {
        let status = runtime
            .call(
                caller.clone(),
                "cozo",
                "system_graph_status",
                json!({ "namespace": NAMESPACE }),
                Uuid::new_v4(),
            )
            .await
            .map_err(|error| anyhow::anyhow!("system_graph_status: {error}"))?;
        let expected = current_revision(&status.result);
        match runtime
            .call(
                caller.clone(),
                "cozo",
                "refresh_system_graph",
                json!({ "expected_revision": expected }),
                Uuid::new_v4(),
            )
            .await
        {
            Ok(done) => {
                return Ok(done
                    .result
                    .get("revision")
                    .and_then(Value::as_u64)
                    .unwrap_or(expected + 1));
            }
            Err(error) if attempt == 0 && error.to_string().contains(CONFLICT) => continue,
            Err(error) => bail!("refresh_system_graph: {error}"),
        }
    }
    bail!("refresh_system_graph: revision conflict after one retry")
}

/// `SystemGraphStatusOutput { snapshot: Option<GraphSnapshotReceipt> }`; an
/// absent snapshot is revision 0, matching `replace_system_graph`.
fn current_revision(status: &Value) -> u64 {
    status
        .get("snapshot")
        .and_then(|snapshot| snapshot.get("revision"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}
