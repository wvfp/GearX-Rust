//! NoopModule: a Module that does nothing. Proves the kernel + Module pattern
//! works end-to-end. Replaced in Plan 1 by real modules.

use std::sync::OnceLock;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest,
};
use crate::engine::kernel::agent_core::tool::ToolRegistry;

pub struct NoopModule;

impl Module for NoopModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId_const("gearx/noop"),
            version: semver::Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!("NoopModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!("NoopModule uninstalled");
        Ok(())
    }
}

/// Helper to ensure the unused import stays in scope if the file shrinks.
#[allow(dead_code)]
fn _ensure_tool_registry_in_scope(_: &ToolRegistry) {}
