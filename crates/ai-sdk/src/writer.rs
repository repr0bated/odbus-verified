//! Produce a UI message stream: the Rust counterpart of the `writer` that `ai` v7's
//! `createUIMessageStream` hands to `execute` (`write` / `merge`), with helpers for the chunk
//! sequences a server emits (a text part is `text-start`, `text-delta`…, `text-end`).
use serde_json::Value;

use crate::chunk::{DataChunk, FinishReason, KnownChunk, UIMessageChunk};

/// Collects chunks in order. Part ids are `<prefix>-<n>`, unique within the stream.
#[derive(Debug, Clone)]
pub struct UIMessageStreamWriter {
    prefix: String,
    next: u64,
    chunks: Vec<UIMessageChunk>,
}

impl UIMessageStreamWriter {
    pub fn new(id_prefix: impl Into<String>) -> Self {
        Self { prefix: id_prefix.into(), next: 0, chunks: Vec::new() }
    }

    /// A fresh part id.
    pub fn generate_id(&mut self) -> String {
        self.next += 1;
        format!("{}-{}", self.prefix, self.next)
    }

    /// Write one chunk.
    pub fn write(&mut self, chunk: impl Into<UIMessageChunk>) -> &mut Self {
        self.chunks.push(chunk.into());
        self
    }

    /// Append another stream's chunks.
    pub fn merge(&mut self, chunks: impl IntoIterator<Item = UIMessageChunk>) -> &mut Self {
        self.chunks.extend(chunks);
        self
    }

    pub fn start(&mut self, message_id: Option<String>, message_metadata: Option<Value>) -> &mut Self {
        self.write(KnownChunk::Start { message_id, message_metadata })
    }

    pub fn start_step(&mut self) -> &mut Self {
        self.write(KnownChunk::StartStep {})
    }

    pub fn finish_step(&mut self) -> &mut Self {
        self.write(KnownChunk::FinishStep {})
    }

    /// A whole text part, written as start, one delta per piece, end. Returns the part id.
    pub fn text<'a>(&mut self, pieces: impl IntoIterator<Item = &'a str>) -> String {
        let id = self.generate_id();
        self.write(KnownChunk::TextStart { id: id.clone(), provider_metadata: None });
        for delta in pieces {
            self.write(KnownChunk::TextDelta { id: id.clone(), delta: delta.to_owned(), provider_metadata: None });
        }
        self.write(KnownChunk::TextEnd { id: id.clone(), citations: None, provider_metadata: None });
        id
    }

    /// A whole reasoning part. Returns the part id.
    pub fn reasoning(&mut self, text: &str) -> String {
        let id = self.generate_id();
        self.write(KnownChunk::ReasoningStart { id: id.clone(), provider_metadata: None });
        self.write(KnownChunk::ReasoningDelta { id: id.clone(), delta: text.to_owned(), provider_metadata: None });
        self.write(KnownChunk::ReasoningEnd { id: id.clone(), provider_metadata: None });
        id
    }

    /// A tool call whose input is complete.
    pub fn tool_input(&mut self, tool_call_id: &str, tool_name: &str, input: Value, dynamic: bool, title: Option<String>) -> &mut Self {
        self.write(KnownChunk::ToolInputAvailable {
            tool_call_id: tool_call_id.into(),
            tool_name: tool_name.into(),
            input,
            provider_executed: None,
            provider_metadata: None,
            tool_metadata: None,
            dynamic: dynamic.then_some(true),
            title,
        })
    }

    pub fn tool_output(&mut self, tool_call_id: &str, output: Value, dynamic: bool) -> &mut Self {
        self.write(KnownChunk::ToolOutputAvailable {
            tool_call_id: tool_call_id.into(),
            output,
            provider_executed: None,
            provider_metadata: None,
            tool_metadata: None,
            dynamic: dynamic.then_some(true),
            preliminary: None,
        })
    }

    pub fn tool_error(&mut self, tool_call_id: &str, error_text: impl Into<String>, dynamic: bool) -> &mut Self {
        self.write(KnownChunk::ToolOutputError {
            tool_call_id: tool_call_id.into(),
            error_text: error_text.into(),
            provider_executed: None,
            provider_metadata: None,
            tool_metadata: None,
            dynamic: dynamic.then_some(true),
        })
    }

    pub fn tool_denied(&mut self, tool_call_id: &str) -> &mut Self {
        self.write(KnownChunk::ToolOutputDenied { tool_call_id: tool_call_id.into() })
    }

    /// A `data-<name>` chunk.
    pub fn data(&mut self, name: impl Into<String>, id: Option<String>, data: Value) -> &mut Self {
        self.write(UIMessageChunk::Data(DataChunk { name: name.into(), id, data, transient: None }))
    }

    pub fn error(&mut self, error_text: impl Into<String>) -> &mut Self {
        self.write(KnownChunk::Error { error_text: error_text.into() })
    }

    pub fn finish(&mut self, finish_reason: Option<FinishReason>) -> &mut Self {
        self.write(KnownChunk::Finish { finish_reason, message_metadata: None })
    }

    pub fn chunks(&self) -> &[UIMessageChunk] {
        &self.chunks
    }

    pub fn into_chunks(self) -> Vec<UIMessageChunk> {
        self.chunks
    }

    /// The chunks in JSON wire form.
    pub fn to_json(&self) -> Vec<Value> {
        self.chunks.iter().map(UIMessageChunk::to_value).collect()
    }
}
