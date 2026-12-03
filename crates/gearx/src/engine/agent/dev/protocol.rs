//! EngineHost wire protocol (Plan 4).
//!
//! Length-delimited JSON frames over an `IpcChannel`.
//! Every frame is one JSON object: `HostCommand` (TUI → host) or
//! `HostEvent` (host → TUI).

use serde::{Deserialize, Serialize};

use crate::engine::kernel::platform::ipc::IpcError;

/// Commands sent from the TUI (or any client) to the EngineHost.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostCommand {
    /// List all registered Agents.
    ListAgents,
    /// List all registered Tools.
    ListTools,
    /// Send `text` as a user message to the named Agent; stream the reply.
    Prompt { agent_id: String, text: String },
    /// Reset the named Agent's history and state.
    Reset { agent_id: String },
    /// Shutdown the EngineHost. Server replies with `Bye` then closes.
    Shutdown,
}

/// Events sent from the EngineHost to the client.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostEvent {
    /// Reply to `ListAgents`.
    Agents { items: Vec<AgentSummary> },
    /// Reply to `ListTools`.
    Tools { items: Vec<ToolSummary> },
    /// Streamed text delta from the Agent's LLM.
    TextDelta { content: String },
    /// The LLM decided to call a tool.
    ToolCall {
        id: String,
        name: String,
        args: serde_json::Value,
    },
    /// The tool was invoked and produced a result.
    ToolResult {
        id: String,
        name: String,
        content: String,
    },
    /// The prompt finished; `reason` is e.g. `stop` or `tool_calls`.
    Done { reason: String },
    /// Error during prompt execution.
    Error { message: String },
    /// Reply to `Shutdown` (sent before the connection is closed).
    Bye,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentSummary {
    pub id: String,
    pub name: String,
    pub backstory: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolSummary {
    pub name: String,
    pub description: String,
    pub owner_agent: Option<String>,
}

// ---------- Wire codec ----------

/// Encode one value as `len:u32 BE || json_bytes`.
pub fn encode_frame(v: &serde_json::Value) -> Vec<u8> {
    let body = serde_json::to_vec(v).expect("serialize frame");
    let len = (body.len() as u32).to_be_bytes();
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len);
    out.extend_from_slice(&body);
    out
}

/// Decode one frame from a buffered byte slice. Returns `(value, bytes_consumed)`.
///
/// Errors:
/// - `IpcError::Closed` if the buffer is too short to even hold the length
///   prefix, or the declared length exceeds the buffer (caller should read more).
/// - `IpcError::Closed` if the JSON inside fails to parse — we treat malformed
///   input as a closed connection so the server can shut down cleanly.
pub fn decode_frame(buf: &[u8]) -> Result<(serde_json::Value, usize), IpcError> {
    if buf.len() < 4 {
        return Err(IpcError::Closed);
    }
    let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if buf.len() < 4 + len {
        return Err(IpcError::Closed);
    }
    let v: serde_json::Value =
        serde_json::from_slice(&buf[4..4 + len]).map_err(|_| IpcError::Closed)?;
    Ok((v, 4 + len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_command_prompt_round_trip() {
        let cmd = HostCommand::Prompt {
            agent_id: "guide".into(),
            text: "hi".into(),
        };
        let v = serde_json::to_value(&cmd).unwrap();
        let back: HostCommand = serde_json::from_value(v).unwrap();
        match back {
            HostCommand::Prompt { agent_id, text } => {
                assert_eq!(agent_id, "guide");
                assert_eq!(text, "hi");
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn host_event_text_delta_round_trip() {
        let e = HostEvent::TextDelta {
            content: "hi".into(),
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "text_delta");
        let back: HostEvent = serde_json::from_value(v).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn encode_decode_round_trip() {
        let v = json!({"type": "list_agents"});
        let frame = encode_frame(&v);
        assert_eq!(frame.len(), 4 + v.to_string().len());
        let (out, consumed) = decode_frame(&frame).unwrap();
        assert_eq!(out, v);
        assert_eq!(consumed, frame.len());
    }

    #[test]
    fn decode_partial_returns_closed() {
        let v = json!({"type": "list_agents"});
        let frame = encode_frame(&v);
        // drop the last byte of the body
        let truncated = &frame[..frame.len() - 1];
        assert!(matches!(decode_frame(truncated), Err(IpcError::Closed)));
    }

    #[test]
    fn decode_too_short_for_length_prefix() {
        assert!(matches!(decode_frame(&[0u8, 1]), Err(IpcError::Closed)));
    }

    #[test]
    fn decode_oversized_length_returns_closed() {
        // 1GB+ declared length, real buffer is tiny.
        let buf = vec![0xFFu8; 8];
        assert!(matches!(decode_frame(&buf), Err(IpcError::Closed)));
    }

    #[test]
    fn decode_multiple_frames() {
        let a = json!({"type": "list_agents"});
        let b = json!({"type": "list_tools"});
        let mut buf = encode_frame(&a);
        buf.extend_from_slice(&encode_frame(&b));

        let (va, ca) = decode_frame(&buf).unwrap();
        assert_eq!(va, a);
        let rest = &buf[ca..];
        let (vb, cb) = decode_frame(rest).unwrap();
        assert_eq!(vb, b);
        assert_eq!(ca + cb, buf.len());
    }

    #[test]
    fn decode_malformed_json_returns_closed() {
        // length says 3 bytes follow, but we hand it garbage.
        let buf: Vec<u8> = vec![0, 0, 0, 3, b'X', b'X', b'X'];
        assert!(matches!(decode_frame(&buf), Err(IpcError::Closed)));
    }
}
