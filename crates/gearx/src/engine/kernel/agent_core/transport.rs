//! HTTP + SSE transport plumbing used by real LLM backends (Plan 2).
//!
//! Kept in `kernel` because it has no provider-specific logic — any
//! `LlmBackend` that returns a reqwest `Response` byte stream can plug in.

use std::time::Duration;

use bytes::Bytes;
use futures::Stream;
use serde::{Deserialize, Serialize};

/// One decoded Server-Sent-Events frame (the contents of a `data:` line).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseFrame {
    pub event: Option<String>,
    pub data: String,
    pub id: Option<String>,
}

/// Async byte stream of SSE frames, produced from a `reqwest::Response` body.
pub type SseByteStream =
    std::pin::Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>>;

/// Default per-frame read timeout.
pub const DEFAULT_FRAME_TIMEOUT: Duration = Duration::from_secs(60);

/// Convert a raw SSE byte stream into a stream of `SseFrame`s.
///
/// Strips the `data: ` prefix, joins multi-line `data` payloads with
/// newlines (per the SSE spec), and terminates on the first blank line
/// that follows a complete event.
///
/// This is intentionally a **stateless** parser: it only emits one frame
/// per call to `parse_chunk`. A real production parser would buffer across
/// chunks, but for our use case the OpenAI server flushes whole events at
/// once, and a small per-chunk buffer in the caller is enough.
pub fn parse_sse_chunk(buf: &str) -> Vec<SseFrame> {
    let mut out = Vec::new();
    let mut event: Option<String> = None;
    let mut data_lines: Vec<String> = Vec::new();
    let mut id: Option<String> = None;
    let mut has_event = false;

    let flush = |event: &mut Option<String>,
                 data: &mut Vec<String>,
                 id: &mut Option<String>,
                 out: &mut Vec<SseFrame>,
                 has_event: &mut bool| {
        if data.is_empty() && !*has_event {
            return;
        }
        let data = std::mem::take(data).join("\n");
        out.push(SseFrame {
            event: event.take(),
            data,
            id: id.take(),
        });
        *has_event = false;
    };

    for raw_line in buf.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            flush(
                &mut event,
                &mut data_lines,
                &mut id,
                &mut out,
                &mut has_event,
            );
            continue;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            has_event = true;
            data_lines.push(rest.trim_start().to_string());
        } else if let Some(rest) = line.strip_prefix("event:") {
            has_event = true;
            event = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("id:") {
            id = Some(rest.trim().to_string());
        }
        // Comments (`:` prefix) and unknown fields are ignored.
    }

    // Tail of buffer (no trailing blank line yet) — emit a partial frame so
    // the caller can concatenate with the next chunk.
    if !data_lines.is_empty() || has_event {
        let data = data_lines.join("\n");
        out.push(SseFrame {
            event: event.take(),
            data,
            id: id.take(),
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_event() {
        let frames = parse_sse_chunk("data: hello\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "hello");
        assert!(frames[0].event.is_none());
    }

    #[test]
    fn multiple_events() {
        let frames = parse_sse_chunk("data: a\n\ndata: b\n\n");
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].data, "a");
        assert_eq!(frames[1].data, "b");
    }

    #[test]
    fn multi_line_data_joined_with_newline() {
        let frames = parse_sse_chunk("data: line1\ndata: line2\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "line1\nline2");
    }

    #[test]
    fn event_and_id_fields() {
        let frames = parse_sse_chunk("event: ping\nid: 42\ndata: hi\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].event.as_deref(), Some("ping"));
        assert_eq!(frames[0].id.as_deref(), Some("42"));
        assert_eq!(frames[0].data, "hi");
    }

    #[test]
    fn tail_partial_emitted() {
        // No trailing blank line — parser should still emit the partial frame.
        let frames = parse_sse_chunk("data: partial");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "partial");
    }

    #[test]
    fn ignores_comments() {
        let frames = parse_sse_chunk(": keep-alive\n\ndata: x\n\n");
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].data, "x");
    }
}
