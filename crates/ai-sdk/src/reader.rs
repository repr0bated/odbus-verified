//! Fold a UI message stream into the `UIMessage` it builds: the Rust counterpart of `ai` v7's
//! `processUIMessageStream` / `readUIMessageStream` (`packages/ai/src/ui/process-ui-message-stream.ts`).
//! The same chunk-order rules apply, and break them the same way: a delta or end for a part that
//! was never started, or an output for a tool call that was never made, is an error.
use std::collections::HashMap;

use serde_json::Value;

use crate::chunk::{DataChunk, FinishReason, KnownChunk, UIMessageChunk};
use crate::message::{
    DataPart, FilePart, PartState, Role, SourceDocumentPart, SourceUrlPart, TextPart, ToolPart,
    ToolState, UIMessage, UIMessagePart,
};

/// A stream that breaks the UI message stream protocol.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[error("{chunk_type} chunk{}: {message}", .chunk_id.as_deref().map(|id| format!(" \"{id}\"")).unwrap_or_default())]
pub struct UIMessageStreamError {
    pub chunk_type: String,
    pub chunk_id: Option<String>,
    pub message: String,
}

fn fail(chunk_type: &str, id: &str, message: String) -> UIMessageStreamError {
    UIMessageStreamError { chunk_type: chunk_type.into(), chunk_id: Some(id.into()), message }
}

/// What a whole stream produced.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamOutcome {
    pub message: UIMessage,
    pub finish_reason: Option<FinishReason>,
    /// `error` chunks, in order (the TypeScript client hands these to `onError`).
    pub errors: Vec<String>,
    /// The stream was aborted.
    pub aborted: bool,
    /// Data chunks marked transient: delivered to `onData`, never added to the message.
    pub transient: Vec<DataChunk>,
}

/// Folds chunks one at a time, so a caller can watch the message grow.
pub struct UIMessageStreamReader {
    outcome: StreamOutcome,
    active_text: HashMap<String, usize>,
    active_reasoning: HashMap<String, usize>,
    /// Tool calls by id: part index.
    tools: HashMap<String, usize>,
    /// Streaming tool input text, by tool call id.
    partial_input: HashMap<String, String>,
}

impl UIMessageStreamReader {
    /// Start from an empty assistant message with this id (replaced by a `start` chunk's id).
    pub fn new(message_id: impl Into<String>) -> Self {
        Self {
            outcome: StreamOutcome {
                message: UIMessage::new(message_id, Role::Assistant),
                finish_reason: None,
                errors: Vec::new(),
                aborted: false,
                transient: Vec::new(),
            },
            active_text: HashMap::new(),
            active_reasoning: HashMap::new(),
            tools: HashMap::new(),
            partial_input: HashMap::new(),
        }
    }

    pub fn message(&self) -> &UIMessage {
        &self.outcome.message
    }

    pub fn finish(self) -> StreamOutcome {
        self.outcome
    }

    fn parts(&mut self) -> &mut Vec<UIMessagePart> {
        &mut self.outcome.message.parts
    }

    fn push(&mut self, part: UIMessagePart) -> usize {
        self.parts().push(part);
        self.parts().len() - 1
    }

    fn text_at(&mut self, index: usize) -> &mut TextPart {
        match &mut self.outcome.message.parts[index] {
            UIMessagePart::Text(t) | UIMessagePart::Reasoning(t) => t,
            _ => unreachable!("active text index points at a text part"),
        }
    }

    fn tool(&mut self, chunk: &str, tool_call_id: &str) -> Result<&mut ToolPart, UIMessageStreamError> {
        let index = *self.tools.get(tool_call_id).ok_or_else(|| {
            fail(chunk, tool_call_id, format!("no tool invocation found for tool call ID \"{tool_call_id}\""))
        })?;
        match &mut self.outcome.message.parts[index] {
            UIMessagePart::Tool(t) => Ok(t),
            _ => unreachable!("tool index points at a tool part"),
        }
    }

    /// Create or update the tool part for this call (`updateToolPart` / `updateDynamicToolPart`).
    fn upsert_tool(&mut self, tool_call_id: &str, tool_name: &str, dynamic: bool, apply: impl FnOnce(&mut ToolPart)) {
        if let Some(&index) = self.tools.get(tool_call_id) {
            if let UIMessagePart::Tool(t) = &mut self.outcome.message.parts[index] {
                apply(t);
            }
            return;
        }
        let mut part = ToolPart {
            dynamic,
            tool_name: tool_name.into(),
            tool_call_id: tool_call_id.into(),
            state: ToolState::InputStreaming,
            input: None,
            raw_input: None,
            output: None,
            error_text: None,
            preliminary: None,
            provider_executed: None,
            call_provider_metadata: None,
            title: None,
            tool_metadata: None,
            approval: None,
        };
        apply(&mut part);
        let index = self.push(UIMessagePart::Tool(part));
        self.tools.insert(tool_call_id.into(), index);
    }

    /// Apply one chunk.
    pub fn apply(&mut self, chunk: UIMessageChunk) -> Result<(), UIMessageStreamError> {
        let known = match chunk {
            UIMessageChunk::Data(data) => {
                if data.transient == Some(true) {
                    self.outcome.transient.push(data);
                    return Ok(());
                }
                // Same type and id: the data is replaced in place.
                let existing = data.id.as_ref().and_then(|id| {
                    self.outcome.message.parts.iter_mut().find_map(|p| match p {
                        UIMessagePart::Data(d) if d.name == data.name && d.id.as_ref() == Some(id) => Some(d),
                        _ => None,
                    })
                });
                match existing {
                    Some(part) => part.data = data.data,
                    None => {
                        self.push(UIMessagePart::Data(DataPart { name: data.name, id: data.id, data: data.data }));
                    }
                }
                return Ok(());
            }
            UIMessageChunk::Known(known) => known,
        };
        match known {
            KnownChunk::TextStart { id, provider_metadata } => {
                let index = self.push(UIMessagePart::Text(TextPart {
                    state: Some(PartState::Streaming),
                    provider_metadata,
                    ..TextPart::default()
                }));
                self.active_text.insert(id, index);
            }
            KnownChunk::TextDelta { id, delta, provider_metadata } => {
                let index = *self.active_text.get(&id).ok_or_else(|| {
                    fail("text-delta", &id, format!("received text-delta for missing text part with ID \"{id}\"; send text-start first"))
                })?;
                let part = self.text_at(index);
                part.text.push_str(&delta);
                if provider_metadata.is_some() {
                    part.provider_metadata = provider_metadata;
                }
            }
            KnownChunk::TextEnd { id, citations, provider_metadata } => {
                let index = self.active_text.remove(&id).ok_or_else(|| {
                    fail("text-end", &id, format!("received text-end for missing text part with ID \"{id}\"; send text-start first"))
                })?;
                let part = self.text_at(index);
                part.state = Some(PartState::Done);
                if citations.is_some() {
                    part.citations = citations;
                }
                if provider_metadata.is_some() {
                    part.provider_metadata = provider_metadata;
                }
            }
            KnownChunk::ReasoningStart { id, provider_metadata } => {
                let index = self.push(UIMessagePart::Reasoning(TextPart {
                    state: Some(PartState::Streaming),
                    provider_metadata,
                    ..TextPart::default()
                }));
                self.active_reasoning.insert(id, index);
            }
            KnownChunk::ReasoningDelta { id, delta, provider_metadata } => {
                let index = *self.active_reasoning.get(&id).ok_or_else(|| {
                    fail("reasoning-delta", &id, format!("received reasoning-delta for missing reasoning part with ID \"{id}\""))
                })?;
                let part = self.text_at(index);
                part.text.push_str(&delta);
                if provider_metadata.is_some() {
                    part.provider_metadata = provider_metadata;
                }
            }
            KnownChunk::ReasoningEnd { id, provider_metadata } => {
                let index = self.active_reasoning.remove(&id).ok_or_else(|| {
                    fail("reasoning-end", &id, format!("received reasoning-end for missing reasoning part with ID \"{id}\""))
                })?;
                let part = self.text_at(index);
                part.state = Some(PartState::Done);
                if provider_metadata.is_some() {
                    part.provider_metadata = provider_metadata;
                }
            }
            KnownChunk::ToolInputStart { tool_call_id, tool_name, provider_executed, provider_metadata, tool_metadata, dynamic, title, .. } => {
                self.partial_input.insert(tool_call_id.clone(), String::new());
                self.upsert_tool(&tool_call_id, &tool_name, dynamic == Some(true), |t| {
                    t.state = ToolState::InputStreaming;
                    t.provider_executed = provider_executed;
                    t.call_provider_metadata = provider_metadata;
                    t.tool_metadata = tool_metadata;
                    t.title = title;
                });
            }
            KnownChunk::ToolInputDelta { tool_call_id, input_text_delta } => {
                let text = self.partial_input.get_mut(&tool_call_id).ok_or_else(|| {
                    fail("tool-input-delta", &tool_call_id, format!("received tool-input-delta for missing tool call with ID \"{tool_call_id}\"; send tool-input-start first"))
                })?;
                text.push_str(&input_text_delta);
                let raw = text.clone();
                // Like the client's parsePartialJson, show the input once it parses.
                let parsed = serde_json::from_str::<Value>(&raw).ok();
                let part = self.tool("tool-input-delta", &tool_call_id)?;
                part.raw_input = Some(raw);
                if parsed.is_some() {
                    part.input = parsed;
                }
            }
            KnownChunk::ToolInputAvailable { tool_call_id, tool_name, input, provider_executed, provider_metadata, tool_metadata, dynamic, title } => {
                self.partial_input.remove(&tool_call_id);
                self.upsert_tool(&tool_call_id, &tool_name, dynamic == Some(true), |t| {
                    t.state = ToolState::InputAvailable;
                    t.input = Some(input);
                    t.raw_input = None;
                    t.provider_executed = provider_executed.or(t.provider_executed);
                    if provider_metadata.is_some() {
                        t.call_provider_metadata = provider_metadata;
                    }
                    if tool_metadata.is_some() {
                        t.tool_metadata = tool_metadata;
                    }
                    if title.is_some() {
                        t.title = title;
                    }
                });
            }
            KnownChunk::ToolInputError { tool_call_id, tool_name, input, provider_executed, provider_metadata, tool_metadata, dynamic, error_text, title } => {
                self.partial_input.remove(&tool_call_id);
                self.upsert_tool(&tool_call_id, &tool_name, dynamic == Some(true), |t| {
                    t.state = ToolState::OutputError;
                    t.input = Some(input);
                    t.error_text = Some(error_text);
                    t.provider_executed = provider_executed.or(t.provider_executed);
                    if provider_metadata.is_some() {
                        t.call_provider_metadata = provider_metadata;
                    }
                    if tool_metadata.is_some() {
                        t.tool_metadata = tool_metadata;
                    }
                    if title.is_some() {
                        t.title = title;
                    }
                });
            }
            KnownChunk::ToolApprovalRequest { approval_id, tool_call_id, approval_descriptor, reason, is_automatic, signature, .. } => {
                let part = self.tool("tool-approval-request", &tool_call_id)?;
                part.state = ToolState::ApprovalRequested;
                let mut approval = serde_json::Map::new();
                approval.insert("id".into(), Value::String(approval_id));
                if let Some(v) = approval_descriptor {
                    approval.insert("descriptor".into(), v);
                }
                if let Some(v) = reason {
                    approval.insert("reason".into(), Value::String(v));
                }
                if let Some(v) = is_automatic {
                    approval.insert("isAutomatic".into(), Value::Bool(v));
                }
                if let Some(v) = signature {
                    approval.insert("signature".into(), Value::String(v));
                }
                part.approval = Some(Value::Object(approval));
            }
            KnownChunk::ToolApprovalResponse { approval_id, approved, reason, .. } => {
                let index = self
                    .outcome
                    .message
                    .parts
                    .iter()
                    .position(|p| matches!(p, UIMessagePart::Tool(t) if t.approval.as_ref().and_then(|a| a.get("id")).and_then(Value::as_str) == Some(approval_id.as_str())))
                    .ok_or_else(|| fail("tool-approval-response", &approval_id, format!("no tool invocation found for approval ID \"{approval_id}\"")))?;
                if let UIMessagePart::Tool(t) = &mut self.outcome.message.parts[index] {
                    t.state = ToolState::ApprovalResponded;
                    if let Some(Value::Object(a)) = &mut t.approval {
                        a.insert("approved".into(), Value::Bool(approved));
                        if let Some(r) = reason {
                            a.insert("reason".into(), Value::String(r));
                        }
                    }
                }
            }
            KnownChunk::ToolOutputAvailable { tool_call_id, output, provider_executed, tool_metadata, preliminary, .. } => {
                let part = self.tool("tool-output-available", &tool_call_id)?;
                part.state = ToolState::OutputAvailable;
                part.output = Some(output);
                part.preliminary = preliminary;
                part.provider_executed = provider_executed.or(part.provider_executed);
                if tool_metadata.is_some() {
                    part.tool_metadata = tool_metadata;
                }
            }
            KnownChunk::ToolOutputError { tool_call_id, error_text, provider_executed, tool_metadata, .. } => {
                let part = self.tool("tool-output-error", &tool_call_id)?;
                part.state = ToolState::OutputError;
                part.error_text = Some(error_text);
                part.provider_executed = provider_executed.or(part.provider_executed);
                if tool_metadata.is_some() {
                    part.tool_metadata = tool_metadata;
                }
            }
            KnownChunk::ToolOutputDenied { tool_call_id } => {
                self.tool("tool-output-denied", &tool_call_id)?.state = ToolState::OutputDenied;
            }
            KnownChunk::SourceUrl { source_id, url, title, provider_metadata } => {
                self.push(UIMessagePart::SourceUrl(SourceUrlPart { source_id, url, title, provider_metadata }));
            }
            KnownChunk::SourceDocument { source_id, media_type, title, filename, provider_metadata } => {
                self.push(UIMessagePart::SourceDocument(SourceDocumentPart { source_id, media_type, title, filename, provider_metadata }));
            }
            KnownChunk::File { url, media_type, provider_metadata } => {
                self.push(UIMessagePart::File(FilePart { media_type, url, provider_metadata }));
            }
            KnownChunk::ReasoningFile { url, media_type, provider_metadata } => {
                self.push(UIMessagePart::ReasoningFile(FilePart { media_type, url, provider_metadata }));
            }
            // A custom or steering-message chunk becomes a part of the same shape.
            chunk @ (KnownChunk::Custom { .. } | KnownChunk::SteeringMessage { .. }) => {
                self.push(UIMessagePart::Other(serde_json::to_value(&chunk).unwrap_or(Value::Null)));
            }
            KnownChunk::StartStep {} => {
                self.push(UIMessagePart::StepStart);
            }
            KnownChunk::FinishStep {} => {}
            KnownChunk::ResetStep {} => {
                // Drop the current step's parts (everything after the last step-start).
                self.active_text.clear();
                self.active_reasoning.clear();
                self.partial_input.clear();
                let start = self
                    .outcome
                    .message
                    .parts
                    .iter()
                    .rposition(|p| matches!(p, UIMessagePart::StepStart))
                    .map_or(0, |i| i + 1);
                self.outcome.message.parts.truncate(start);
                self.tools.retain(|_, index| *index < start);
            }
            KnownChunk::Start { message_id, message_metadata } => {
                if let Some(id) = message_id {
                    self.outcome.message.id = id;
                }
                merge_metadata(&mut self.outcome.message.metadata, message_metadata);
            }
            KnownChunk::Finish { finish_reason, message_metadata } => {
                if finish_reason.is_some() {
                    self.outcome.finish_reason = finish_reason;
                }
                merge_metadata(&mut self.outcome.message.metadata, message_metadata);
            }
            KnownChunk::MessageMetadata { message_metadata } => {
                merge_metadata(&mut self.outcome.message.metadata, Some(message_metadata));
            }
            KnownChunk::Error { error_text } => self.outcome.errors.push(error_text),
            KnownChunk::Abort { .. } => self.outcome.aborted = true,
        }
        Ok(())
    }
}

/// Message metadata merges like the client's `mergeObjects`: objects merge key by key, anything
/// else replaces.
fn merge_metadata(target: &mut Option<Value>, incoming: Option<Value>) {
    let Some(incoming) = incoming else { return };
    match (target.as_mut(), incoming) {
        (Some(Value::Object(current)), Value::Object(new)) => {
            for (k, v) in new {
                current.insert(k, v);
            }
        }
        (_, new) => *target = Some(new),
    }
}

/// Fold a complete stream into its message.
pub fn read_ui_message_stream(
    message_id: impl Into<String>,
    chunks: impl IntoIterator<Item = UIMessageChunk>,
) -> Result<StreamOutcome, UIMessageStreamError> {
    let mut reader = UIMessageStreamReader::new(message_id);
    for chunk in chunks {
        reader.apply(chunk)?;
    }
    Ok(reader.finish())
}

/// Parse chunks from their JSON wire form and fold them.
pub fn read_ui_message_stream_json(
    message_id: impl Into<String>,
    chunks: &[Value],
) -> Result<StreamOutcome, UIMessageStreamError> {
    let mut reader = UIMessageStreamReader::new(message_id);
    for (i, value) in chunks.iter().enumerate() {
        let chunk = UIMessageChunk::from_value(value.clone()).map_err(|e| UIMessageStreamError {
            chunk_type: value.get("type").and_then(Value::as_str).unwrap_or("unknown").into(),
            chunk_id: None,
            message: format!("chunk {i} is not a valid UI message chunk: {e}"),
        })?;
        reader.apply(chunk)?;
    }
    Ok(reader.finish())
}
