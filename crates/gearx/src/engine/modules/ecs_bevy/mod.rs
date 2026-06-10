//! EcsBevyModule: wraps the existing `engine::ecs` (bevy_ecs-backed) types
//! behind the kernel `Module` trait. Today this is a thin re-export shell;
//! future plans can replace bevy_ecs with another scheduler by swapping this
//! module out.

use std::sync::OnceLock;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest,
};
use semver::Version;

/// Module id and version for the built-in ECS module.
pub const MODULE_ID: &str = "gearx/ecs_bevy";

pub struct EcsBevyModule;

impl Module for EcsBevyModule {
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
        tracing::info!(module = MODULE_ID, "EcsBevyModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "EcsBevyModule uninstalled");
        Ok(())
    }
}

// Re-export key bevy_ecs + engine::ecs types so consumers of the module
// have a single, stable import path.
pub use crate::engine::ecs as ecs;
pub use bevy_ecs::prelude::*;
