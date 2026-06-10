//! Load an RON scene file back into a `World`.

use std::fs;
use std::path::Path;

use bevy_ecs::prelude::*;

// `ComponentEntry::*` patterns below reference these types via the
// enum, but the type names themselves are not bound to a local name.
// `#[allow(unused_imports)]` is the cleanest fix because re-naming
// to `_` would shadow inside the match arms.
#[allow(unused_imports)]
use crate::engine::ecs::{CameraComponent, MeshComponent, TransformComponent};

use super::types::{ComponentEntry, Scene, SceneError, SCENE_FORMAT_VERSION};

/// Parse a RON string into a `Scene`. Does NOT touch any `World`.
pub fn load_from_string(ron_str: &str) -> Result<Scene, SceneError> {
    let scene: Scene = ron::from_str(ron_str)?;
    if scene.version > SCENE_FORMAT_VERSION {
        return Err(SceneError::UnsupportedVersion {
            found: scene.version,
            max: SCENE_FORMAT_VERSION,
        });
    }
    Ok(scene)
}

/// Read a RON scene file from disk and parse it.
pub fn load(path: impl AsRef<Path>) -> Result<Scene, SceneError> {
    let s = fs::read_to_string(path)?;
    load_from_string(&s)
}

/// Apply a parsed `Scene` to a `World`:
///
/// 1. Despawn every existing entity (the world is treated as empty after
///    this point — v0.1 is full-scene load only).
/// 2. Spawn one entity per `EntityData`, inserting each `ComponentEntry`.
///
/// Components that fail to insert (e.g. malformed data) are silently
/// skipped in v0.1. A future version will surface these as `SceneError`.
pub fn apply_to_world(world: &mut World, scene: &Scene) {
    // v0.1: full clear. We despawn every entity (including the ones
    // Bevy inserts implicitly for resources, if any).
    let to_despawn: Vec<Entity> = world.iter_entities().map(|e| e.id()).collect();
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
                ComponentEntry::Mesh(c) => {
                    entity_cmd.insert(c.clone());
                }
                ComponentEntry::Camera(c) => {
                    entity_cmd.insert(c.clone());
                }
            }
        }
    }
}
