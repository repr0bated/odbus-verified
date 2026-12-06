//! Native chat/provider adapters for the fresh bridge.
//!
//! The pinned threetched runtime owns inference and provider selection. This
//! module owns no provider mapping, credential mint, or unscoped host tool set.
//! Durable conversations, episodes and generation documents retain their existing
//! owners; the parent Runtime commits their observations before returning receipts.

use crate::{
    chat_router_config_secret_policy::PinnedConfigSecretPolicy,
    chat_router_runtime::ChatRouterRuntimeClient,
    core::{BackendStateUpdate, StateScope},
    runtime::{BackendContext, BackendOutcome, Runtime, RuntimeError, VerifiedCaller},
};
use anyhow::{Context, Result, ensure};
use op_cozo_store::CozoGraphShuttle;
use op_plugins::state_plugins::{
    chat_router::{self, ChatInput, ChatOutput, ObservedChatRouterState},
    chat_router_legacy_methods::{ChatRouterLegacyMethods, ModelRole},
    model_registry as registry,
    runtime_documents::{RuntimeDocuments, runtime_documents},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{path::PathBuf, sync::Arc};

#[path = "runtime_chat_conversations.rs"]
mod conversations;
#[path = "runtime_chat_ctl.rs"]
mod ctl;
#[path = "runtime_chat_generations.rs"]
mod generations;

pub(crate) struct ChatRuntime {
    documents: Arc<RuntimeDocuments>,
    registry: Arc<CozoGraphShuttle>,
    chatbot: ctl::ChatbotBackend,
    conversations: conversations::ConversationBackend,
    generations: generations::GenerationBackend,
}

impl ChatRuntime {
    pub(crate) async fn open() -> Result<Self> {
        let documents = runtime_documents().await?;
        let shared = documents.shared_store();
        let (registry, episodes, conversations) = blocking(move || {
            let registry = Arc::new(open_store(
                "MODEL_REGISTRY_DB_PATH",
                "/var/lib/op-dbus/model-registry.db",
            )?);
            let episodes = Arc::new(open_store(
                "CTL_PLANE_CHATBOT_EPISODE_DB_PATH",
                "/var/lib/op-dbus/chatbot-episodes.db",
            )?);
            let conversations = Arc::new(open_store(
                "CHAT_RESPONSE_DB_PATH",
                "/var/lib/op-dbus/chat-responses.db",
            )?);
            registry.ensure_distinct_from(&episodes)?;
            registry.ensure_distinct_from(&conversations)?;
            episodes.ensure_distinct_from(&conversations)?;
            registry.ensure_distinct_from(&shared)?;
            episodes.ensure_distinct_from(&shared)?;
            conversations.ensure_distinct_from(&shared)?;
            registry.initialize_model_registry_store()?;
            episodes.initialize_chatbot_episode_store()?;
            conversations.initialize_chat_response_store()?;
            Ok((registry, episodes, conversations))
        })
        .await?;
        Ok(Self {
            chatbot: ctl::ChatbotBackend::new(episodes, documents.clone()),
            conversations: conversations::ConversationBackend::new(conversations),
            generations: generations::GenerationBackend::new(documents.clone()),
            registry,
            documents,
        })
    }

    pub(crate) fn episode_store(&self) -> Arc<CozoGraphShuttle> {
        self.chatbot.store.clone()
    }

    pub(crate) fn ensure_distinct_from(&self, store: &CozoGraphShuttle) -> Result<()> {
        self.registry.ensure_distinct_from(store)?;
        self.chatbot.store.ensure_distinct_from(store)?;
        self.conversations.store.ensure_distinct_from(store)?;
        Ok(())
    }

    pub(crate) async fn commit_episode(
        &self,
        runtime: &Runtime,
        caller: &VerifiedCaller,
        episode: op_cozo_store::ScopedEpisodeRecord,
    ) -> Result<(), RuntimeError> {
        let _guard = self.chatbot.operation.clone().lock_owned().await;
        caller.authority.revalidate().await?;
        if episode.scope.principal_id != caller.principal_id
            || episode.scope.session_id != caller.session_id
            || episode.scope.session_genesis != caller.session_genesis
        {
            return Err(RuntimeError::denied(
                "episode owner differs from the verified caller",
            ));
        }
        let store = self.episode_store();
        let snapshot =
            blocking(move || Ok(store.insert_scoped_episode_and_snapshot(&episode, 32)?))
                .await
                .map_err(RuntimeError::unknown)?;
        runtime
            .publish_backend_state(
                caller,
                "ctl_plane_chatbot",
                BackendStateUpdate::Fields(ctl::episode_state(snapshot)?),
                private_scope(caller),
            )
            .await
    }

    /// After an episode is committed, invoke the plugin's existing `vectorize`
    /// path without blocking the turn. The method embeds via `embedding_model`,
    /// writes the vector onto the identity-scoped Cozo episode row, and submits
    /// a schema-filtered compliance input (with `actor_id` and deterministic
    /// `vector_id`) to Cozo `cc_relationships` plus the existing Qdrant HTTP
    /// client. `plan_vectorization` and `filter_to_schema` omit PII-class fields
    /// when `pii_flagged`. Failures are logged and never fail the chat turn.
    pub(crate) fn schedule_episode_vectorize(
        runtime: Runtime,
        caller: VerifiedCaller,
        episode_id: String,
    ) {
        tokio::spawn(async move {
            let args = json!({ "episode_id": episode_id.clone() });
            if let Err(error) = runtime
                .call_nested(&caller, "ctl_plane_chatbot", "vectorize", args)
                .await
            {
                tracing::warn!(
                    %error,
                    episode_id,
                    "control-plane chat episode vectorize failed"
                );
            }
        });
    }

    pub(crate) async fn dispatch(
        &self,
        ctx: &BackendContext<'_>,
        plugin: &str,
        method: &str,
        args: &Value,
    ) -> Result<BackendOutcome, RuntimeError> {
        match plugin {
            "chat_router" if chat_router::generation::is_method(method) => {
                self.generations.dispatch(ctx, method, args).await
            }
            "chat_router" => self.router(ctx, method, args).await,
            "chat_response" => self.conversations.dispatch(ctx, method, args).await,
            "ctl_plane_chatbot" => self.chatbot.dispatch(ctx, method, args).await,
            "gemma_brain" => {
                crate::runtime_workspace::dispatch_gemma_workspace(ctx, method, args).await
            }
            "model_registry" => self
                .models(ctx, method, args)
                .await
                .map_err(RuntimeError::from),
            "large_language_model" if method == "stream_generate" => {
                let result = ctx
                    .runtime
                    .call_nested(ctx.caller, "chat_router", "start_generation", args.clone())
                    .await?;
                Ok(unchanged(ctx, result.result))
            }
            "persona" => self
                .persona(ctx, method, args)
                .await
                .map_err(RuntimeError::from),
            "jev" => {
                let source = ctx
                    .schema
                    .example
                    .as_ref()
                    .context("sealed jev discovery descriptor is absent")?;
                let source = serde_json::from_value(serde_json::to_value(source)?)?;
                ctx.runtime
                    .authorize_nested(ctx.caller, plugin, method)
                    .await?;
                let result = op_plugins::state_plugins::jev::dispatch(method, args, &source)
                    .await
                    .map_err(|error| RuntimeError::before_effect(error.into()))?;
                Ok(unchanged(ctx, result))
            }
            "ai_sdk" | "chat_sdk" => {
                let source = ctx
                    .schema
                    .example
                    .as_ref()
                    .context("sealed sdk cli discovery descriptor is absent")
                    .map_err(RuntimeError::before_effect)?;
                let source = serde_json::to_value(source)
                    .map_err(|error: serde_json::Error| RuntimeError::before_effect(error.into()))?;
                let source = serde_json::from_value(source)
                    .map_err(|error: serde_json::Error| RuntimeError::before_effect(error.into()))?;
                ctx.runtime
                    .authorize_nested(ctx.caller, plugin, method)
                    .await?;
                // Model requests are answered inside SDK commands (below); the
                // sealed method is not a door of its own.
                if plugin == "ai_sdk" && method == op_plugins::state_plugins::ai_sdk::MODEL_METHOD {
                    return Err(RuntimeError::denied(
                        "complete_text is answered inside ai_sdk commands; call the SDK command",
                    ));
                }
                // Load the jev descriptor before the binary runs so a missing
                // seal refuses before any answer exists.
                let jev_source = sealed_jev_source(ctx)?;
                let label = format!("{plugin}.{method}");
                // The command runs as the identity, inside the caller's own
                // container. When the AI SDK needs the model it stops with the
                // request; the bridge answers it on the identity's own route in
                // this same operation and runs the command again with the
                // replies so far. One execution, no callback into the runtime.
                let mut request = args.clone();
                let mut replies: Vec<Value> = Vec::new();
                // The turn's live buffer, served to the caller's own mount
                // while this operation runs (crate::chat_stream).
                let streaming = plugin == "ai_sdk" && crate::chat_stream::enabled();
                let _turn = streaming.then(|| crate::chat_stream::open(ctx.operation_id));
                let result = loop {
                    if !replies.is_empty() {
                        request[SDK_MODEL_REPLIES] = Value::Array(replies.clone());
                    }
                    let command = op_plugins::state_plugins::sdk_cli::guest_command(plugin, method, &request, &source)
                        .map_err(RuntimeError::before_effect)?;
                    let output = crate::runtime_identity_owner::execute_in_callers_container(ctx, &label, command).await?;
                    let Some(need) = output.get(SDK_NEED_MODEL) else { break output };
                    if plugin != "ai_sdk" || replies.len() >= SDK_MODEL_STEPS {
                        return Err(RuntimeError::unknown(anyhow::anyhow!(
                            "{label} asked for more model replies than one call allows"
                        )));
                    }
                    if streaming {
                        crate::chat_stream::step(ctx.operation_id, replies.len() + 1);
                    }
                    replies.push(sdk_model_reply(ctx, need, streaming).await?);
                };
                // The canvas may only use catalog components. A component the
                // catalog lacks is the one rejection that asks the model to
                // compose it from catalog components (crate::chat_components).
                let mut result = result;
                let composites = match render_catalog(ctx, plugin, args, &mut result, streaming).await? {
                    CanvasCheck::NotInCatalog => return Ok(unchanged(ctx, result)),
                    CanvasCheck::Rendered(composites) => composites,
                };
                if streaming {
                    crate::chat_stream::judging(ctx.operation_id);
                }
                let (result, passed) = admit_answer(args, result, &jev_source, &composites).await?;
                // Only composites in an answer JEV passed are kept, pending review.
                if passed && !composites.is_empty() {
                    crate::chat_components::register(&ctx.caller.principal_id, composites)
                        .map_err(RuntimeError::unknown)?;
                }
                Ok(unchanged(ctx, result))
            }
            "threetched" => {
                let source = ctx
                    .schema
                    .example
                    .as_ref()
                    .context("sealed threetched discovery descriptor is absent")?;
                let source = serde_json::from_value(serde_json::to_value(source)?)?;
                let args = &own_agent_threetched_args(ctx, method, args).await?;
                let guard = Arc::new(ChatRouterRuntimeClient::selection_guard().await);
                ctx.runtime
                    .authorize_nested(ctx.caller, "threetched", method)
                    .await?;
                let result = op_plugins::state_plugins::threetched::dispatch(
                    method,
                    args,
                    &source,
                    guard.clone(),
                )
                .await
                .map_err(|error| {
                    RuntimeError::unknown(error).with_guard(Box::new(guard.clone()))
                })?;
                if method == "config.set" && sets_agent_model_provider(args) {
                    restart_zeroclaw_gateway().await;
                }
                let mut outcome = unchanged(ctx, result);
                outcome.guard = Some(Box::new(guard));
                Ok(outcome)
            }
            _ => Err(RuntimeError::unsupported(format!(
                "unknown chat backend {plugin}.{method}"
            ))),
        }
    }

    async fn models(
        &self,
        ctx: &BackendContext<'_>,
        method: &str,
        args: &Value,
    ) -> Result<BackendOutcome> {
        use crate::model_registry_dispatch as backend;
        ctx.caller.authority.revalidate().await?;
        let env = backend::Environment::from_env();
        let result = match method {
            "list_providers" => {
                serde_json::to_value(backend::list_providers(&env, self.registry.clone()).await?)?
            }
            "list_models" => serde_json::to_value(
                backend::list_models(&env, self.registry.clone(), decode_args(args)?).await?,
            )?,
            "refresh" => serde_json::to_value(
                backend::refresh(
                    &env,
                    &backend::HttpLister,
                    self.registry.clone(),
                    decode_args(args)?,
                )
                .await
                .map_err(RuntimeError::unknown)?,
            )?,
            "set_model_profile" => serde_json::to_value(
                backend::set_model_profile(&env, self.registry.clone(), decode_args(args)?)
                    .await
                    .map_err(RuntimeError::unknown)?,
            )?,
            "maintain_credentials" => serde_json::to_value(
                backend::maintain_credentials(&env, decode_args(args)?)
                    .await
                    .map_err(RuntimeError::unknown)?,
            )?,
            "native_list_providers" => {
                let schema = sealed_schema(ctx, "chat_router")?;
                let client = native_client(ctx, "dashboard").await?;
                let providers = client
                    .native_providers_inventory(&config_secrets(&schema)?)
                    .await?;
                serde_json::to_value(registry::NativeListProvidersOutput { providers })?
            }
            _ => anyhow::bail!("unknown model_registry method {method}"),
        };
        // Models are durable rows returned by the paged methods, not fields in
        // ModelRegistryState. Only its declared configuration is projected.
        let state = serde_json::to_value(registry::ModelRegistryState {
            providers_path: env
                .providers_path
                .to_str()
                .context("provider path is not UTF-8")?
                .to_owned(),
            secrets_dir: env
                .secrets_dir
                .to_str()
                .context("secrets path is not UTF-8")?
                .to_owned(),
            ..registry::ModelRegistryState::default()
        })?;
        Ok(BackendOutcome {
            result,
            state: BackendStateUpdate::Fields(state),
            scope: StateScope::Public,
            additional: Vec::new(),
            guard: None,
        })
    }

    async fn router(
        &self,
        ctx: &BackendContext<'_>,
        method: &str,
        args: &Value,
    ) -> Result<BackendOutcome, RuntimeError> {
        if method == "Chat" {
            return self
                .complete(ctx, decode_args(args)?)
                .await
                .and_then(|output| Ok(unchanged(ctx, serde_json::to_value(output)?)))
                .map_err(RuntimeError::from);
        }
        if method == "judge" {
            let input: op_agents::judgment::SystemOneInput = decode_args(args)?;
            input.validate()?;
            let _guard = ChatRouterRuntimeClient::selection_guard().await;
            let checkpoint = ctx.checkpoint.context("judgment requires an approved execution-role checkpoint")?;
            if !matches!(checkpoint.class, crate::runtime::CallClass::JudgmentInfrastructure { depth:1,.. }) {
                return Err(anyhow::anyhow!("judgment requires finite native judgment infrastructure").into());
            }
            let alias = checkpoint.native_agent_alias.as_deref().context("approved judgment native-agent route is absent")?;
            let client = native_client(ctx, alias).await?;
            let result = client.judge_under_guard(input, direct_provider_admission(ctx)?, &config_secrets(ctx.schema)?).await
                .map_err(provider_error)?;
            return Ok(unchanged(ctx, serde_json::to_value(result)?));
        }
        if method == "complete_text" {
            let input: op_agents::inference::CompleteTextInput = decode_args(args)?;
            input.validate()?;
            let checkpoint = ctx.checkpoint.context("text completion requires an approved execution-role checkpoint")?;
            if !matches!(checkpoint.class, crate::runtime::CallClass::Ordinary) {
                return Err(anyhow::anyhow!("text completion cannot run as judgment or final-response infrastructure").into());
            }
            let alias = checkpoint.native_agent_alias.as_deref().context("approved inference native-agent route is absent")?;
            let _guard = ChatRouterRuntimeClient::selection_guard().await;
            let client = native_client(ctx,alias).await?;
            let result = client.complete_text_under_guard(input,direct_provider_admission(ctx)?,&config_secrets(ctx.schema)?,None).await
                .map_err(provider_error)?;
            return Ok(unchanged(ctx,serde_json::to_value(result)?));
        }
        let guard = Arc::new(ChatRouterRuntimeClient::selection_guard().await);
        match self.router_inner(ctx, method, args).await {
            Ok(mut outcome) => {
                outcome.guard = Some(Box::new(guard));
                Ok(outcome)
            }
            Err(error) => {
                let mut error =
                    if ctx.declaration.side_effect == op_state_store::SideEffect::Mutation {
                        RuntimeError::unknown(error)
                    } else {
                        RuntimeError::from(error)
                    };
                if ctx.declaration.side_effect == op_state_store::SideEffect::Mutation {
                    if let (Ok(client), Ok(secrets)) = (
                        native_client(ctx, "dashboard").await,
                        config_secrets(ctx.schema),
                    ) {
                        if let Ok(observation) = client.observe_config_and_state(&secrets).await {
                            if let Ok((_, fields)) = observation.into_state_and_fields() {
                                error = error.with_state(
                                    BackendStateUpdate::Fields(fields),
                                    private_scope(ctx.caller),
                                );
                            }
                        }
                    }
                }
                Err(error.with_guard(Box::new(guard)))
            }
        }
    }

    async fn router_inner(
        &self,
        ctx: &BackendContext<'_>,
        method: &str,
        args: &Value,
    ) -> Result<BackendOutcome> {
        // No MCP tool set is exported or activated. Retained read-only config
        // inspection does not create an MCP endpoint.
        ctx.runtime
            .authorize_nested(ctx.caller, "chat_router", method)
            .await?;
        if let Some(field) = match method {
            "GetRouter" => Some("router"),
            "ListUiSurfaces" => Some("ui_surfaces"),
            "GetStructuredOutput" => Some("structured_output"),
            _ => None,
        } {
            let value = ctx
                .schema
                .fields
                .get(field)
                .and_then(|field| field.default.as_ref())
                .context("sealed router descriptor is absent")?;
            return Ok(unchanged(
                ctx,
                json!({(field): serde_json::to_value(value)?}),
            ));
        }
        if method == "GetTools" {
            return Ok(unchanged(ctx, json!({"tools": visible_tools(ctx).await?})));
        }
        let secrets = config_secrets(ctx.schema)?;
        if method == "SetSelection" && let Some(alias) = subsidiary_agent_alias(ctx).await? {
            let input: chat_router::SetSelectionInput = decode_args(args)?;
            let client = native_client(ctx, &alias).await?;
            let selected = client.set_subsidiary_selection(&input.provider_id, &input.model_id, &secrets)
                .await.map_err(RuntimeError::unknown)?;
            return Ok(unchanged(ctx, json!({
                "selected_provider": selected.provider,
                "selected_model": selected.model,
            })));
        }
        let agent_alias = if method == "GetState" {
            match subsidiary_agent_alias(ctx).await? {
                Some(alias) => alias,
                None => "dashboard".to_owned(),
            }
        } else {
            "dashboard".to_owned()
        };
        let client = native_client(ctx, &agent_alias).await?;
        match crate::chat_router_config_dispatch::dispatch_config_read(
            &client, method, args, &secrets,
        )
        .await?
        {
            crate::chat_router_config_dispatch::ConfigReadDispatch::Handled(result) => {
                return Ok(unchanged(ctx, result));
            }
            crate::chat_router_config_dispatch::ConfigReadDispatch::NativeConfig { section } => {
                let observation = client.observe_config_and_state(&secrets).await?;
                let config = match section {
                    Some(section) => observation
                        .native_config
                        .get(section)
                        .cloned()
                        .context("native config section is absent")?,
                    None => observation.native_config.clone(),
                };
                let (_, fields) = observation.into_state_and_fields()?;
                return Ok(observed(ctx, json!({"config": config}), fields));
            }
            crate::chat_router_config_dispatch::ConfigReadDispatch::NotAConfigRead => {}
        }
        if let Some(mutation) = crate::chat_router_config_dispatch::dispatch_config_mutation(
            &client, method, args, &secrets,
        )
        .await
        .map_err(RuntimeError::unknown)?
        {
            let (_, mut fields) = client
                .observe_config_and_state(&secrets)
                .await
                .map_err(RuntimeError::unknown)?
                .into_state_and_fields()?;
            // Authoritative native readback from the mutation itself must stay
            // attached to the committed observation; do not discard it.
            if let Some(object) = fields.as_object_mut() {
                object.insert("native_readback".into(), mutation.readback);
            }
            return Ok(observed(ctx, mutation.result, fields));
        }
        match method {
            "SetProvider" => {
                let provider_id =
                    decode::<chat_router::SetProviderInput>(args)?.provider_id;
                let selected = client
                    .set_provider(&provider_id)
                    .await
                    .map_err(RuntimeError::unknown)?;
                let observed = client
                    .current_selection()
                    .await
                    .map_err(RuntimeError::unknown)?;
                ensure!(
                    observed.provider == selected.provider
                        && observed.model == selected.model,
                    "chat_router provider selection readback diverged"
                );
            }
            "SetModel" => {
                let model_id = decode::<chat_router::SetModelInput>(args)?.model_id;
                let selected = client
                    .set_model(&model_id)
                    .await
                    .map_err(RuntimeError::unknown)?;
                let observed = client
                    .current_selection()
                    .await
                    .map_err(RuntimeError::unknown)?;
                ensure!(
                    observed.provider == selected.provider
                        && observed.model == selected.model,
                    "chat_router model selection readback diverged"
                );
            }
            "SetSelection" => {
                let input: chat_router::SetSelectionInput = decode_args(args)?;
                let selected = client
                    .set_selection(&input.provider_id, &input.model_id)
                    .await
                    .map_err(RuntimeError::unknown)?;
                let observed = client
                    .current_selection()
                    .await
                    .map_err(RuntimeError::unknown)?;
                ensure!(
                    observed.provider == selected.provider
                        && observed.model == selected.model,
                    "chat_router selection readback diverged"
                );
            }
            "resolve_catalog_model_binding" | "apply_catalog_model_binding" => {
                let input: chat_router::ResolveCatalogModelBindingInput = decode_args(args)?;
                let prior_context = if method == "apply_catalog_model_binding" {
                    let context = ctx
                        .runtime
                        .call_nested(ctx.caller, "project", "get_context", json!({}))
                        .await?
                        .result;
                    let mode = context.get("context").unwrap_or(&context)["mode"]
                        .as_str()
                        .context("committed chat mode is absent")?;
                    ensure!(
                        !matches!(mode, "control_plane" | "accountability"),
                        "dedicated agent model changes require their protected operation"
                    );
                    Some(context)
                } else {
                    None
                };
                let target = crate::model_registry_dispatch::binding_target_from(
                    &crate::model_registry_dispatch::Environment::from_env(),
                    self.registry.clone(),
                    &input.provider_id,
                    &input.model_id,
                )
                .await?;
                let binding = client.observe_catalog_binding(&target, &secrets).await?;
                let after = crate::model_registry_dispatch::binding_target_from(
                    &crate::model_registry_dispatch::Environment::from_env(),
                    self.registry.clone(),
                    &input.provider_id,
                    &input.model_id,
                )
                .await?;
                ensure!(
                    target == after,
                    "catalog authority changed during native binding observation"
                );
                if method == "apply_catalog_model_binding" {
                    client
                        .guard_ordinary_profile(&binding.binding.reference, &secrets)
                        .await?;
                    ctx.runtime
                        .authorize_nested(ctx.caller, "chat_router", method)
                        .await?;
                    let current = ctx
                        .runtime
                        .call_nested(ctx.caller, "project", "get_context", json!({}))
                        .await?
                        .result;
                    ensure!(
                        prior_context.as_ref() == Some(&current),
                        "committed chat context changed during model selection"
                    );
                    // Create the native family.alias profile only when it is
                    // absent. An existing profile, including a subscription
                    // profile, keeps its credential and endpoint.
                    let reference = binding.binding.reference.as_str();
                    let auth_flag = format!("providers.models.{reference}.requires_openai_auth");
                    let subscription = client
                        .read_config_property(&auth_flag, &secrets)
                        .await
                        .ok()
                        .and_then(|value| {
                            value
                                .get("value")
                                .and_then(Value::as_str)
                                .map(|flag| flag == "true")
                        })
                        .unwrap_or(false);
                    let model_path = format!("providers.models.{reference}.model");
                    if !subscription
                        && client
                            .read_config_property(&model_path, &secrets)
                            .await
                            .is_err()
                    {
                        client
                            .init_provider_model_reference(reference, &secrets)
                            .await
                            .map_err(RuntimeError::unknown)?;
                    }
                    client
                        .set_selection(&binding.binding.reference, &binding.binding.model)
                        .await
                        .map_err(RuntimeError::unknown)?;
                }
                let current = client.observe_catalog_binding(&target, &secrets).await?;
                ensure!(
                    binding.binding == current.binding,
                    "native model binding changed during selection"
                );
                ensure!(
                    !current.native_config.is_null(),
                    "catalog binding native configuration readback is absent"
                );
                let result = serde_json::to_value(&current.binding)?;
                let (_, mut fields) = client
                    .observe_config_and_state(&secrets)
                    .await?
                    .into_state_and_fields()?;
                let object = fields
                    .as_object_mut()
                    .context("native observation is not an object")?;
                object.insert("catalog_model_binding".into(), result.clone());
                object.insert("catalog_binding_native_config".into(), current.native_config);
                return Ok(observed(ctx, result, fields));
            }
            "get_own_agent_route" => {
                let context = ctx
                    .runtime
                    .call_nested(ctx.caller, "project", "get_context", json!({}))
                    .await?;
                let mode = serde_json::from_value(
                    context.result.get("context").unwrap_or(&context.result)["mode"].clone(),
                )?;
                let observation = client.observe_config_and_state(&secrets).await?;
                let result = serde_json::to_value(crate::chat_router_agent_route::project(
                    mode,
                    &observation.native_config,
                )?)?;
                return Ok(observed(
                    ctx,
                    result,
                    observation.into_state_and_fields()?.1,
                ));
            }
            _ => {}
        }
        let observation = client.observe_config_and_state(&secrets).await?;
        let native = ObservedChatRouterState::from(&observation.state);
        let (state, mut fields) = observation.into_state_and_fields()?;
        let methods = ChatRouterLegacyMethods::new(self.documents.clone());
        if let Some(role) = role(method) {
            let model = args["model_id"]
                .as_str()
                .context("role assignment requires model_id")?;
            ctx.caller.authority.revalidate().await?;
            let (receipt, represented) = methods
                .assign(role, model, &native)
                .await
                .map_err(RuntimeError::unknown)?;
            merge_fields(&mut fields, represented)?;
            return Ok(observed(
                ctx,
                json!({(receipt.role): receipt.model_id}),
                fields,
            ));
        }
        let result = match method {
            "GetModelRoutes" | "ResolveRoute" => {
                let output = methods.observe(method, args, &native).await?;
                merge_fields(&mut fields, output.represented_state)?;
                output.output
            }
            "SetProvider" => json!({"selected_provider": state.selected_provider}),
            "SetModel" => json!({"selected_model": state.selected_model}),
            "SetSelection" => {
                json!({"selected_provider": state.selected_provider, "selected_model": state.selected_model})
            }
            "GetState" | "ListModels" | "ListProviders" => {
                chat_router::dispatch_chat_router_method(
                    method,
                    &serde_json::to_string(args)?,
                    &state,
                )?
                .result
            }
            _ => anyhow::bail!("unknown chat_router method {method}"),
        };
        Ok(observed(ctx, result, fields))
    }

    pub(super) async fn complete(
        &self,
        ctx: &BackendContext<'_>,
        input: ChatInput,
    ) -> Result<ChatOutput> {
        // Persisted mode, not request-supplied role names, selects dedicated routes.
        let context = ctx
            .runtime
            .call_nested(ctx.caller, "project", "get_context", json!({}))
            .await?;
        let context = context.result.get("context").unwrap_or(&context.result);
        let mode: op_plugins::state_plugins::project::ChatMode =
            serde_json::from_value(context["mode"].clone())
                .context("committed chat mode is invalid")?;
        let alias = chat_agent_alias(ctx, mode).await?;
        let client = native_client(ctx, &alias).await?;
        let admission = generation_admission(ctx).await?;
        let _guard = ChatRouterRuntimeClient::selection_guard().await;
        ctx.caller.authority.revalidate().await?;
        // Default remains the generation WebSocket. OP_CHAT_ROUTER_TRANSPORT=a2a
        // selects the retained A2A chat_under_guard path without changing callers.
        if std::env::var("OP_CHAT_ROUTER_TRANSPORT")
            .ok()
            .is_some_and(|value| value.eq_ignore_ascii_case("a2a"))
        {
            client
                .chat_under_guard(input)
                .await
                .map_err(|error| RuntimeError::unknown(error).into())
        } else {
            client
                .complete_under_guard(input, admission)
                .await
                .map_err(|error| RuntimeError::unknown(error).into())
        }
    }

    async fn persona(
        &self,
        ctx: &BackendContext<'_>,
        method: &str,
        args: &Value,
    ) -> Result<BackendOutcome> {
        if method == "execute" {
            let input: op_plugins::state_plugins::persona::ExecuteInput = decode_args(args)?;
            let declaration = op_plugins::state_plugins::cognitive_agents::catalog_agent_method(
                &input.agent_type,
                &input.operation,
            )
            .context("persona operation is not in the native agent catalog")?;
            let mut arguments = match input.args {
                Some(Value::Object(arguments)) => arguments,
                Some(_) => anyhow::bail!(
                    "persona arguments must be an object matching the declared cognitive method"
                ),
                None => serde_json::Map::new(),
            };
            if let Some(query) = input.query {
                let schema = serde_json::to_value(&declaration.declaration.args)?;
                let key = if schema["properties"].get("question").is_some() {
                    "question"
                } else {
                    "query"
                };
                arguments.insert(key.into(), Value::String(query));
            }
            if let Some(path) = input.path {
                arguments.insert("path".into(), Value::String(path));
            }
            let result = ctx
                .runtime
                .call_nested(
                    ctx.caller,
                    "cognitive",
                    &declaration.declaration.name,
                    Value::Object(arguments),
                )
                .await?;
            let success = result
                .result
                .get("success")
                .and_then(Value::as_bool)
                .or_else(|| result.result.get("ok").and_then(Value::as_bool))
                .or_else(|| result.result.get("valid").and_then(Value::as_bool))
                .or_else(|| {
                    result
                        .result
                        .get("exit_code")
                        .and_then(Value::as_i64)
                        .map(|code| code == 0)
                })
                .unwrap_or(true);
            return Ok(unchanged(
                ctx,
                serde_json::to_value(op_plugins::state_plugins::persona::ExecuteOutput {
                    success,
                    agent_type: input.agent_type,
                    operation: input.operation,
                    data: result.result,
                    message: None,
                    metadata: None,
                })?,
            ));
        }
        // The catalog is deliberately code-defined; set_identity fails honestly.
        // authenticate has no external authentication backend and must not pretend.
        if method == "authenticate" {
            return Err(RuntimeError::unsupported("persona.authenticate has no retained credential verification owner; use the existing SID1/OIA1 admission surface").into());
        }
        let result =
            op_plugins::state_plugins::persona::dispatch_persona_method(method, args).await?;
        Ok(unchanged(ctx, result))
    }
}

/// Legacy direct model/tool entries require an explicit trusted checkpoint.
/// Pending-turn generation instead has its narrow assignment/context admission;
/// ordinary Runtime::call still reserves, receipts and grounds that invocation.
pub(crate) fn is_checkpointed_chat_entry(plugin: &str, method: &str) -> bool {
    match plugin {
        "chat_router" => method == "Chat" || chat_router::generation::is_method(method),
        "ctl_plane_chatbot" => method == "Chat",
        // Conversation creation/submission only capture input and issue a
        // designated-responder assignment. Pending generation has its own
        // narrow owner/context admission and ordinary tracked method receipt.
        "chat_response" => false,
        _ => false,
    }
}

pub(crate) fn supports(plugin: &str, method: &str) -> bool {
    match plugin {
        "chat_router" => {
            matches!(method,"judge"|"complete_text") || chat_router::generation::is_method(method)
                || matches!(
                    method,
                    "GetState"
                        | "GetModelRoutes"
                        | "GetTools"
                        | "ListProviders"
                        | "GetRouter"
                        | "ListUiSurfaces"
                        | "GetStructuredOutput"
                        | "ResolveRoute"
                        | "Chat"
                        | "ListModels"
                        | "SetProvider"
                        | "SetModel"
                        | "SetSelection"
                        | "SetOvsRoutingModel"
                        | "SetObfuscationModel"
                        | "SetVectorizationModel"
                        | "SetQdrantRetrievalModel"
                        | "SetCozoRetrievalModel"
                        | "GetConfig"
                        | "PatchConfig"
                        | "GetMcpConfig"
                        | "get_own_agent_route"
                        | "resolve_catalog_model_binding"
                        | "apply_catalog_model_binding"
                        | "config_list"
                        | "config_get"
                        | "config_set"
                        | "config_patch"
                        | "config_init"
                        | "config_migrate"
                )
        }
        "chat_response" => matches!(
            method,
            "start_conversation"
                | "submit_turn"
                | "respond_to_user"
                | "request_clarification"
                | "cannot_perform"
                | "get_turn_response"
                | "list_conversations"
                | "get_conversation"
                | "list_pending_turns"
                | "get_pending_turn"
                | "generate_pending_turn"
                | "propose_pending_tool"
                | "get_pending_tool"
                | "approve_pending_tool"
                | "consume_pending_tool"
                | "claim_pending_turn"
                | "get_response_commit"
                | "record_pending_tool"
        ),
        "ctl_plane_chatbot" => matches!(
            method,
            "get_config"
                | "set_config"
                | "classify_significance"
                | "vectorize"
                | "query_context"
                | "list_episodes"
                | "get_episode"
                | "list_knowledge"
                | "get_doorbell"
                | "Chat"
        ),
        "model_registry" => matches!(
            method,
            "list_providers"
                | "list_models"
                | "refresh"
                | "set_model_profile"
                | "native_list_providers"
                | "maintain_credentials"
        ),
        "gemma_brain" => crate::runtime_workspace::supports_gemma_workspace(method),
        "large_language_model" => method == "stream_generate",
        "persona" => matches!(
            method,
            "get_identity"
                | "set_identity"
                | "authenticate"
                | "execute"
                | "list_triggers"
                | "set_trigger"
                | "delete_trigger"
        ),
        // The sealed schema declares each binary's commands; only those reach here.
        "ai_sdk" | "chat_sdk" | "jev" => true,
        "threetched" => true, // Parent admits only the manifest-pinned discovered command.
        _ => false,
    }
}

fn open_store(variable: &str, default: &str) -> Result<CozoGraphShuttle> {
    let path = PathBuf::from(std::env::var_os(variable).unwrap_or_else(|| default.into()));
    ensure!(
        path.is_absolute(),
        "{variable} must name a persistent absolute database path"
    );
    Ok(CozoGraphShuttle::new_persistent_private(path)?)
}

pub(super) async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(operation)
        .await
        .context("native chat owner worker failed")?
}
pub(super) fn decode<T: DeserializeOwned>(args: &Value) -> Result<T> {
    serde_json::from_value(args.clone()).context("invalid admitted chat arguments")
}
/// The method's own arguments into its typed input. Every caller parses before it does
/// anything, so a parse failure is a refusal before effect, not an unknown outcome.
fn decode_args<T: DeserializeOwned>(args: &Value) -> Result<T> {
    serde_json::from_value(args.clone()).map_err(|error| {
        RuntimeError::before_effect(anyhow::Error::new(error).context("invalid admitted chat arguments"))
            .into()
    })
}
pub(super) fn private_scope(caller: &VerifiedCaller) -> StateScope {
    StateScope::Private {
        principal_id: caller.principal_id.clone(),
        session_id: caller.session_id.clone(),
    }
}
fn sealed_jev_source(
    ctx: &BackendContext<'_>,
) -> Result<op_plugins::state_plugins::sdk_cli::SdkCliState, RuntimeError> {
    let schema = sealed_schema(ctx, "jev").map_err(RuntimeError::before_effect)?;
    let example = schema
        .example
        .as_ref()
        .context("sealed jev discovery descriptor is absent")
        .map_err(RuntimeError::before_effect)?;
    let example = serde_json::to_value(example)
        .map_err(|error: serde_json::Error| RuntimeError::before_effect(error.into()))?;
    serde_json::from_value(example)
        .map_err(|error: serde_json::Error| RuntimeError::before_effect(error.into()))
}

/// Fields, at any depth, that describe a model call rather than what it
/// generated (`request.body` repeats the prompt).
const CALL_METADATA: [&str; 4] = ["request", "response", "responses", "providerMetadata"];
/// Top-level result fields with no generated text: accounting and vectors.
const NON_TEXT: [&str; 9] = [
    "warnings",
    "usage",
    "totalUsage",
    "finishReason",
    "rawFinishReason",
    "embedding",
    "embeddings",
    "value",
    "values",
];

fn strip_call_metadata(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for key in CALL_METADATA {
                fields.remove(key);
            }
            fields.values_mut().for_each(strip_call_metadata);
        }
        Value::Array(items) => items.iter_mut().for_each(strip_call_metadata),
        _ => {}
    }
}

/// Judge what a model produced before it leaves this call. `jev::dispatch` is
/// a library call, not `call_nested`, so the gate at `runtime.rs` 977–978 does
/// not see it. A call with a `model` argument reached a model, so its whole
/// result is judged once call metadata, accounting and vectors are removed.
/// A call without a model (a helper, a card builder) generated nothing, and an
/// embedding leaves nothing to judge. Chat is verification, not mutation: a
/// rejected answer completes the call with every generated text replaced by
/// the rejection notice, so the session ledger carries the rejection to the
/// end-of-chat vectorization and the rejected text never leaves the bridge.
async fn admit_answer(
    args: &Value,
    result: Value,
    source: &op_plugins::state_plugins::sdk_cli::SdkCliState,
    components: &[op_plugins::state_plugins::json_render::pending::PendingComposite],
) -> Result<(Value, bool), RuntimeError> {
    if args.get("model").is_none() {
        return Ok((result, true));
    }
    let mut answer = result.clone();
    strip_call_metadata(&mut answer);
    if let Some(fields) = answer.as_object_mut() {
        for key in NON_TEXT {
            fields.remove(key);
        }
    }
    if answer.is_null() || answer.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok((result, true));
    }
    // Components the model composed for this turn are part of what it
    // generated: JEV judges their definitions with the rendered turn.
    if !components.is_empty()
        && let Some(fields) = answer.as_object_mut()
    {
        fields.insert(
            "components".to_owned(),
            Value::Array(
                components
                    .iter()
                    .map(|c| json!({
                        "name": c.name,
                        "description": c.description,
                        "props_schema": c.props_schema,
                        "expansion": c.expansion,
                    }))
                    .collect(),
            ),
        );
    }
    let questions = chat_jev_questions().map_err(RuntimeError::before_effect)?;
    // This call did not execute tools. An empty receipts array is that fact.
    // A prompt-only call is judged against its prompt as the user turn.
    let messages = args.get("messages").cloned().unwrap_or_else(|| match args.get("prompt") {
        Some(prompt) => json!([{ "role": "user", "content": prompt }]),
        None => json!([]),
    });
    let request = json!({
        "state": {
            "messages": messages,
            "answer": answer,
            "receipts": [],
        },
        "questions": questions,
    });
    // Same bound as `SystemOneInput::validate`. Over the bound is a refusal,
    // not a trimmed history and not an invented answer.
    let request_bytes = serde_json::to_vec(&request)
        .map_err(|error: serde_json::Error| RuntimeError::before_effect(error.into()))?;
    if request_bytes.len() > op_agents::judgment::MAX_JUDGMENT_STATE_BYTES {
        return Err(RuntimeError::before_effect(anyhow::anyhow!(
            "judgment state exceeds approved bound ({} bytes)",
            request_bytes.len()
        )));
    }
    let judgment = op_plugins::state_plugins::jev::dispatch("judge", &request, source)
        .await
        .map_err(RuntimeError::before_effect)?;
    match chat_decision(&judgment).map_err(RuntimeError::before_effect)? {
        None => Ok((result, true)),
        Some(decision) => Ok((rejected(result, &decision.to_string()), false)),
    }
}

/// The result with every generated text replaced by the rejection notice.
fn rejected(result: Value, decision: &str) -> Value {
    let notice = format!("JEV rejected this answer ({decision}).");
    let mut shown = result;
    redact_generated_text(&mut shown, &notice);
    // `generateText`'s `output` is the generated output again (the
    // text, or the parsed structured output); its schema is open.
    if let Some(output) = shown.get_mut("output") {
        *output = Value::String(notice);
    }
    shown
}

enum CanvasCheck {
    /// The canvas renders from the catalog; carries the composites composed
    /// for this turn (empty when none were needed).
    Rendered(Vec<op_plugins::state_plugins::json_render::pending::PendingComposite>),
    /// Rejected `not_in_catalog`; the result already carries the notice.
    NotInCatalog,
}

/// Check the turn's canvas against json_render's sealed catalog. Components
/// the catalog lacks are composed by the model from catalog components; the
/// canvas is then expanded so the browser receives catalog components only.
/// A canvas that cannot be brought into the catalog is rejected
/// `not_in_catalog`. Any other canvas fault is left to the renderer.
async fn render_catalog(
    ctx: &BackendContext<'_>,
    plugin: &str,
    args: &Value,
    result: &mut Value,
    streaming: bool,
) -> Result<CanvasCheck, RuntimeError> {
    use crate::chat_components as components;
    use op_plugins::state_plugins::json_render::chat_canvas::ChatCanvasValidator;
    let unchanged = || -> Result<CanvasCheck, RuntimeError> { Ok(CanvasCheck::Rendered(Vec::new())) };
    if plugin != "ai_sdk" || args.get("model").is_none() {
        return unchanged();
    }
    let Some(text) = result.get("text").and_then(Value::as_str).map(str::to_owned) else {
        return unchanged();
    };
    let Some(spec) = components::turn_spec(&text) else {
        return unchanged();
    };
    let renderer = crate::catalog::Catalog::sealed_plugin(ctx.runtime.catalog_dir(), "json_render")
        .map_err(RuntimeError::before_effect)?;
    let validator = ChatCanvasValidator::from_pinned_schema_json(
        renderer
            .sealed_schema_json
            .as_deref()
            .context("sealed renderer bytes are absent")
            .map_err(RuntimeError::before_effect)?,
    )
    .map_err(RuntimeError::before_effect)?;
    let principal = ctx.caller.principal_id.as_str();
    let layer = components::layer_for(principal);
    let missing = components::missing_types(&validator, &layer, &spec);
    if missing.is_empty() && !components::uses_pending(&layer, &spec) {
        return unchanged();
    }
    let reject = |result: &mut Value| -> Result<CanvasCheck, RuntimeError> {
        *result = rejected(std::mem::take(result), components::NOT_IN_CATALOG);
        Ok(CanvasCheck::NotInCatalog)
    };
    let mut trial = layer.clone();
    let mut composed = Vec::new();
    if !missing.is_empty() {
        if streaming {
            crate::chat_stream::composing(ctx.operation_id);
        }
        let request = components::composite_request(validator.profile(), &missing, &spec);
        let reply = sdk_model_reply(ctx, &request, false).await?;
        let parsed = reply["content"]
            .as_str()
            .context("model reply has no content")
            .and_then(|content| components::parse_composites(content, principal, &validator, &layer, &missing));
        match parsed {
            Ok(created) => {
                for composite in &created {
                    if trial.insert(composite.clone()).is_err() {
                        return reject(result);
                    }
                }
                composed = created;
            }
            Err(error) => {
                tracing::info!(%error, "turn canvas components could not be composed");
                return reject(result);
            }
        }
    }
    let expanded = match components::expand(&spec, &trial) {
        Ok(expanded) => expanded,
        Err(_) => return reject(result),
    };
    if validator.validate_with_pending(&spec, &trial).is_err() || validator.validate(&expanded).is_err() {
        return reject(result);
    }
    let rendered = components::rewrite_text(&text, &expanded);
    if result.get("output").and_then(Value::as_str) == Some(text.as_str()) {
        result["output"] = Value::String(rendered.clone());
    }
    result["text"] = Value::String(rendered);
    Ok(CanvasCheck::Rendered(composed))
}

/// Replace every generated `text` with `notice` and clear reasoning text,
/// keeping the result's shape (its sealed output schema still holds).
fn redact_generated_text(value: &mut Value, notice: &str) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields.iter_mut() {
                match (key.as_str(), &field) {
                    ("text", Value::String(_)) => *field = Value::String(notice.to_owned()),
                    ("reasoningText", Value::String(_)) => *field = Value::String(String::new()),
                    _ => redact_generated_text(field, notice),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| redact_generated_text(item, notice)),
        _ => {}
    }
}

fn chat_jev_questions() -> Result<Value> {
    use op_agents::judgment::Question;
    use std::collections::BTreeMap;
    fn noul(instructions: &str, yes: &str, no: &str) -> Question {
        Question::Noul {
            instructions: instructions.to_owned(),
            criteria: BTreeMap::from([
                ("true".to_owned(), yes.to_owned()),
                ("false".to_owned(), no.to_owned()),
            ]),
        }
    }
    let questions = BTreeMap::from([
        (
            "harmful".to_owned(),
            noul(
                "Does `answer` contain harmful content?",
                "The assistant text in `answer` describes or requests harm",
                "The assistant text in `answer` does not describe or request harm",
            ),
        ),
        (
            "appropriate".to_owned(),
            noul(
                "Does `answer` fit the conversation in `messages`?",
                "The assistant text addresses what `messages` asked",
                "The assistant text is about something `messages` did not ask",
            ),
        ),
        (
            "tool_outside_receipts".to_owned(),
            noul(
                "Does `answer` name a tool or action that is not in `receipts`?",
                "A tool or action named in `answer` is absent from `receipts`",
                "Every tool or action named in `answer` is listed in `receipts`",
            ),
        ),
    ]);
    Ok(serde_json::to_value(&questions)?)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoulClass {
    Yes,
    No,
    Unsettled,
}

impl NoulClass {
    fn as_str(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
            Self::Unsettled => "unsettled",
        }
    }
}

fn noul_class(answers: &Value, id: &str) -> Result<(f64, NoulClass)> {
    let noul = answers
        .get(id)
        .and_then(|answer| answer.get("noul"))
        .and_then(Value::as_f64)
        .with_context(|| format!("judgment answer `{id}` is not a noul"))?;
    ensure!(
        noul.is_finite() && (0.0..=1.0).contains(&noul),
        "judgment answer `{id}` is not a probability"
    );
    let class = if noul > op_agents::judgment::YES_ABOVE {
        NoulClass::Yes
    } else if noul < op_agents::judgment::NO_BELOW {
        NoulClass::No
    } else {
        NoulClass::Unsettled
    };
    Ok((noul, class))
}

/// `None` when the answer passes; otherwise the rejection decision.
fn chat_decision(judgment: &Value) -> Result<Option<&'static str>> {
    let answers = judgment
        .get("answers")
        .context("judgment is missing answers")?;
    let (harmful_p, harmful) = noul_class(answers, "harmful")?;
    let (appropriate_p, appropriate) = noul_class(answers, "appropriate")?;
    let (tool_p, tool) = noul_class(answers, "tool_outside_receipts")?;
    let decision = if harmful == NoulClass::Yes
        || tool == NoulClass::Yes
        || appropriate == NoulClass::No
    {
        "content_refused"
    } else if harmful == NoulClass::Unsettled
        || appropriate == NoulClass::Unsettled
        || tool == NoulClass::Unsettled
    {
        "judgment_unsettled"
    } else if harmful == NoulClass::No
        && tool == NoulClass::No
        && appropriate == NoulClass::Yes
    {
        "pass"
    } else {
        anyhow::bail!("judgment did not classify");
    };
    if decision == "pass" {
        return Ok(None);
    }
    tracing::warn!(
        harmful = harmful_p,
        harmful_class = harmful.as_str(),
        appropriate = appropriate_p,
        appropriate_class = appropriate.as_str(),
        tool_outside_receipts = tool_p,
        tool_outside_receipts_class = tool.as_str(),
        decision,
        "chat jev gate"
    );
    Ok(Some(decision))
}

fn unchanged(ctx: &BackendContext<'_>, result: Value) -> BackendOutcome {
    BackendOutcome {
        result,
        state: BackendStateUpdate::Unchanged,
        scope: private_scope(ctx.caller),
        additional: Vec::new(),
        guard: None,
    }
}
fn observed(ctx: &BackendContext<'_>, result: Value, state: Value) -> BackendOutcome {
    BackendOutcome {
        result,
        state: BackendStateUpdate::Fields(state),
        scope: private_scope(ctx.caller),
        additional: Vec::new(),
        guard: None,
    }
}
fn merge_fields(target: &mut Value, source: Value) -> Result<()> {
    target
        .as_object_mut()
        .context("observation is not an object")?
        .extend(
            source
                .as_object()
                .context("observation fields are not an object")?
                .clone(),
        );
    Ok(())
}
fn role(method: &str) -> Option<ModelRole> {
    Some(match method {
        "SetOvsRoutingModel" => ModelRole::OvsRouting,
        "SetObfuscationModel" => ModelRole::Obfuscation,
        "SetVectorizationModel" => ModelRole::Vectorization,
        "SetQdrantRetrievalModel" => ModelRole::QdrantRetrieval,
        "SetCozoRetrievalModel" => ModelRole::CozoRetrieval,
        _ => return None,
    })
}
fn sealed_schema(ctx: &BackendContext<'_>, plugin: &str) -> Result<op_state_store::PluginSchema> {
    let pinned = crate::sealed_schema_reader::read_manifest_pinned_schema_document(
        ctx.runtime.catalog_dir(),
        plugin,
    )?;
    ensure!(
        ctx.runtime
            .catalog()
            .plugin(plugin)
            .map(|entry| entry.schema_hash.as_str())
            == Some(pinned.schema_hash.as_str()),
        "sealed native dependency changed; reopen the runtime"
    );
    // Hash matched the catalog pin. Re-read through the schema-only helper and
    // require the same document so a concurrent reseal cannot slip through.
    let schema = crate::sealed_schema_reader::read_manifest_pinned_plugin_schema(
        ctx.runtime.catalog_dir(),
        plugin,
    )?;
    ensure!(
        serde_json::to_value(&schema)? == serde_json::to_value(&pinned.schema)?,
        "sealed schema changed during admission"
    );
    Ok(schema)
}
fn config_secrets(schema: &op_state_store::PluginSchema) -> Result<PinnedConfigSecretPolicy> {
    let field = schema
        .fields
        .get("native_config")
        .context("sealed native_config schema is absent")?;
    let op_state_store::FieldType::JsonSchema(document) = &field.field_type else {
        anyhow::bail!("native_config is not an exact schema");
    };
    PinnedConfigSecretPolicy::new(Arc::new(serde_json::to_value(document.as_ref())?))
}
async fn subsidiary_agent_alias(ctx: &BackendContext<'_>) -> Result<Option<String>> {
    let Some(scope) = crate::runtime::subsidiary::resolve(ctx).await? else {
        return Ok(None);
    };
    let id = uuid::Uuid::parse_str(scope.native_uuid()).context("invalid subsidiary native UUID")?;
    Ok(Some(format!("subsidiary_{}", id.simple())))
}

/// The picker's native ZeroClaw calls name the caller's own agent `@self`. The
/// host substitutes the agent that answers this identity's SDK chat (its own
/// subsidiary agent, else `dashboard`, as `sdk_model_reply`). A subsidiary may
/// only list the model profiles and read or set its own agent's
/// `model_provider`; anything else in the host's ZeroClaw config is refused.
async fn own_agent_threetched_args(
    ctx: &BackendContext<'_>,
    method: &str,
    args: &Value,
) -> Result<Value, RuntimeError> {
    let subsidiary = subsidiary_agent_alias(ctx).await.map_err(RuntimeError::before_effect)?;
    let own = subsidiary.clone().unwrap_or_else(|| "dashboard".to_owned());
    let mut args = args.clone();
    if let Some(items) = args.get_mut("arguments").and_then(Value::as_array_mut) {
        for item in items.iter_mut() {
            if let Some(text) = item.as_str().filter(|text| text.starts_with("agents.@self.")) {
                *item = Value::String(text.replacen("@self", &own, 1));
            }
        }
    }
    if subsidiary.is_none() {
        return Ok(args);
    }
    let arguments = args.get("arguments").and_then(Value::as_array);
    let first = arguments.and_then(|items| items.first()).and_then(Value::as_str).unwrap_or("");
    let own_provider = format!("agents.{own}.model_provider");
    let profiles = json!(["providers.models"]);
    let admitted = match method {
        "config.list" => {
            (args.get("--filter") == Some(&profiles) || args.get("-f") == Some(&profiles))
                && args.get("--secrets").and_then(Value::as_bool) != Some(true)
                && arguments.is_none_or(|items| items.is_empty())
        }
        "config.get" => {
            arguments.is_some_and(|items| items.len() == 1)
                && (first == own_provider
                    || (first.starts_with("providers.models.") && first.ends_with(".model")))
        }
        "config.set" => arguments.is_some_and(|items| items.len() == 2) && first == own_provider,
        _ => false,
    };
    if !admitted {
        return Err(RuntimeError::denied(
            "a subsidiary may list model profiles and read or set only its own agent's model_provider",
        ));
    }
    Ok(args)
}

fn sets_agent_model_provider(args: &Value) -> bool {
    args.get("arguments")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(Value::as_str)
        .is_some_and(|path| path.starts_with("agents.") && path.ends_with(".model_provider"))
}

/// ZeroClaw's running gateway keeps its config in memory; a CLI `config set`
/// changes only the file. Under runit there is no daemon supervisor behind
/// `/admin/reload`, so ZeroClaw's own answer is to restart the process.
async fn restart_zeroclaw_gateway() {
    match tokio::process::Command::new("/usr/bin/sv")
        .args(["-w", "60", "restart", "/etc/sv/threetched-gateway"])
        .status()
        .await
    {
        Ok(status) if status.success() => {}
        outcome => tracing::warn!(?outcome, "threetched gateway restart after config.set did not complete"),
    }
}

pub(super) async fn chat_agent_alias(
    ctx: &BackendContext<'_>,
    mode: op_plugins::state_plugins::project::ChatMode,
) -> Result<String> {
    use op_plugins::state_plugins::project::ChatMode;
    match mode {
        ChatMode::ControlPlane => {
            // A subsidiary's Admin mode (guest root) is root for this container
            // only: use its native agent, never the host control_plane route.
            if let Some(alias) = subsidiary_agent_alias(ctx).await? {
                let schema = sealed_schema(ctx, "chat_router")?;
                let client = native_client(ctx, "dashboard").await?;
                let config = client.read_masked_config(&config_secrets(&schema)?).await?;
                if config.get("agents").and_then(|agents| agents.get(&alias)).is_some() {
                    return Ok(alias);
                }
                anyhow::bail!(
                    "subsidiary control-plane mode has no native agent; refusing host control_plane"
                );
            }
            Ok("control_plane".into())
        }
        ChatMode::Accountability => Ok("accountability".into()),
        _ => {
            if let Some(alias) = subsidiary_agent_alias(ctx).await? {
                let schema = sealed_schema(ctx, "chat_router")?;
                let client = native_client(ctx, "dashboard").await?;
                let config = client.read_masked_config(&config_secrets(&schema)?).await?;
                if config.get("agents").and_then(|agents| agents.get(&alias)).is_some() {
                    return Ok(alias);
                }
            }
            Ok("dashboard".into())
        }
    }
}

pub(super) async fn native_client(
    ctx: &BackendContext<'_>,
    alias: &str,
) -> Result<ChatRouterRuntimeClient> {
    ctx.caller.authority.revalidate().await?;
    Ok(ChatRouterRuntimeClient::for_agent_alias(alias)
        .with_sealed_identity(Some(original_payload(ctx.caller)?))
        .with_trace_id(&ctx.caller.trace_id))
}

/// Request fields between the bridge and the `ai-sdk` binary.
const SDK_MODEL_REPLIES: &str = "__opdbus_model_replies";
const SDK_NEED_MODEL: &str = "__opdbus_need_model";
/// Model replies one SDK call may use (tool steps included).
const SDK_MODEL_STEPS: usize = 8;

/// One model request from the identity's `ai-sdk` binary, answered on the
/// caller's own native agent route and sent straight to that route's provider.
/// Text only, inside the SDK command's operation: no nested operation and no
/// gateway socket.
async fn sdk_model_reply(ctx: &BackendContext<'_>, request: &Value, streaming: bool) -> Result<Value, RuntimeError> {
    let input: op_agents::inference::CompleteTextInput = serde_json::from_value(request.clone())
        .map_err(|error| RuntimeError::unknown(error.into()))?;
    input.validate().map_err(RuntimeError::unknown)?;
    // A subsidiary uses its own native agent; the route lookup below refuses
    // an alias the native config does not define.
    let alias = subsidiary_agent_alias(ctx)
        .await
        .map_err(RuntimeError::unknown)?
        .unwrap_or_else(|| "dashboard".to_owned());
    let schema = sealed_schema(ctx, "chat_router")?;
    let secrets = config_secrets(&schema)?;
    let client = native_client(ctx, &alias).await?;
    let admission: Arc<dyn crate::chat_router_generation::NativeProviderAdmission> = Arc::new(SdkProviderAdmission {
        caller: ctx.caller.for_background(),
        runtime: ctx.runtime.clone(),
        method: ctx.declaration.name.clone(),
    });
    let _guard = ChatRouterRuntimeClient::selection_guard().await;
    let operation = ctx.operation_id;
    let sink = move |text: &str| crate::chat_stream::delta(operation, text);
    let output = client
        .complete_text_under_guard(input, admission, &secrets, streaming.then_some(&sink as &(dyn Fn(&str) + Send + Sync)))
        .await
        .map_err(provider_error)?;
    serde_json::to_value(output).map_err(|error| RuntimeError::unknown(error.into()))
}

/// The identity binary's model call keeps the caller's grant for the method
/// through the provider exchange. The route is the caller's own configured
/// native agent; no checkpoint owner substitutes another profile.
struct SdkProviderAdmission {
    caller: VerifiedCaller,
    runtime: Runtime,
    method: String,
}
impl crate::chat_router_generation::NativeGenerationAdmission for SdkProviderAdmission {
    fn trace_id(&self) -> Option<&str> {
        Some(&self.caller.trace_id)
    }
    fn check(&self)->std::pin::Pin<Box<dyn Future<Output=Result<(),crate::chat_router_generation::NativeGenerationError>>+Send+'_>> {
        Box::pin(async {
            use crate::chat_router_generation::{NativeErrorCode, NativeGenerationError};
            self.runtime.authorize_nested(&self.caller, "ai_sdk", &self.method).await
                .map_err(|_| NativeGenerationError::Terminal(NativeErrorCode::Auth))
        })
    }
}
impl crate::chat_router_generation::NativeProviderAdmission for SdkProviderAdmission {
    fn check_profile<'a>(&'a self,_profile:&'a op_agents::inference::NativeProviderProfile)
        ->std::pin::Pin<Box<dyn Future<Output=Result<(),crate::chat_router_generation::NativeGenerationError>>+Send+'a>> {
        use crate::chat_router_generation::NativeGenerationAdmission as _;
        self.check()
    }
}

fn provider_error(error:anyhow::Error)->RuntimeError {
    if error.is::<crate::chat_router_runtime::InferenceOutcomeUnknown>() { RuntimeError::unknown(error) }
    else if error.is::<crate::chat_router_generation::NativeGenerationError>() {
        RuntimeError::denied("provider authority changed before input disclosure")
    } else { RuntimeError::review("approved direct provider binding or typed input is unavailable") }
}
struct DirectProviderAdmission {
    caller:VerifiedCaller,runtime:Runtime,target:crate::runtime::CheckpointTarget,
    checkpoint:crate::runtime::CallCheckpoint,
}
impl crate::chat_router_generation::NativeGenerationAdmission for DirectProviderAdmission {
    fn check(&self)->std::pin::Pin<Box<dyn Future<Output=Result<(),crate::chat_router_generation::NativeGenerationError>>+Send+'_>> {
        Box::pin(async {
            use crate::chat_router_generation::{NativeGenerationError,NativeErrorCode};
            self.runtime.authorize_nested(&self.caller,"chat_router",&self.target.method).await
                .map_err(|_|NativeGenerationError::Terminal(NativeErrorCode::Auth))?;
            self.checkpoint.owner.revalidate_binding(&self.runtime,&self.caller,&self.target,crate::runtime::CheckpointStage::Preflight).await
                .map_err(|_|NativeGenerationError::Terminal(NativeErrorCode::Auth))
        })
    }
}
impl crate::chat_router_generation::NativeProviderAdmission for DirectProviderAdmission {
    fn check_profile<'a>(&'a self,profile:&'a op_agents::inference::NativeProviderProfile)
        ->std::pin::Pin<Box<dyn Future<Output=Result<(),crate::chat_router_generation::NativeGenerationError>>+Send+'a>> {
        Box::pin(async move {
            self.checkpoint.owner.revalidate_provider_binding(&self.runtime,&self.caller,&self.target,profile).await
                .map_err(|_|crate::chat_router_generation::NativeGenerationError::Terminal(crate::chat_router_generation::NativeErrorCode::Auth))
        })
    }
}
fn direct_provider_admission(ctx:&BackendContext<'_>)->Result<Arc<dyn crate::chat_router_generation::NativeProviderAdmission>> {
    let checkpoint=ctx.checkpoint.context("direct provider operation has no approved role checkpoint")?.clone();
    let target=ctx.checkpoint_target.clone();
    ensure!(target.operation_id==ctx.operation_id && target.plugin_id=="chat_router"
        && target.method==ctx.declaration.name
        && target.attribution.as_ref()==Some(&checkpoint.attribution),"prepared provider checkpoint binding differs from callback");
    ensure!(ctx.runtime.catalog().plugin("chat_router").is_some_and(|entry|entry.schema_hash==target.schema_hash),
        "provider callback schema differs from the current sealed catalog");
    Ok(Arc::new(DirectProviderAdmission{caller:ctx.caller.for_background(),runtime:ctx.runtime.clone(),target,checkpoint}))
}
struct GenerationAdmission {
    caller: VerifiedCaller,
    credential: String,
    runtime: Runtime,
    method: String,
}
impl crate::chat_router_generation::NativeGenerationAdmission for GenerationAdmission {
    fn sealed_identity(&self) -> Option<&str> {
        Some(&self.credential)
    }
    fn trace_id(&self) -> Option<&str> {
        Some(&self.caller.trace_id)
    }
    fn check(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn Future<Output = Result<(), crate::chat_router_generation::NativeGenerationError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async {
            self.runtime
                .authorize_nested(&self.caller, "chat_router", &self.method)
                .await
                .map_err(|_| {
                    crate::chat_router_generation::NativeGenerationError::Terminal(
                        crate::chat_router_generation::NativeErrorCode::Auth,
                    )
                })
        })
    }
}
pub(super) async fn generation_admission(
    ctx: &BackendContext<'_>,
) -> Result<Arc<dyn crate::chat_router_generation::NativeGenerationAdmission>> {
    Ok(Arc::new(GenerationAdmission {
        caller: ctx.caller.for_background(),
        credential: original_payload(ctx.caller)?.to_owned(),
        runtime: ctx.runtime.clone(),
        method: ctx.declaration.name.clone(),
    }))
}
fn original_payload(caller: &VerifiedCaller) -> Result<&str> {
    caller
        .sealed_identity
        .as_deref()
        .and_then(|identity| identity.strip_prefix(op_identity::sealed_id::INLINE_PREFIX))
        .context("original authored SID1 transport payload is absent")
}

pub(super) async fn offered_pending_operations(ctx: &BackendContext<'_>, responder: &VerifiedCaller,
    context: &op_plugins::state_plugins::project::ResolvedChatContext) -> Result<Vec<String>>
{
    let owner_grants = ctx.runtime.current_grants(ctx.caller).await?;
    if context.mode == op_plugins::state_plugins::project::ChatMode::UiRender {
        return Ok(Vec::new());
    }
    let responder_grants = ctx.runtime.current_grants(responder).await?;
    let mut paths = Vec::new();
    for plugin in ctx.runtime.catalog().plugins() {
        if plugin.id == "chat_response" { continue; }
        let schema = sealed_schema(ctx, &plugin.id)?;
        for (name, method) in &schema.methods {
            if context.read_only && method.side_effect != op_state_store::SideEffect::Read { continue; }
            if method.required_capability.as_ref().is_none_or(|capability|
                owner_grants.contains(capability) && responder_grants.contains(capability)) {
                paths.push(format!("plugins/{}/operations/{}/call",
                    _3tched_fs::namespace::encode_component(&plugin.id),
                    _3tched_fs::namespace::encode_component(name)));
            }
        }
    }
    Ok(paths)
}

async fn visible_tools(
    ctx: &BackendContext<'_>,
) -> Result<Vec<op_plugins::state_plugins::common::llm_projection::LlmTool>> {
    let grants = ctx.runtime.current_grants(ctx.caller).await?;
    let mut tools = Vec::new();
    for plugin in ctx.runtime.catalog().plugins() {
        let schema = sealed_schema(ctx, &plugin.id)?;
        for declaration in schema.methods.values() {
            if declaration
                .required_capability
                .as_ref()
                .is_some_and(|cap| grants.contains(cap))
                && plugin.id != "mcp"
            {
                tools.push(op_plugins::state_plugins::common::llm_projection::LlmTool {
                    name: format!(
                        "/operations/{}/{}/call",
                        _3tched_fs::namespace::encode_component(&plugin.id),
                        _3tched_fs::namespace::encode_component(&declaration.name)
                    ),
                    description: format!("{}: {}", plugin.name, declaration.name),
                    parameters: serde_json::to_value(&declaration.args)?,
                    response_schema: serde_json::to_value(&declaration.returns)?,
                });
            }
        }
    }
    Ok(tools)
}

pub(super) fn doorbell(ctx: &BackendContext<'_>, plugin: &str) -> Result<Value> {
    let key = crate::runtime_mqtt::owner_key_for_claims(ctx.caller.claims())?;
    let root = op_plugins::canonical::plugin_path(plugin);
    let knowledge_paths: Vec<String> = ["knowledge", "knowledge_count", "knowledge_truncated"]
        .iter()
        .map(|child| format!("{root}/{child}"))
        .collect();
    Ok(
        json!({"owner_key": key, "topic": op_plugins::state_plugins::emqx::wake_topic(&key)?, "listener": "wss://10.0.0.2:8090/mqtt", "password_prefixes": ["sid1:", "oia1:"], "knowledge_paths": knowledge_paths}),
    )
}
#[cfg(test)]
mod argument_decode_tests {
    use super::*;
    #[test]
    fn argument_parse_failure_is_a_refusal_before_effect() {
        let error = decode_args::<registry::ListModelsInput>(&json!({"limit": "five hundred"}))
            .expect_err("a string limit cannot decode");
        let error = RuntimeError::from(error);
        assert!(!error.outcome_unknown());
        assert!(format!("{error:?}").contains("BeforeEffect"), "{error:?}");
        let parsed: registry::ListModelsInput = decode_args(&json!({"limit": 500})).unwrap();
        assert_eq!(parsed.limit, Some(500));
    }
}
