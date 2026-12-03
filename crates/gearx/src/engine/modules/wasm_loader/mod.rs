//! WASM Module loader (Plan 5).
//!
//! Loads `*.wasm` files from a watched directory, validates their
//! `gearx.manifest` custom section, instantiates them with a
//! permission-gated host import set, and adapts them to the kernel's
//! `Module` trait.
//!
//! See `docs/superpowers/specs/2026-06-08-wasm-module-loader-design.md`.

pub mod instance;
pub mod loader;
pub mod manifest;
pub mod module;

pub use instance::WasmInstance;
pub use loader::WasmModuleLoader;
pub use manifest::{WasmLoadError, WasmModuleManifest, MANIFEST_SECTION_NAME};
pub use module::WasmModule;
