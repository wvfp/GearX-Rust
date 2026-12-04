//! Load an RON scene file back into a `World`.

use std::fs;
use std::path::Path;

use bevy_ecs::prelude::*;

#[allow(unused_imports)]
use crate::engine::ecs::components::SpriteComponent;
#[allow(unused_imports)]
use crate::engine::ecs::{
    AabbComponent, AccelerationComponent, CameraComponent, LifetimeComponent, NameComponent,
    TransformComponent, VelocityComponent,
};

use super::migrator::{migrate_to_current, CURRENT_SCHEMA_VERSION};
use super::types::{ComponentEntry, Scene, SceneError, SCENE_FORMAT_VERSION};

/// Parse a RON string into a `Scene`. Does NOT touch any `World`.
///
/// Applies the migrator chain so callers always get a
/// `CURRENT_SCHEMA_VERSION`-shaped scene, regardless of the on-disk
/// version.
pub fn load_from_string(ron_str: &str) -> Result<Scene, SceneError> {
    let raw: Scene = ron::from_str(ron_str)?;
    // Reject future versions with a typed error so callers see the
    // actual `found` value.
    if raw.version > CURRENT_SCHEMA_VERSION {
        return Err(SceneError::UnsupportedVersion {
            found: raw.version,
            max: SCENE_FORMAT_VERSION,
        });
    }
    migrate_to_current(raw).map_err(|_| SceneError::UnsupportedVersion {
        found: 0,
        max: SCENE_FORMAT_VERSION,
    })
}

/// Read a RON scene file from disk and parse it.
pub fn load(path: impl AsRef<Path>) -> Result<Scene, SceneError> {
    let s = fs::read_to_string(path)?;
    load_from_string(&s)
}

/// Apply a parsed `Scene` to a `World`:
///
/// 1. Despawn every existing **user** entity (entities that carry at
///    least one of our 8 registered components). Bevy >= 0.16 allocates
///    an implicit "resource entity" that we must NOT despawn, otherwise
///    the `Resources` table is invalidated and any later `entity_cmd`
///    insert into a recycled slot fails with "Entity despawned".
/// 2. Spawn one entity per `EntityData`, inserting each `ComponentEntry`.
///
/// Components that fail to insert (e.g. malformed data) are silently
/// skipped in v0.1. A future version will surface these as `SceneError`.
pub fn apply_to_world(world: &mut World, scene: &Scene) {
    // v0.1: full clear of user entities. We collect IDs first, then
    // despawn — despawning during iteration would invalidate the
    // EntityRef cursor in bevy_ecs 0.16+.
    //
    // We filter to entities that carry at least one of our 8 user
    // components; this excludes Bevy's resource entity (which has no
    // user components) and any other internal entities.
    let to_despawn: Vec<Entity> = world
        .iter_entities()
        .filter(|e| {
            e.get::<TransformComponent>().is_some()
                || e.get::<VelocityComponent>().is_some()
                || e.get::<AccelerationComponent>().is_some()
                || e.get::<LifetimeComponent>().is_some()
                || e.get::<AabbComponent>().is_some()
                || e.get::<NameComponent>().is_some()
                || e.get::<CameraComponent>().is_some()
                || e.get::<SpriteComponent>().is_some()
        })
        .map(|e| e.id())
        .collect();
    for e in to_despawn {
        world.despawn(e);
    }

    for entity_data in &scene.entities {
        let mut entity_cmd = world.spawn_empty();
        for entry in &entity_data.components {
            match entry {
                ComponentEntry::Transform(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Velocity(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Acceleration(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Lifetime(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Aabb(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Name(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Mesh(_) => {
                    // Legacy v2 mesh; the migrator drops these before
                    // `apply_to_world` is reached.
                }
                ComponentEntry::Camera(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Sprite(c) => {
                    entity_cmd.insert(c.clone());
                }
            }
        }
    }
}
