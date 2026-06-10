//! E1.1 In-engine editor — top-level module.
//!
//! Hosts the `EditorApp` state machine and editor chrome modules.
//! Gated behind the `editor` feature (enabled by default).

pub mod app;
pub mod mode;
pub mod runtime;

pub use runtime::run_editor;
