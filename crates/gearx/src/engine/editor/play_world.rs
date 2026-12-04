//! E1.8 — Play world: clone the editor scene into a throwaway runtime.
//!
//! Pressing F5 snapshots the authored scene into a fresh
//! [`EngineRuntime`] so game systems can run without touching the
//! editor world. Stopping drops the clone (and therefore all changes)
//! unless `keep_changes` is set.
//!
//! Only the editor-relevant components are copied; shared resources
//! such as `AtlasRegistry` are moved over by the caller around
//! [`PlayWorldManager::clone_from`] / [`PlayWorldManager::stop`].

use bevy_ecs::component::Component;
use bevy_ecs::prelude::*;

use crate::engine::ecs::components::{
    AabbComponent, AccelerationComponent, LifetimeComponent, NameComponent, SpriteComponent,
    VelocityComponent,
};
use crate::engine::ecs::{CameraComponent, MeshComponent, TransformComponent};
use crate::engine::runtime::EngineRuntime;

/// Marker for entities that stay in the editor and are never cloned
/// into play mode (gizmos, editor camera helpers, …).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditorOnly;

/// Owns the temporary play runtime.
pub struct PlayWorldManager {
    play: Option<EngineRuntime>,
    keep_changes: bool,
}

impl Default for PlayWorldManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayWorldManager {
    pub fn new() -> Self {
        Self {
            play: None,
            keep_changes: false,
        }
    }

    /// Clone `editor` into a new play runtime and return it.
    ///
    /// Entities tagged [`EditorOnly`] are skipped.
    pub fn clone_from(&mut self, editor: &World) -> &mut EngineRuntime {
        let mut world = World::new();
        copy_entities(editor, &mut world);
        self.play = Some(EngineRuntime::with_world(world, 1.0 / 60.0));
        self.play.as_mut().expect("just inserted")
    }

    pub fn runtime_mut(&mut self) -> Option<&mut EngineRuntime> {
        self.play.as_mut()
    }

    pub fn runtime(&self) -> Option<&EngineRuntime> {
        self.play.as_ref()
    }

    pub fn world(&self) -> Option<&World> {
        self.play.as_ref().map(|runtime| runtime.world())
    }

    pub fn is_active(&self) -> bool {
        self.play.is_some()
    }

    pub fn keep_changes(&self) -> bool {
        self.keep_changes
    }

    pub fn set_keep_changes(&mut self, keep: bool) {
        self.keep_changes = keep;
    }

    /// Copy the play world back into `editor` when `keep_changes` is set.
    /// Returns whether anything was applied.
    pub fn apply_to(&self, editor: &mut World) -> bool {
        if !self.keep_changes {
            return false;
        }
        let Some(runtime) = self.play.as_ref() else {
            return false;
        };
        replace_entities(runtime.world(), editor);
        true
    }

    /// Drop the play runtime, returning ownership (e.g. so the caller
    /// can move shared GPU resources back to the editor world).
    pub fn stop(&mut self) -> Option<EngineRuntime> {
        self.play.take()
    }
}

/// Replace every user entity in `dst` with a copy of `src`'s entities.
fn replace_entities(src: &World, dst: &mut World) {
    let to_despawn: Vec<Entity> = dst
        .iter_entities()
        .filter(is_play_entity)
        .map(|entity| entity.id())
        .collect();
    for entity in to_despawn {
        let _ = dst.despawn(entity);
    }
    copy_entities(src, dst);
}

/// Copy the editor-relevant components of every non-[`EditorOnly`]
/// entity from `src` into `dst`.
fn copy_entities(src: &World, dst: &mut World) {
    for entity in src.iter_entities() {
        if entity.get::<EditorOnly>().is_some() || !is_play_entity(&entity) {
            continue;
        }

        let mut target = dst.spawn_empty();
        if let Some(c) = entity.get::<NameComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<TransformComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<VelocityComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<AccelerationComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<AabbComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<LifetimeComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<SpriteComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<MeshComponent>() {
            target.insert(c.clone());
        }
        if let Some(c) = entity.get::<CameraComponent>() {
            target.insert(c.clone());
        }
    }
}

fn is_play_entity(entity: &EntityRef<'_>) -> bool {
    entity.get::<NameComponent>().is_some()
        || entity.get::<TransformComponent>().is_some()
        || entity.get::<VelocityComponent>().is_some()
        || entity.get::<AccelerationComponent>().is_some()
        || entity.get::<AabbComponent>().is_some()
        || entity.get::<LifetimeComponent>().is_some()
        || entity.get::<SpriteComponent>().is_some()
        || entity.get::<MeshComponent>().is_some()
        || entity.get::<CameraComponent>().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::scene::count_user_entities;
    use glam::Vec2;

    #[test]
    fn play_world_clones_editor_world() {
        let mut editor = World::new();
        editor.spawn(NameComponent("foo".into()));
        editor.spawn(NameComponent("bar".into()));

        let mut manager = PlayWorldManager::new();
        let play = manager.clone_from(&editor);
        assert_eq!(count_user_entities(play.world()), 2);
        assert!(manager.is_active());
    }

    #[test]
    fn play_world_excludes_editor_only() {
        let mut editor = World::new();
        editor.spawn(NameComponent("visible".into()));
        editor.spawn(EditorOnly);

        let mut manager = PlayWorldManager::new();
        let play = manager.clone_from(&editor);
        assert_eq!(count_user_entities(play.world()), 1);
    }

    #[test]
    fn play_world_copies_sprites() {
        let mut editor = World::new();
        editor.spawn((
            NameComponent("hero".into()),
            SpriteComponent::solid(Vec2::new(1.0, 2.0), Vec2::ONE, [1.0, 0.0, 0.0]),
        ));

        let mut manager = PlayWorldManager::new();
        manager.clone_from(&editor);
        let world = manager.world().unwrap();
        let sprite = world
            .iter_entities()
            .find_map(|entity| entity.get::<SpriteComponent>())
            .expect("sprite copied");
        assert_eq!(sprite.position(), Vec2::new(1.0, 2.0));
    }

    #[test]
    fn stop_destroys_play_world() {
        let mut editor = World::new();
        editor.spawn(NameComponent("foo".into()));

        let mut manager = PlayWorldManager::new();
        manager.clone_from(&editor);
        assert!(manager.stop().is_some());
        assert!(!manager.is_active());
        assert!(manager.world().is_none());
    }

    #[test]
    fn discard_changes_by_default() {
        let mut editor = World::new();
        editor.spawn(NameComponent("original".into()));

        let mut manager = PlayWorldManager::new();
        manager.clone_from(&editor);
        assert!(!manager.apply_to(&mut editor));

        let name = editor
            .iter_entities()
            .find_map(|entity| entity.get::<NameComponent>().cloned())
            .unwrap();
        assert_eq!(name.0, "original");
    }

    #[test]
    fn keep_changes_writes_back_to_editor() {
        let mut editor = World::new();
        editor.spawn(NameComponent("original".into()));

        let mut manager = PlayWorldManager::new();
        manager.clone_from(&editor);
        manager.set_keep_changes(true);

        // Simulate a gameplay change inside the play world.
        let play = manager.runtime_mut().unwrap().world_mut();
        let entity = play
            .iter_entities()
            .find(|entity| entity.get::<NameComponent>().is_some())
            .map(|entity| entity.id())
            .unwrap();
        play.get_mut::<NameComponent>(entity).unwrap().0 = "changed".into();

        assert!(manager.apply_to(&mut editor));
        let name = editor
            .iter_entities()
            .find_map(|entity| entity.get::<NameComponent>().cloned())
            .unwrap();
        assert_eq!(name.0, "changed");
    }
}
