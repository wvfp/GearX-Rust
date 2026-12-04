//! Scene serialization (RON format).
//!
//! See [`Scene`] for the top-level type. Save / load live in the
//! sibling `save` and `load` modules. Schema-version migration lives
//! in [`migrator`].

mod load;
mod migrator;
mod save;
mod types;

pub use load::{apply_to_world, load, load_from_string};
pub use migrator::{migrate_to_current, CURRENT_SCHEMA_VERSION};
pub use save::{save, save_to_string};
pub use types::{ComponentEntry, EntityData, Scene, SceneError, SCENE_FORMAT_VERSION};

/// Count user-spawned entities in the world. Bevy >= 0.16 allocates
/// an implicit "resource entity" that hosts the `Resources` table —
/// it has no user components, so this filter excludes it. M2.6: used
/// by `GearXEngine::sync_last_engine_state` and the e2e tests.
pub fn count_user_entities(world: &bevy_ecs::prelude::World) -> usize {
    use crate::engine::ecs::components::SpriteComponent;
    use crate::engine::ecs::{
        AabbComponent, AccelerationComponent, CameraComponent, LifetimeComponent, MeshComponent,
        NameComponent, TransformComponent, VelocityComponent,
    };
    world
        .iter_entities()
        .filter(|e| {
            e.get::<TransformComponent>().is_some()
                || e.get::<VelocityComponent>().is_some()
                || e.get::<AccelerationComponent>().is_some()
                || e.get::<LifetimeComponent>().is_some()
                || e.get::<AabbComponent>().is_some()
                || e.get::<NameComponent>().is_some()
                || e.get::<MeshComponent>().is_some()
                || e.get::<CameraComponent>().is_some()
                || e.get::<SpriteComponent>().is_some()
        })
        .count()
}
