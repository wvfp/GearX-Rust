//! E1 In-engine editor — top-level module.
//!
//! Hosts the `EditorApp` state machine, the 5-region dock layout and
//! the viewport. Gated behind the `editor` feature (enabled by default).

pub mod agent;
pub mod app;
pub mod asset_editors;
pub mod chrome;
pub mod commands;
pub mod docking;
pub mod fonts;
pub mod mode;
pub mod play_agent;
pub mod play_world;
pub mod runtime;
pub mod selection;
pub mod tools;

pub use runtime::run_editor;
