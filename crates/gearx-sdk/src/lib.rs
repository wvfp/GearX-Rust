//! Authoring SDK for gearx WASM modules.
//!
//! Pair with a `build.rs` that calls `gearx_sdk::builder::inject_via_build_script()`
//! and a `manifest.toml` describing your module's id, version, tools,
//! permissions and dependencies.

pub use gearx_kernel_types::{
    Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec, WasmModuleManifest,
};
pub use gearx_sdk_macros::tool;

pub mod manifest;
pub mod host;
pub mod builder;

pub use manifest::{ManifestBuilder, parse_manifest_toml};
pub use builder::{inject_manifest, inject_via_build_script, read_manifest_from_wasm, list_exports};
