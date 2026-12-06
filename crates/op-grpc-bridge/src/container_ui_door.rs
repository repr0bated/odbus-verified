//! The container's own browser door: UI assets and the four RPCs the UI uses.
//!
//! The container is the identity. Every call here is one write to the
//! container's own 3tchedFS `call` file and every read is a read of that mount
//! (docs/FUSEFS.md §12), so identity is the mount's and never a value from the
//! request. This module holds no caller, grant, credential or `Runtime`: a call
//! file is admitted, tracked and receipted by the mount's normal path.
//!
//! FuseFS has no push. A `StateNotice` from this container's MutationEngine,
//! the writer of the SHM state this mount projects, is only the wakeup; each
//! value is re-read from `value.json`.
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use _3tched_fs::model::{MethodDecl, PluginSchema};
use _3tched_fs::mounted::{MountedDiagnostic, MountedNamespace};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use tokio::sync::{Semaphore, broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status};
use tower::Layer;

use crate::core::{BridgeCore, StateNotice, StateScope, json_to_proto_value, proto_value_to_json};
use crate::proto::plugin_service_server::{PluginService, PluginServiceServer};
use crate::proto::state_sync_server::{StateSync, StateSyncServer};
use crate::proto::{
    BatchMutateRequest, BatchMutateResponse, CallMethodRequest, CallMethodResponse, ChangeType,
    ErrorCode, GetPropertyRequest, GetPropertyResponse, GetSchemaRequest, GetSchemaResponse,
    GetStateRequest, GetStateResponse, ListPluginsResponse, MutateRequest, MutateResponse,
    PluginInfo, SetPropertyRequest, SetPropertyResponse, Signal, StateChange, StateFrameKind,
    SubscribeRequest, SubscribeSignalsRequest,
};

const MAX_BLOCKING_MOUNT_WORK: usize = 32;
const HEARTBEAT: Duration = Duration::from_secs(15);

/// The identity door's address, resolved as `runtime_bootstrap` resolves it.
pub(crate) fn enabled() -> Result<bool> {
    let identity_door = std::env::var("OP_GRPC_BRIDGE_LISTEN")
        .unwrap_or_else(|_| "10.0.0.2:8090".into())
        .parse()?;
    Ok(listen_address(identity_door)?.is_some())
}

/// The container's own address for this door, or `None` when it stays off:
/// `OP_UI_LISTEN` absent, or equal to the identity door.
pub(crate) fn listen_address(identity_door: SocketAddr) -> Result<Option<SocketAddr>> {
    parse_listen(
        crate::container_ui::setting("OP_UI_LISTEN")?.as_deref(),
        identity_door,
    )
}

fn parse_listen(value: Option<&str>, identity_door: SocketAddr) -> Result<Option<SocketAddr>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let addr: SocketAddr = value.parse().context("OP_UI_LISTEN is not an address")?;
    if addr == identity_door {
        return Ok(None);
    }
    // Guest-local only: lungs pushes (and optional loopback) terminate TLS here.
    ensure!(
        addr.port() != 0
            && (addr.ip().is_loopback() || addr.ip() == IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))),
        "OP_UI_LISTEN must be a guest-local address"
    );
    Ok(Some(addr))
}

/// The mounted operations this door uses; a seam for tests without FUSE.
pub(crate) trait UiNamespace: Send {
    fn view(&self) -> Result<Value>;
    fn schema(&self, plugin: &str) -> Result<PluginSchema>;
    fn state(&self, plugin: &str) -> Result<Value>;
    fn invoke(&self, path: &str, arguments: Value) -> Result<Value>;
    /// `invoke`, handing each progress document the running call publishes
    /// to `progress`. A mount that publishes none behaves as `invoke`.
    fn invoke_streaming(
        &self,
        path: &str,
        arguments: Value,
        _progress: &mut (dyn FnMut(&[u8]) + Send),
    ) -> Result<Value> {
        self.invoke(path, arguments)
    }
}

impl UiNamespace for MountedNamespace {
    fn view(&self) -> Result<Value> {
        self.catalog_view().cloned()
    }
    fn schema(&self, plugin: &str) -> Result<PluginSchema> {
        MountedNamespace::schema(self, plugin)
    }
    fn state(&self, plugin: &str) -> Result<Value> {
        MountedNamespace::state(self, plugin)
    }
    fn invoke(&self, path: &str, arguments: Value) -> Result<Value> {
        // Approval is its own call in the chat flow, before this one.
        MountedNamespace::invoke(self, path, arguments, true)
    }
    fn invoke_streaming(
        &self,
        path: &str,
        arguments: Value,
        progress: &mut (dyn FnMut(&[u8]) + Send),
    ) -> Result<Value> {
        MountedNamespace::invoke_streaming(self, path, arguments, true, |bytes| progress(bytes))
    }
}

type Open = Arc<dyn Fn() -> Result<Box<dyn UiNamespace>> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct UiService {
    core: BridgeCore,
    open: Open,
    permits: Arc<Semaphore>,
}

impl UiService {
    pub(crate) fn new(core: BridgeCore, mount: PathBuf) -> Self {
        Self::with_opener(
            core,
            Arc::new(move || {
                let namespace = crate::container_ui::open_own_mount(&mount)?;
                Ok(Box::new(namespace) as Box<dyn UiNamespace>)
            }),
        )
    }

    fn with_opener(core: BridgeCore, open: Open) -> Self {
        Self {
            core,
            open,
            permits: Arc::new(Semaphore::new(MAX_BLOCKING_MOUNT_WORK)),
        }
    }

    /// Open the mount afresh for each request: no schema or state is cached,
    /// and a remounted view is picked up. Kernel FUSE I/O never runs on an
    /// async worker.
    async fn on_mount<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn UiNamespace) -> Result<T, Status> + Send + 'static,
    ) -> Result<T, Status> {
        let permit = self
            .permits
            .clone()
            .try_acquire_owned()
            .map_err(|_| Status::resource_exhausted("container mount is busy"))?;
        let open = self.open.clone();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let namespace = open().map_err(|error| {
                tracing::warn!(error = %format!("{error:#}"), "container mount unavailable");
                Status::unavailable("container mount is unavailable")
            })?;
            work(namespace.as_ref())
        })
        .await
        .map_err(|_| Status::internal("container mount worker failed"))?
    }
}

fn read_failed(error: anyhow::Error) -> Status {
    tracing::warn!(error = %format!("{error:#}"), "container mount read failed");
    Status::unavailable("container mount read failed")
}

fn view_plugins(view: &Value) -> Result<Vec<String>, Status> {
    Ok(view["objects"]
        .as_object()
        .ok_or_else(|| Status::unavailable("mounted catalog is absent"))?
        .keys()
        .cloned()
        .collect())
}

fn mounted_schema(
    namespace: &dyn UiNamespace,
    view: &Value,
    plugin: &str,
) -> Result<PluginSchema, Status> {
    if view["objects"].get(plugin).is_none() {
        return Err(Status::not_found("plugin is absent from the container mount"));
    }
    namespace.schema(plugin).map_err(read_failed)
}

/// The sealed JSON omits defaults the mount writes out. Decode it the way the
/// mount does (`from_sealed`) and compare in the mount's typed form.
pub(crate) fn enforces(sealed: Option<&Value>, mounted: &Value) -> bool {
    sealed
        .and_then(|sealed| {
            serde_json::from_value::<op_state_store::PluginSchema>(sealed.clone()).ok()
        })
        .and_then(|sealed| _3tched_fs::model::from_sealed(sealed).ok())
        .and_then(|sealed| serde_json::to_value(sealed).ok())
        .is_some_and(|sealed| sealed == *mounted)
}

fn discloses_state(schema: &PluginSchema) -> bool {
    schema.public_state["paths"]
        .as_array()
        .is_some_and(|paths| !paths.is_empty())
}

/// Header names that carry a caller identity. `one_app` sends every request
/// carrying one to the door's identity stack; the mount service below still
/// refuses them as a second line.
fn identity_header(name: &str) -> bool {
    name == op_identity::sealed_id::HTTP_HEADER_NAME
        || name == "authorization"
        || name == "x-ghostbridge-genesis"
        || name == "x-wireguard-pubkey"
        || name.starts_with("x-oracle-")
        || name.starts_with("x-opdbus-identity-")
        || name.starts_with("x-opdbus-verified-")
}

/// The browser carries no identity, so any identity metadata is refused: a
/// request can never choose who it runs as.
#[allow(clippy::result_large_err)]
fn refuse_identity(request: Request<()>) -> Result<Request<()>, Status> {
    let carries_identity = request.metadata().keys().any(|key| {
        identity_header(match key {
            tonic::metadata::KeyRef::Ascii(key) => key.as_str(),
            tonic::metadata::KeyRef::Binary(key) => key.as_str(),
        })
    });
    if carries_identity {
        return Err(Status::unauthenticated(
            "the container is the identity; identity metadata is refused",
        ));
    }
    Ok(request)
}

/// A capability named by the caller may only restate the sealed one.
#[allow(clippy::result_large_err)]
fn check_capability<'a>(
    declaration: &MethodDecl,
    named: impl IntoIterator<Item = &'a str>,
) -> Result<(), Status> {
    for capability in named {
        if declaration.required_capability.as_deref() != Some(capability) {
            return Err(Status::permission_denied(
                "capability does not match sealed method",
            ));
        }
    }
    Ok(())
}

fn unknown_outcome(detail: Value) -> CallMethodResponse {
    // Neither success nor refusal: the effect may have happened.
    CallMethodResponse {
        success: false,
        result: Some(json_to_proto_value(&detail)),
        event_id: 0,
        event_hash: String::new(),
        error: None,
    }
}

/// Map a call file's outcome the way the identity door maps a runtime outcome.
fn call_response(outcome: Result<Value>) -> (CallMethodResponse, Option<String>) {
    match outcome {
        Ok(receipt) => {
            let engine = &receipt["result"];
            (
                CallMethodResponse {
                    success: engine["success"].as_bool().unwrap_or(false),
                    result: Some(json_to_proto_value(&engine["result"])),
                    event_id: engine["terminal_event_id"].as_u64().unwrap_or(0),
                    event_hash: engine["terminal_event_hash"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    error: None,
                },
                engine["operation_id"].as_str().map(str::to_owned),
            )
        }
        Err(error) => match error.downcast_ref::<MountedDiagnostic>() {
            Some(MountedDiagnostic(diagnostic)) => {
                let operation = diagnostic["operation_id"].as_str().map(str::to_owned);
                let code = match diagnostic["stage"].as_str() {
                    Some("parse" | "validate") => ErrorCode::ValidationFailed,
                    Some("call") => ErrorCode::PermissionDenied,
                    Some("register" | "credential" | "contract" | "admission") => {
                        ErrorCode::Internal
                    }
                    // outcome_unknown, transport, executor: not a proven refusal.
                    _ => return (unknown_outcome(diagnostic.clone()), operation),
                };
                (
                    CallMethodResponse {
                        success: false,
                        result: Some(json_to_proto_value(diagnostic)),
                        event_id: 0,
                        event_hash: String::new(),
                        error: Some(crate::service::mutation_error(
                            code,
                            diagnostic["error"].as_str().unwrap_or("call refused").to_owned(),
                        )),
                    },
                    operation,
                )
            }
            // The descriptor may already have dispatched; never a refusal.
            None => {
                tracing::warn!(error = %format!("{error:#}"), "call file outcome unknown");
                (
                    unknown_outcome(json!({
                        "stage": "outcome_unknown",
                        "error": "call file outcome is unknown; do not retry automatically",
                    })),
                    None,
                )
            }
        },
    }
}

#[async_trait::async_trait]
impl PluginService for UiService {
    async fn list_plugins(
        &self,
        _request: Request<()>,
    ) -> Result<Response<ListPluginsResponse>, Status> {
        let plugins = self
            .on_mount(|namespace| {
                let view = namespace.view().map_err(read_failed)?;
                view_plugins(&view)?
                    .into_iter()
                    .map(|id| {
                        let schema = mounted_schema(namespace, &view, &id)?;
                        Ok(PluginInfo {
                            name: schema.display_name.unwrap_or(schema.name),
                            version: schema.version,
                            description: schema.description,
                            dbus_path: op_plugins::canonical::plugin_path(&id),
                            interfaces: vec![op_plugins::canonical::plugin_interface(&id)],
                            tags: schema.tags,
                            id,
                        })
                    })
                    .collect::<Result<Vec<_>, Status>>()
            })
            .await?;
        Ok(Response::new(ListPluginsResponse { plugins }))
    }

    async fn get_schema(
        &self,
        request: Request<GetSchemaRequest>,
    ) -> Result<Response<GetSchemaResponse>, Status> {
        let req = request.into_inner();
        let schema = self
            .on_mount(move |namespace| {
                let view = namespace.view().map_err(read_failed)?;
                mounted_schema(namespace, &view, &req.plugin_id)
            })
            .await?;
        Ok(Response::new(GetSchemaResponse {
            schema_json: serde_json::to_string(&schema)
                .map_err(|_| Status::internal("mounted schema is not serializable"))?,
            dialect: if req.format.is_empty() {
                "json-schema".into()
            } else {
                req.format
            },
            version: schema.version,
        }))
    }

    async fn call_method(
        &self,
        request: Request<CallMethodRequest>,
    ) -> Result<Response<CallMethodResponse>, Status> {
        // The call file allocates its own operation id; do not accept one and
        // silently ignore it.
        if request.metadata().contains_key("x-opdbus-operation-id") {
            return Err(Status::invalid_argument(
                "the call file allocates the operation id",
            ));
        }
        let mut named = Vec::new();
        for value in request.metadata().get_all("x-opdbus-capability") {
            named.push(
                value
                    .to_str()
                    .map_err(|_| Status::permission_denied("invalid capability"))?
                    .to_owned(),
            );
        }
        let req = request.into_inner();
        if !req.capability_id.is_empty() {
            named.push(req.capability_id);
        }
        if !req.object_path.is_empty()
            && req.object_path != op_plugins::canonical::plugin_path(&req.plugin_id)
        {
            return Err(Status::invalid_argument(
                "method target is not the canonical plugin object",
            ));
        }
        let arguments = match req.arguments.as_slice() {
            [] => json!({}),
            [argument] => proto_value_to_json(argument),
            _ => {
                return Err(Status::invalid_argument(
                    "sealed methods require one named argument object",
                ));
            }
        };
        let (plugin, method) = (req.plugin_id, req.method_name);
        let (response, operation) = self.call_mounted(plugin, method, arguments, named, None).await?;
        let mut response = Response::new(response);
        if let Some(operation) = operation {
            response.metadata_mut().insert(
                "x-opdbus-operation-id",
                operation
                    .parse()
                    .map_err(|_| Status::internal("operation receipt metadata invalid"))?,
            );
        }
        Ok(response)
    }

    async fn get_property(
        &self,
        _request: Request<GetPropertyRequest>,
    ) -> Result<Response<GetPropertyResponse>, Status> {
        Err(not_served())
    }

    async fn set_property(
        &self,
        _request: Request<SetPropertyRequest>,
    ) -> Result<Response<SetPropertyResponse>, Status> {
        Err(not_served())
    }

    type SubscribeSignalsStream = ReceiverStream<Result<Signal, Status>>;
    async fn subscribe_signals(
        &self,
        _request: Request<SubscribeSignalsRequest>,
    ) -> Result<Response<Self::SubscribeSignalsStream>, Status> {
        Err(not_served())
    }
}

fn not_served() -> Status {
    Status::unimplemented("not served on the container UI door")
}

impl UiService {
    /// One sealed method call through this container's mount. With a progress
    /// sender, each progress document the running call publishes is sent on.
    async fn call_mounted(
        &self,
        plugin: String,
        method: String,
        arguments: Value,
        named: Vec<String>,
        progress: Option<mpsc::UnboundedSender<Vec<u8>>>,
    ) -> Result<(CallMethodResponse, Option<String>), Status> {
        self.on_mount(move |namespace| {
            let view = namespace.view().map_err(read_failed)?;
            let schema = mounted_schema(namespace, &view, &plugin)?;
            let declaration = schema
                .methods
                .get(&method)
                .ok_or_else(|| Status::not_found("method is absent"))?;
            check_capability(declaration, named.iter().map(String::as_str))?;
            _3tched_fs::dispatch::validate_arguments(declaration, &arguments)
                .map_err(|error| Status::invalid_argument(error.to_string()))?;
            let path = format!(
                "plugins/{}/operations/{}/call",
                _3tched_fs::namespace::encode_component(&plugin),
                _3tched_fs::namespace::encode_component(&method)
            );
            Ok(call_response(match progress {
                Some(progress) => namespace.invoke_streaming(&path, arguments, &mut |bytes: &[u8]| {
                    let _ = progress.send(bytes.to_vec());
                }),
                None => namespace.invoke(&path, arguments),
            }))
        })
        .await
    }

    /// Replace a committed frame's value with the mount's own projection.
    /// `None` when the mount discloses nothing for that plugin.
    #[allow(clippy::result_large_err)]
    fn mounted_frame(
        namespace: &dyn UiNamespace,
        view: &Value,
        mut frame: StateChange,
    ) -> Result<Option<StateChange>, Status> {
        if view["objects"].get(&frame.plugin_id).is_none() {
            return Ok(None);
        }
        let schema = mounted_schema(namespace, view, &frame.plugin_id)?;
        if !discloses_state(&schema) {
            return Ok(None);
        }
        if frame.new_value.is_some() {
            let value = namespace.state(&frame.plugin_id).map_err(read_failed)?;
            frame.new_value = Some(json_to_proto_value(&value));
        }
        frame.old_value = None;
        Ok(Some(frame))
    }

    /// Schema frames carry the mounted schema, and only while it is the schema
    /// this bridge enforces.
    fn schema_frame(
        core: &BridgeCore,
        namespace: &dyn UiNamespace,
        view: &Value,
        plugin: &str,
    ) -> Result<StateChange, Status> {
        let schema = serde_json::to_value(mounted_schema(namespace, view, plugin)?)
            .map_err(|_| Status::internal("mounted schema is not serializable"))?;
        let pinned = core
            .catalog()
            .plugin(plugin)
            .filter(|pinned| enforces(pinned.schema.as_ref(), &schema))
            .ok_or_else(|| {
                Status::failed_precondition("mounted schema differs from the sealed catalog")
            })?;
        Ok(StateChange {
            plugin_id: plugin.to_owned(),
            object_path: pinned.dbus_path.clone(),
            change_type: ChangeType::SchemaMigration as i32,
            member_name: pinned.schema_hash.clone(),
            new_value: Some(json_to_proto_value(&schema)),
            frame_kind: StateFrameKind::InitialState as i32,
            schema_hash: pinned.schema_hash.clone(),
            catalog_hash: core.catalog().hash().to_string(),
            ..Default::default()
        })
    }

    async fn hydrate(&self, req: &SubscribeRequest) -> Result<Vec<StateChange>, Status> {
        let core = self.core.clone();
        let req = req.clone();
        self.on_mount(move |namespace| {
            let view = namespace.view().map_err(read_failed)?;
            let mut frames = Vec::new();
            if req.include_initial_state {
                let (committed, _) = core
                    .committed_subscription(&StateScope::Public, true)
                    .map_err(|_| Status::unavailable("public state hydration unavailable"))?;
                for frame in committed {
                    if crate::service::state_matches(&req, &frame)
                        && let Some(frame) = Self::mounted_frame(namespace, &view, frame)?
                    {
                        frames.push(frame);
                    }
                }
            }
            if req.include_schema {
                for plugin in view_plugins(&view)? {
                    if !req.plugin_ids.is_empty() && !req.plugin_ids.contains(&plugin) {
                        continue;
                    }
                    frames.push(Self::schema_frame(&core, namespace, &view, &plugin)?);
                }
            }
            Ok(frames)
        })
        .await
    }

    async fn live_frame(&self, notice: StateNotice) -> Result<Option<StateChange>, Status> {
        let core = self.core.clone();
        self.on_mount(move |namespace| {
            let Some(frame) = core
                .committed_frame(&StateScope::Public, &notice)
                .map_err(|_| Status::unavailable("committed state observation unavailable"))?
            else {
                return Ok(None);
            };
            let view = namespace.view().map_err(read_failed)?;
            Self::mounted_frame(namespace, &view, frame)
        })
        .await
    }

    async fn forward(
        self,
        req: SubscribeRequest,
        initial: Vec<StateChange>,
        mut notices: broadcast::Receiver<StateNotice>,
        tx: mpsc::Sender<Result<StateChange, Status>>,
    ) {
        let mut generations = std::collections::HashMap::<String, u64>::new();
        for frame in initial {
            if frame.change_type != ChangeType::SchemaMigration as i32 {
                generations.insert(frame.plugin_id.clone(), frame.state_generation);
            }
            if tx.send(Ok(frame)).await.is_err() {
                return;
            }
        }
        // Keepalive only: it reads neither the mount nor state.
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        heartbeat.tick().await;
        loop {
            let notice = tokio::select! {
                _ = tx.closed() => return,
                _ = heartbeat.tick() => {
                    let frame = StateChange {
                        frame_kind: StateFrameKind::Heartbeat as i32,
                        catalog_hash: self.core.catalog().hash().to_string(),
                        ..Default::default()
                    };
                    if tx.send(Ok(frame)).await.is_err() {
                        return;
                    }
                    continue;
                }
                notice = notices.recv() => notice,
            };
            let notice = match notice {
                Ok(notice) => notice,
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let _ = tx
                        .send(Err(Status::data_loss(
                            "committed state stream lagged; hydrate again",
                        )))
                        .await;
                    return;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            };
            if !notice.state_committed || notice.scope != StateScope::Public {
                continue;
            }
            match self.live_frame(notice).await {
                Ok(Some(frame)) => {
                    if generations
                        .get(&frame.plugin_id)
                        .is_some_and(|seen| *seen >= frame.state_generation)
                    {
                        continue;
                    }
                    generations.insert(frame.plugin_id.clone(), frame.state_generation);
                    if crate::service::state_matches(&req, &frame) && tx.send(Ok(frame)).await.is_err()
                    {
                        return;
                    }
                }
                Ok(None) => {}
                // A missed frame breaks the order; the client hydrates again.
                Err(status) => {
                    tracing::warn!(%status, "container state feed ended");
                    let _ = tx
                        .send(Err(Status::data_loss(
                            "committed state could not be read; hydrate again",
                        )))
                        .await;
                    return;
                }
            }
        }
    }
}

#[async_trait::async_trait]
impl StateSync for UiService {
    type SubscribeStream = ReceiverStream<Result<StateChange, Status>>;

    async fn subscribe(
        &self,
        request: Request<SubscribeRequest>,
    ) -> Result<Response<Self::SubscribeStream>, Status> {
        let req = request.into_inner();
        // Subscribe before reading so no commit falls between the two.
        let notices = self.core.subscribe_commits();
        let initial = self.hydrate(&req).await?;
        let (tx, rx) = mpsc::channel(128);
        tokio::spawn(self.clone().forward(req, initial, notices, tx));
        Ok(Response::new(ReceiverStream::new(rx)))
    }

    async fn mutate(
        &self,
        _request: Request<MutateRequest>,
    ) -> Result<Response<MutateResponse>, Status> {
        Err(not_served())
    }

    async fn get_state(
        &self,
        _request: Request<GetStateRequest>,
    ) -> Result<Response<GetStateResponse>, Status> {
        Err(not_served())
    }

    async fn batch_mutate(
        &self,
        _request: Request<BatchMutateRequest>,
    ) -> Result<Response<BatchMutateResponse>, Status> {
        Err(not_served())
    }
}

/// Submit one selection through the bound FUSE mount.
async fn exchange_selection(
    service: UiService,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    use axum::http::StatusCode;
    let mut request = Request::new(());
    *request.metadata_mut() = tonic::metadata::MetadataMap::from_headers(headers);
    let error = |status, message: &str| (status, axum::Json(json!({ "error": message })));
    if let Err(status) = refuse_identity(request) {
        return error(StatusCode::UNAUTHORIZED, status.message());
    }
    let Some(fields) = body.as_object() else {
        return error(StatusCode::BAD_REQUEST, "selection must be an object");
    };
    let calls = crate::exchange_point::selection_calls(fields);
    let [(plugin, method, arguments)] = calls.as_slice() else {
        return error(StatusCode::BAD_REQUEST, "submit one mode or model selection");
    };
    let response = service.call_method(Request::new(CallMethodRequest {
        plugin_id: (*plugin).into(),
        method_name: (*method).into(),
        arguments: vec![json_to_proto_value(arguments)],
        ..Default::default()
    })).await;
    match response {
        Ok(response) => {
            let operation_id = response.metadata().get("x-opdbus-operation-id")
                .and_then(|value| value.to_str().ok()).map(str::to_owned);
            let receipt = response.into_inner();
            let status = if receipt.success { StatusCode::OK } else { StatusCode::UNPROCESSABLE_ENTITY };
            (status, axum::Json(json!({
                "success": receipt.success,
                "result": receipt.result.as_ref().map(proto_value_to_json),
                "event_id": receipt.event_id,
                "event_hash": receipt.event_hash,
                "operation_id": operation_id,
            })))
        }
        Err(status) => {
            let code = match status.code() {
                tonic::Code::InvalidArgument => StatusCode::BAD_REQUEST,
                tonic::Code::PermissionDenied => StatusCode::FORBIDDEN,
                tonic::Code::NotFound => StatusCode::NOT_FOUND,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            };
            error(code, status.message())
        }
    }
}

/// The AI SDK chat on this container's door. The browser sends the SDK's own
/// `{ model, messages }` (its `convertToModelMessages` output); the turn is one
/// sealed `ai_sdk.generateText` call through this container's mount, answered
/// as the AI SDK UI message stream. `start` goes out at once, the rest when the
/// call's receipt is read. A refusal or an unconfirmed outcome is an `error`
/// chunk and is never retried here.
async fn chat_turn(
    service: UiService,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> axum::response::Response {
    use axum::http::{HeaderName, StatusCode, header};
    use axum::response::IntoResponse;
    use tokio_stream::StreamExt;
    let mut request = Request::new(());
    *request.metadata_mut() = tonic::metadata::MetadataMap::from_headers(headers);
    if let Err(status) = refuse_identity(request) {
        return (StatusCode::UNAUTHORIZED, axum::Json(json!({ "error": status.message() })))
            .into_response();
    }
    let arguments = json!({ "model": body["model"], "messages": body["messages"] });
    let (chunks, receiver) = mpsc::channel::<Value>(64);
    tokio::spawn(async move {
        let _ = render_turn(service, arguments, chunks).await;
    });
    let events = ReceiverStream::new(receiver)
        .map(|chunk| Ok::<_, std::convert::Infallible>(format!("data: {chunk}\n\n")))
        .chain(tokio_stream::once(Ok("data: [DONE]\n\n".to_owned())));
    (
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
            (HeaderName::from_static("x-vercel-ai-ui-message-stream"), "v1"),
            (HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        axum::body::Body::from_stream(events),
    )
        .into_response()
}

/// The turn's answer text from one `generateText` receipt, or the error the
/// browser is shown.
fn receipt_text(response: Result<(CallMethodResponse, Option<String>), Status>) -> Result<String, String> {
    let receipt = match response {
        Ok((receipt, _)) => receipt,
        Err(status) => return Err(status.message().to_owned()),
    };
    if !receipt.success {
        return Err(match receipt.error {
            Some(refusal) => format!("ai_sdk.generateText was refused: {}", refusal.message),
            // Neither success nor refusal: the model run may have completed.
            None => {
                "The reply could not be confirmed. Check the receipt before sending again.".to_owned()
            }
        });
    }
    let result = receipt.result.as_ref().map(proto_value_to_json).unwrap_or(Value::Null);
    let result = result.get("result").cloned().unwrap_or(result);
    // JEV judged the answer in the same call and rejected it; the text stays in the bridge.
    if let Some(rejected) = result["rejected"].as_str() {
        return Err(format!("JEV rejected the answer ({rejected})."));
    }
    result["text"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "ai_sdk.generateText returned no text.".to_owned())
}

/// The chat turn as one ordered UI render stream (AI SDK UI message chunks):
/// `start`; then, as they happen, `data-turn` status, prose as `text-*`,
/// canvas patches as `data-spec`, and this container's committed SHM plugin
/// state as `data-state` frames (re-read from the mount, as `Subscribe` does);
/// then the receipt. What streamed is shown before JEV's verdict; the receipt
/// is the answer, so when it differs (JEV rejected the turn, or a later model
/// step replaced the text) a `data-replace` carries the whole rendered turn
/// that stands, prose and patches, and the browser shows only that.
async fn render_turn(service: UiService, arguments: Value, chunks: mpsc::Sender<Value>) -> Option<()> {
    let send = |chunk: Value| {
        let chunks = chunks.clone();
        async move { chunks.send(chunk).await.ok() }
    };
    send(json!({ "type": "start" })).await?;
    let mut arguments = arguments;
    if let Ok(Some(system)) = service.on_mount(|namespace| Ok(canvas_prompt(namespace))).await {
        arguments["system"] = Value::String(system);
    }
    // Subscribe before the call so no commit made during the turn is missed.
    let mut notices = service.core.subscribe_commits();
    let mut notices_open = true;
    let (progress, mut updates) = mpsc::unbounded_channel::<Vec<u8>>();
    let mut call = {
        let service = service.clone();
        tokio::spawn(async move {
            service
                .call_mounted("ai_sdk".into(), "generateText".into(), arguments, Vec::new(), Some(progress))
                .await
        })
    };
    let mut live = LiveTurn::default();
    let response = loop {
        tokio::select! {
            biased;
            Some(bytes) = updates.recv() => {
                for chunk in live.progress(&bytes) { send(chunk).await?; }
            }
            notice = notices.recv(), if notices_open => match notice {
                Ok(notice) if notice.state_committed && notice.scope == StateScope::Public => {
                    if let Ok(Some(frame)) = service.live_frame(notice).await {
                        send(state_chunk(&frame)).await?;
                    }
                }
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => notices_open = false,
            },
            joined = &mut call => {
                break joined.unwrap_or_else(|_| Err(Status::internal("chat turn worker failed")));
            }
        }
    };
    while let Ok(bytes) = updates.try_recv() {
        for chunk in live.progress(&bytes) {
            send(chunk).await?;
        }
    }
    for chunk in live.finish(receipt_text(response)) {
        send(chunk).await?;
    }
    Some(())
}

/// How the model draws a view: the mounted `json_render` chat canvas
/// components and the spec-stream format `ui_render_stream` turns into
/// `data-spec` parts. Without it the model writes free-form JSON as prose.
fn canvas_prompt(namespace: &dyn UiNamespace) -> Option<String> {
    const BUDGET: usize = 48 * 1024;
    let schema = namespace.schema("json_render").ok()?;
    let components = schema.fields.get("chat_canvas_profile")?.default.as_ref()?["components"].as_array()?.clone();
    let mut catalog = String::new();
    for component in &components {
        let Some(name) = component["name"].as_str() else { continue };
        let description = component["description"].as_str().unwrap_or_default();
        let props = serde_json::to_string(&component["props_schema"]).unwrap_or_default();
        let full = format!("- {name}: {description} props schema {props}\n");
        let short = format!("- {name}: {description}\n");
        catalog.push_str(if catalog.len() + full.len() <= BUDGET { &full } else { &short });
    }
    if catalog.is_empty() {
        return None;
    }
    Some(format!(
        "You are the chatbot of this UI. Answer in short plain prose. When the user asks to see, show, list, \
draw or open something, or a view would help, draw it on the canvas: after your prose write a fenced block \
that opens with ```spec on its own line and closes with ``` on its own line. Inside it write one JSON Patch \
operation per line (no other text) that builds a json-render spec {{\"root\":\"<id>\",\"elements\":{{...}}}}:\n\
```spec\n\
{{\"op\":\"add\",\"path\":\"/root\",\"value\":\"main\"}}\n\
{{\"op\":\"add\",\"path\":\"/elements/main\",\"value\":{{\"type\":\"Card\",\"props\":{{...}},\"children\":[\"title\"]}}}}\n\
{{\"op\":\"add\",\"path\":\"/elements/title\",\"value\":{{\"type\":\"Heading\",\"props\":{{...}},\"children\":[]}}}}\n\
```\n\
Every element has type, props and children (ids of other elements). Use only these components, and give \
each one props that satisfy its props schema (include every required prop; use null where allowed):\n{catalog}\n\
Never put JSON, code or instructions for the user outside the spec fence, and never explain the JSON. \
Do not tell the user how to build anything: draw it."
    ))
}

/// One committed state frame as a UI chunk, in the browser feed's own shape.
fn state_chunk(frame: &StateChange) -> Value {
    json!({
        "type": "data-state",
        "transient": true,
        "data": {
            "plugin_id": frame.plugin_id,
            "object_path": frame.object_path,
            "change_type": frame.change_type,
            "value": frame.new_value.as_ref().map(proto_value_to_json),
            "schema_hash": frame.schema_hash,
            "catalog_hash": frame.catalog_hash,
            "state_generation": frame.state_generation.to_string(),
        }
    })
}

/// What the browser has been shown of the running turn.
#[derive(Default)]
struct LiveTurn {
    status: String,
    step: u64,
    raw: String,
    compiler: crate::ui_render_stream::RenderCompiler,
    text_id: u32,
    text_open: bool,
    prose: String,
    patches: Vec<Value>,
    shown: bool,
    restarted: bool,
}

impl LiveTurn {
    fn progress(&mut self, bytes: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        // A read racing completion can return the receipt; only progress counts.
        let Ok(document) = serde_json::from_slice::<Value>(bytes) else { return out };
        let Some(live) = document.get("stream") else { return out };
        let status = live["status"].as_str().unwrap_or_default();
        let step = live["step"].as_u64().unwrap_or(0);
        if !status.is_empty() && (status != self.status || step != self.step) {
            self.status = status.to_owned();
            out.push(json!({ "type": "data-turn", "transient": true, "data": { "status": status, "step": step } }));
        }
        if step != self.step {
            // A new model request starts a new text; what showed is settled by
            // the receipt's `data-replace`.
            let events = self.compiler.flush();
            self.emit(events, &mut out);
            self.close(&mut out);
            if self.shown {
                self.restarted = true;
            }
            self.step = step;
            self.raw.clear();
            self.compiler = Default::default();
        }
        let text = live["text"].as_str().unwrap_or_default();
        if let Some(delta) = text.strip_prefix(self.raw.as_str()).filter(|delta| !delta.is_empty()) {
            let events = self.compiler.feed(delta);
            self.raw = text.to_owned();
            self.emit(events, &mut out);
        }
        out
    }

    fn emit(&mut self, events: Vec<crate::ui_render_stream::RenderEvent>, out: &mut Vec<Value>) {
        use crate::ui_render_stream::RenderEvent;
        for event in events {
            self.shown = true;
            match event {
                RenderEvent::Text(text) => {
                    if !self.text_open {
                        self.text_id += 1;
                        self.text_open = true;
                        out.push(json!({ "type": "text-start", "id": format!("text-{}", self.text_id) }));
                    }
                    out.push(json!({ "type": "text-delta", "id": format!("text-{}", self.text_id), "delta": text }));
                    self.prose.push_str(&text);
                }
                RenderEvent::Patch(patch) => {
                    self.close(out);
                    out.push(json!({ "type": "data-spec", "data": { "type": "patch", "patch": patch } }));
                    self.patches.push(patch);
                }
            }
        }
    }

    fn close(&mut self, out: &mut Vec<Value>) {
        if self.text_open {
            out.push(json!({ "type": "text-end", "id": format!("text-{}", self.text_id) }));
            self.text_open = false;
        }
    }

    fn finish(mut self, outcome: Result<String, String>) -> Vec<Value> {
        let mut out = Vec::new();
        let events = self.compiler.flush();
        self.emit(events, &mut out);
        self.close(&mut out);
        match outcome {
            Err(error) => {
                if self.shown {
                    out.push(json!({ "type": "data-replace", "data": { "text": "", "patches": [] } }));
                }
                out.push(json!({ "type": "data-turn", "transient": true, "data": { "status": "failed", "step": self.step } }));
                out.push(json!({ "type": "error", "errorText": error }));
            }
            Ok(text) => {
                let rejected = text.starts_with("JEV rejected this answer (");
                if !self.shown {
                    let mut compiler = crate::ui_render_stream::RenderCompiler::default();
                    let mut events = compiler.feed(&text);
                    events.extend(compiler.flush());
                    self.emit(events, &mut out);
                    self.close(&mut out);
                } else {
                    let (prose, patches) = crate::ui_render_stream::split_all(&text);
                    if self.restarted || prose != self.prose || patches != self.patches {
                        out.push(json!({ "type": "data-replace", "data": { "text": prose, "patches": patches } }));
                    }
                }
                let status = if rejected { "rejected" } else { "done" };
                out.push(json!({ "type": "data-turn", "transient": true, "data": { "status": status, "step": self.step } }));
                out.push(json!({ "type": "finish" }));
            }
        }
        out
    }
}

/// Every other gRPC path gets tonic's `UNIMPLEMENTED` fallback.
pub(crate) fn router(service: UiService) -> axum::Router {
    let web = tonic_web::GrpcWebLayer::new();
    let app = tonic::service::Routes::new(web.layer(StateSyncServer::with_interceptor(
        service.clone(),
        refuse_identity,
    )))
    .add_service(web.layer(PluginServiceServer::with_interceptor(
        service.clone(),
        refuse_identity,
    )))
    .prepare()
    .into_axum_router();
    // tonic's router is axum 0.8; mount it as a plain service under axum 0.7.
    let catalog = service.clone();
    let plugins = service.clone();
    let schema = service.clone();
    let chat = service.clone();
    axum::Router::new()
        .route(
            crate::exchange_point::PATH,
            axum::routing::post(move |headers, body| exchange_selection(service.clone(), headers, body)),
        )
        .route(
            "/api/chat",
            axum::routing::post(move |headers, body| chat_turn(chat.clone(), headers, body)),
        )
        // Schema delivery for the browser, read from this container's mounted
        // sealed catalog (the same PluginSchema `GetSchema` returns). These
        // replace op-web's `/api/schema`, `/api/plugins`, `/api/plugin-schema/:id`.
        .route(
            "/api/schema",
            axum::routing::get(move |headers: axum::http::HeaderMap| {
                http_catalog(catalog.clone(), headers)
            }),
        )
        .route(
            "/api/plugins",
            axum::routing::get(move |headers: axum::http::HeaderMap| {
                http_plugins(plugins.clone(), headers)
            }),
        )
        .route(
            "/api/plugin-schema/:plugin_id",
            axum::routing::get(
                move |headers: axum::http::HeaderMap,
                      axum::extract::Path(plugin_id): axum::extract::Path<String>| {
                    http_plugin_schema(schema.clone(), headers, plugin_id)
                },
            ),
        )
        .fallback_service(app)
}

fn http_identity_refused(headers: &axum::http::HeaderMap) -> Result<(), Status> {
    if headers.keys().any(|name| identity_header(name.as_str())) {
        return Err(Status::unauthenticated(
            "the container is the identity; identity metadata is refused",
        ));
    }
    Ok(())
}

fn http_json(result: Result<Value, Status>) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    match result {
        Ok(value) => axum::Json(value).into_response(),
        Err(status) => {
            let code = match status.code() {
                tonic::Code::Unauthenticated => StatusCode::UNAUTHORIZED,
                tonic::Code::NotFound => StatusCode::NOT_FOUND,
                tonic::Code::ResourceExhausted => StatusCode::TOO_MANY_REQUESTS,
                _ => StatusCode::SERVICE_UNAVAILABLE,
            };
            (code, axum::Json(json!({ "error": status.message() }))).into_response()
        }
    }
}

/// `GET /api/schema`: this container's mounted catalog view (plugin ids and
/// their sealed hashes), as sealed. No hand-built shape.
async fn http_catalog(service: UiService, headers: axum::http::HeaderMap) -> axum::response::Response {
    if let Err(status) = http_identity_refused(&headers) {
        return http_json(Err(status));
    }
    http_json(
        service
            .on_mount(|namespace| namespace.view().map_err(read_failed))
            .await,
    )
}

/// `GET /api/plugins`: plugin ids present in the mounted catalog.
async fn http_plugins(service: UiService, headers: axum::http::HeaderMap) -> axum::response::Response {
    if let Err(status) = http_identity_refused(&headers) {
        return http_json(Err(status));
    }
    http_json(
        service
            .on_mount(|namespace| {
                let view = namespace.view().map_err(read_failed)?;
                Ok(json!({ "plugins": view_plugins(&view)? }))
            })
            .await,
    )
}

/// `GET /api/plugin-schema/:id`: one sealed PluginSchema from the mount.
async fn http_plugin_schema(
    service: UiService,
    headers: axum::http::HeaderMap,
    plugin_id: String,
) -> axum::response::Response {
    if let Err(status) = http_identity_refused(&headers) {
        return http_json(Err(status));
    }
    http_json(
        service
            .on_mount(move |namespace| {
                let view = namespace.view().map_err(read_failed)?;
                let schema = mounted_schema(namespace, &view, &plugin_id)?;
                serde_json::to_value(schema)
                    .map_err(|_| Status::internal("mounted schema is not serializable"))
            })
            .await,
    )
}

/// The one Axum app (owner 2026-11-29): served on `127.0.0.1:8443`, to lungs
/// `ReceiveBrowser` pushes, and to every non-`/compliance*` request the 8090
/// door hands over. Registered by `UiDoor::bind`; unset where no UI door runs.
static ONE_APP: std::sync::OnceLock<axum::Router> = std::sync::OnceLock::new();

/// The door's identity-verified service stack, built once by
/// `server::bind_production` (gRPC services for native gRPC and gRPC-Web, the
/// identity interceptor that reads the identity sled, CORS, exchange point)
/// and reused here as-is: the one app authenticates identity-bearing requests
/// with exactly the door's code, never a copy.
static IDENTITY_STACK: std::sync::OnceLock<axum::Router> = std::sync::OnceLock::new();

pub(crate) fn register_identity_stack(stack: axum::Router) {
    let _ = IDENTITY_STACK.set(stack);
}

/// Requests for the identity stack: native gRPC (lungs, CLI and other HTTP/2
/// machine clients), CORS preflight, and anything carrying a caller identity.
/// Everything else is an anonymous browser request for the container mount.
fn identity_routed(request: &axum::extract::Request) -> bool {
    let headers = request.headers();
    let native_grpc = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.starts_with("application/grpc") && !value.starts_with("application/grpc-web")
        });
    native_grpc
        || (*request.method() == axum::http::Method::OPTIONS
            && headers.contains_key(axum::http::header::ACCESS_CONTROL_REQUEST_METHOD))
        || headers.keys().any(|name| identity_header(name.as_str()))
}

async fn dispatch(target: axum::Router, request: axum::extract::Request) -> axum::response::Response {
    use tower::ServiceExt;
    match target.oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// Wrap the container UI app as the one app: identity-routed requests go to
/// the door's identity stack (verified there, as on 8090 before); the rest
/// run under the container's own mount identity (`router` + assets).
fn one_app(ui: axum::Router) -> axum::Router {
    axum::Router::new().fallback(move |request: axum::extract::Request| {
        let target = match IDENTITY_STACK.get() {
            Some(stack) if identity_routed(&request) => stack.clone(),
            _ => ui.clone(),
        };
        dispatch(target, request)
    })
}

/// 8090 door fallback (everything but `/compliance*`): hand the request to the
/// one app. With no UI door in this process (host bridge) the identity stack
/// serves it directly, as before.
pub(crate) async fn route_from_door(
    stack: axum::Router,
    request: axum::extract::Request,
) -> axum::response::Response {
    dispatch(ONE_APP.get().cloned().unwrap_or(stack), request).await
}

/// When set to `1`/`true`/`yes`, skip the `127.0.0.1:8443` loopback listener.
/// Pushed sockets still reach this door over lungs (`ReceiveBrowser`). Keep the
/// loopback bound (default) until every splice caller is gone.
fn retire_loopback() -> bool {
    matches!(
        crate::container_ui::setting("OP_UI_RETIRE_LOOPBACK")
            .ok()
            .flatten()
            .as_deref()
            .map(str::trim),
        Some("1" | "true" | "yes" | "on")
    )
}

/// The container's UI door: TLS + `router`, fed by host lungs pushes and
/// optionally by a local loopback listener (legacy splice target).
/// The identity door's admission is unaffected.
pub(crate) struct UiDoor {
    listener: Option<tokio::net::TcpListener>,
    tls: Arc<tokio_rustls::rustls::ServerConfig>,
    app: axum::Router,
    /// Address reported as local for handed connections (loopback or listen).
    local_addr: SocketAddr,
}

impl UiDoor {
    /// `None` when `OP_UI_LISTEN` leaves this door off.
    pub(crate) async fn bind(
        identity_door: SocketAddr,
        core: BridgeCore,
        identity: &crate::tls_door::PemIdentity,
    ) -> Result<Option<Self>> {
        let Some(addr) = listen_address(identity_door)? else {
            return Ok(None);
        };
        ensure!(
            crate::container_ui::setting("CHAT_UI_DIR")?.is_some(),
            "OP_UI_LISTEN requires CHAT_UI_DIR"
        );
        let service = UiService::new(core, crate::container_ui::mount_path()?);
        let app = one_app(crate::container_ui::assets(router(service))?);
        // The 8090 door hands everything but /compliance* to this same app.
        let _ = ONE_APP.set(app.clone());
        let tls = identity.server_config()?;
        let listener = if retire_loopback() {
            tracing::info!(
                %addr,
                "container UI loopback listener retired; serving lungs-pushed sockets only"
            );
            None
        } else {
            Some(tokio::net::TcpListener::bind(addr).await?)
        };
        Ok(Some(Self {
            app,
            tls,
            listener,
            local_addr: addr,
        }))
    }

    pub(crate) async fn serve<F: Future<Output = ()>>(self, shutdown: F) -> Result<()> {
        let (stop, stopped) = tokio::sync::watch::channel(false);
        let door = crate::tls_door::UpgradeableDoor::new(
            self.tls.clone(),
            self.app.clone(),
            self.local_addr,
            stopped,
        );
        // Lungs flaps must not take down the bridge: reconnect until shutdown.
        let push = tokio::spawn(async move {
            loop {
                if let Err(error) = crate::container_ui_browser_push::run(door.clone()).await {
                    tracing::warn!(%error, "browser push receiver ended; retrying");
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
        let result = match self.listener {
            Some(listener) => {
                crate::tls_door::serve_upgradeable_tcp_with_shutdown(
                    listener,
                    self.tls,
                    self.app,
                    shutdown,
                )
                .await
            }
            None => {
                shutdown.await;
                Ok(())
            }
        };
        stop.send_replace(true);
        push.abort();
        let _ = push.await;
        result
    }
}

#[cfg(test)]
#[path = "container_ui_door_tests.rs"]
mod tests;
