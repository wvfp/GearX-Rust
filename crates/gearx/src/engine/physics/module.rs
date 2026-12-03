//! `PhysicsModule` — installs the 2D physics systems into the runtime's
//! `FixedUpdate` phase.

use std::sync::OnceLock;

use bevy_ecs::schedule::IntoScheduleConfigs;
use smallvec::SmallVec;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest};
use crate::engine::runtime::{FramePhase, RuntimeBuilder};

use super::systems::{physics_fixed_step, physics_sync_ecs_to_rapier, physics_sync_rapier_to_ecs};
use super::world::{CollisionEvents, PhysicsWorld};

pub struct PhysicsModule;

static MANIFEST: OnceLock<ModuleManifest> = OnceLock::new();

impl Module for PhysicsModule {
    fn manifest(&self) -> &ModuleManifest {
        MANIFEST.get_or_init(|| ModuleManifest {
            id: ModuleId_const("gearx/physics"),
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
        builder.insert_resource(PhysicsWorld::new());
        builder.insert_resource(CollisionEvents::default());
        // FixedUpdate runs once per fixed tick, so the step system
        // must not accumulate frame time itself.
        builder.add_systems(
            FramePhase::FixedUpdate,
            (
                physics_sync_ecs_to_rapier,
                physics_fixed_step,
                physics_sync_rapier_to_ecs,
            )
                .chain(),
        );
    }
}
