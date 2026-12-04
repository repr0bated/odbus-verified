//! Rust port of the Vercel AI SDK (`ai` v7) UI message stream.
//!
//! Ported from `vercel/ai` 7.0.179, `packages/ai/src/ui-message-stream/` and
//! `packages/ai/src/ui/` (`ui-message-chunks.ts`, `ui-messages.ts`,
//! `process-ui-message-stream.ts`, `create-ui-message-stream.ts`). The wire format is the
//! TypeScript one, unchanged, so a Rust server and the `@ai-sdk/svelte` `Chat` client exchange the
//! same `UIMessageChunk`s:
//!
//! - [`chunk`]: every chunk type, serialized exactly as the TypeScript client expects;
//! - [`writer`]: produce a stream (`createUIMessageStream`'s writer);
//! - [`reader`]: fold a stream into the [`UIMessage`] it builds (`processUIMessageStream`);
//! - [`sse`]: the SSE framing of `JsonToSseTransformStream` and its headers.
pub mod chunk;
pub mod message;
pub mod reader;
pub mod sse;
pub mod writer;

pub use chunk::{DataChunk, FinishReason, KnownChunk, UIMessageChunk};
pub use message::{Role, ToolState, UIMessage, UIMessagePart};
pub use reader::{read_ui_message_stream, read_ui_message_stream_json, StreamOutcome, UIMessageStreamError, UIMessageStreamReader};
pub use writer::UIMessageStreamWriter;

#[cfg(test)]
mod tests;
