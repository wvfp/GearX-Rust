//! `Render2dModule` — registers the CPU half of the 2D pipeline.
//!
//! R1 only wires the animation advance system + atlas registry into
//! `Update`. The GPU extract / prepare / queue path arrives with R2 and
//! will register into `FramePhase::Extract` / `FramePhase::Render`.

use std::sync::OnceLock;

use smallvec::SmallVec;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest};
use crate::engine::runtime::{FramePhase, RuntimeBuilder};

use super::animation::animation_advance_system;
use super::atlas::AtlasRegistry;

pub struct Render2dModule;

static MANIFEST: OnceLock<ModuleManifest> = OnceLock::new();

impl Module for Render2dModule {
    fn manifest(&self) -> &ModuleManifest {
        MANIFEST.get_or_init(|| ModuleManifest {
            id: ModuleId_const("gearx/render_2d"),
            version: "0.1.0".parse().expect("valid version"),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }

    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        Ok(())
    }

    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        Ok(())
    }

    fn register(&self, builder: &mut RuntimeBuilder<'_>) {
        builder.insert_resource(AtlasRegistry::default());
        builder.add_systems(FramePhase::Update, animation_advance_system);
    }
}
