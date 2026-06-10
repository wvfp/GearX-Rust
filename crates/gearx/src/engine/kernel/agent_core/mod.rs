//! Agent pure traits (Tool, LlmBackend, Memory, Perception, Prompt, Error).
//! These types have no concrete implementations here; they live in
//! `engine::modules::*` as `impl Module` deliverables.

pub mod tool;
pub mod backend;
pub mod memory;
pub mod perception;
pub mod prompt;
pub mod error;
pub mod transport;
pub mod cassette;

pub use tool::{Tool, ToolRegistry, ErasedTool, ErasedAdapter, FnTool};
pub use backend::{LlmBackend, BackendRegistry, LlmRequest, LlmResponse, Message, ToolCall, MockBackend};
pub use memory::{MemoryStore, LongTermStore, NoopLongTermStore, MemoryEntry};
pub use perception::PerceptionSource;
pub use prompt::PromptRegistry;
pub use error::{AgentError, LlmError};
pub use transport::{SseFrame, SseByteStream, parse_sse_chunk, DEFAULT_FRAME_TIMEOUT};
pub use cassette::{Cassette, RecordedResponse, ReplayTransport, Transport, TransportRequest};
