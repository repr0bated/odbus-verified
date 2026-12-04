//! SSE framing of a UI message stream, as `JsonToSseTransformStream` writes it, and the response
//! headers of `UI_MESSAGE_STREAM_HEADERS` (`packages/ai/src/ui-message-stream/`).
use crate::chunk::UIMessageChunk;

/// Response headers for a UI message stream over HTTP.
pub const UI_MESSAGE_STREAM_HEADERS: [(&str, &str); 5] = [
    ("content-type", "text/event-stream"),
    ("cache-control", "no-cache"),
    ("connection", "keep-alive"),
    ("x-vercel-ai-ui-message-stream", "v1"),
    ("x-accel-buffering", "no"),
];

/// The terminating event.
pub const DONE: &str = "data: [DONE]\n\n";

/// One chunk as an SSE event.
pub fn event(chunk: &UIMessageChunk) -> String {
    format!("data: {}\n\n", chunk.to_value())
}

/// A whole stream as SSE, ending with `[DONE]`.
pub fn encode<'a>(chunks: impl IntoIterator<Item = &'a UIMessageChunk>) -> String {
    let mut out: String = chunks.into_iter().map(event).collect();
    out.push_str(DONE);
    out
}

/// Parse an SSE body back into chunks; stops at `[DONE]`.
pub fn decode(body: &str) -> Result<Vec<UIMessageChunk>, serde_json::Error> {
    let mut chunks = Vec::new();
    for event in body.split("\n\n") {
        let Some(data) = event.trim_start_matches('\n').strip_prefix("data: ") else { continue };
        if data == "[DONE]" {
            break;
        }
        chunks.push(serde_json::from_str(data)?);
    }
    Ok(chunks)
}
