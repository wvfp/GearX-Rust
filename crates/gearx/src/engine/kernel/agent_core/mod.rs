//! Agent pure traits (Tool, LlmBackend, Memory, Perception, Prompt, Error).
//! These types have no concrete implementations here; they live in
//! `engine::modules::*` as `impl Module` deliverables.

pub mod backend;
pub mod cassette;
pub mod error;
pub mod memory;
pub mod perception;
pub mod prompt;
pub mod tool;
pub mod transport;

pub use backend::{
    BackendRegistry, LlmBackend, LlmRequest, LlmResponse, Message, MockBackend, ToolCall,
};
pub use cassette::{Cassette, RecordedResponse, ReplayTransport, Transport, TransportRequest};
pub use error::{AgentError, LlmError};
pub use memory::{LongTermStore, MemoryEntry, MemoryStore, NoopLongTermStore};
pub use perception::PerceptionSource;
pub use prompt::PromptRegistry;
pub use tool::{ErasedAdapter, ErasedTool, FnTool, Tool, ToolRegistry};
pub use transport::{parse_sse_chunk, SseByteStream, SseFrame, DEFAULT_FRAME_TIMEOUT};
