//! WASM Module loader (Plan 5).
//!
//! Loads `*.wasm` files from a watched directory, validates their
//! `gearx.manifest` custom section, instantiates them with a
//! permission-gated host import set, and adapts them to the kernel's
//! `Module` trait.
//!
//! See `docs/superpowers/specs/2026-06-08-wasm-module-loader-design.md`.

pub mod manifest;
pub mod instance;
pub mod module;
pub mod loader;

pub use manifest::{WasmModuleManifest, WasmLoadError, MANIFEST_SECTION_NAME};
pub use instance::WasmInstance;
pub use module::WasmModule;
pub use loader::WasmModuleLoader;
