//! Save an `ecs::World` snapshot to RON.

use std::fs;
use std::path::Path;

use bevy_ecs::prelude::*;
use bevy_ecs::world::EntityRef;

use crate::engine::ecs::components::SpriteComponent;
use crate::engine::ecs::{
    AabbComponent, AccelerationComponent, CameraComponent, LifetimeComponent, MeshComponent,
    NameComponent, TransformComponent, VelocityComponent,
};

use super::migrator::CURRENT_SCHEMA_VERSION;
use super::types::{ComponentEntry, EntityData, Scene};

/// Serialize a `World` snapshot to a RON string.
///
/// `name` is the human-readable scene label (e.g. `"main"`). Component
/// values are read-only-borrowed from the world; mutating systems should
/// not run while this is in progress.
///
/// **Note (bevy_ecs ≥ 0.16):** `World::iter_entities()` now also yields
/// the implicit "resource entity" Bevy allocates for the
/// `Resources` table. That entity has no user components, so we filter
/// it out by skipping entries whose `ComponentEntry` list is empty.
pub fn save_to_string(world: &World, name: &str) -> Result<String, super::types::SceneError> {
    let mut entities = Vec::new();
    for entity_ref in world.iter_entities() {
        let data = extract_entity(entity_ref);
        if !data.components.is_empty() {
            entities.push(data);
        }
    }
    let scene = Scene {
        version: CURRENT_SCHEMA_VERSION,
        name: name.to_string(),
        entities,
    };
    let pretty = ron::ser::PrettyConfig::default()
        .new_line("\n".to_string())
        .indentor("  ".to_string());
    Ok(ron::ser::to_string_pretty(&scene, pretty)?)
}

/// Save a `World` snapshot to a RON file at `path`.
pub fn save(
    world: &World,
    name: &str,
    path: impl AsRef<Path>,
) -> Result<(), super::types::SceneError> {
    let s = save_to_string(world, name)?;
    fs::write(path, s)?;
    Ok(())
}

/// Read every registered component off an `EntityRef` and produce an
/// `EntityData` with one `ComponentEntry` per component that exists.
///
/// The order of `components` is fixed (Transform → Velocity → ... →
/// Camera → Sprite) so that two saves of the same world produce
/// identical RON.
fn extract_entity(entity_ref: EntityRef<'_>) -> EntityData {
    let mut data = EntityData::default();
    if let Some(c) = entity_ref.get::<TransformComponent>() {
        data.components.push(ComponentEntry::Transform(c.clone()));
    }
    if let Some(c) = entity_ref.get::<VelocityComponent>() {
        data.components.push(ComponentEntry::Velocity(c.clone()));
    }
    if let Some(c) = entity_ref.get::<AccelerationComponent>() {
        data.components
            .push(ComponentEntry::Acceleration(c.clone()));
    }
    if let Some(c) = entity_ref.get::<LifetimeComponent>() {
        data.components.push(ComponentEntry::Lifetime(c.clone()));
    }
    if let Some(c) = entity_ref.get::<AabbComponent>() {
        data.components.push(ComponentEntry::Aabb(c.clone()));
    }
    if let Some(c) = entity_ref.get::<NameComponent>() {
        data.components.push(ComponentEntry::Name(c.clone()));
    }
    if let Some(c) = entity_ref.get::<MeshComponent>() {
        data.components.push(ComponentEntry::Mesh(c.clone()));
    }
    if let Some(c) = entity_ref.get::<CameraComponent>() {
        data.components.push(ComponentEntry::Camera(c.clone()));
    }
    if let Some(c) = entity_ref.get::<SpriteComponent>() {
        data.components.push(ComponentEntry::Sprite(c.clone()));
    }
    data
}
