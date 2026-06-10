//! RenderModule: wraps the existing `engine::render` (wgpu-backed) types
//! behind the kernel `Module` trait.

use std::sync::OnceLock;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest,
};
use semver::Version;

pub const MODULE_ID: &str = "gearx/render_wgpu";

pub struct RenderModule;

impl Module for RenderModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId_const(MODULE_ID),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "RenderModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "RenderModule uninstalled");
        Ok(())
    }
}

pub use crate::engine::render as render;
