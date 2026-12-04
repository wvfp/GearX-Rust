//! E1.9 — undo / redo command stack.
//!
//! Every editor mutation that should be undoable is expressed as a
//! [`Command`]. The [`CommandStack`] runs `execute` immediately, keeps
//! the command for undo, and clears the redo stack on new edits.
//!
//! Kept free of egui so agent tools (E1.10) can push the same commands.

use bevy_ecs::component::Component;
use bevy_ecs::prelude::*;
use glam::Vec2;
use serde_json::Value;

use crate::engine::ecs::components::{
    AabbComponent, AccelerationComponent, LifetimeComponent, NameComponent, SpriteComponent,
    VelocityComponent,
};
use crate::engine::ecs::TransformComponent;
use crate::engine::editor::chrome::inspector::InspectorState;

/// Deferred editor mutation with an inverse.
///
/// `Sync` is required so a `CommandStack` can live inside a bevy `Resource`
/// (the Play-mode agent keeps one for its tool calls).
pub trait Command: Send + Sync {
    fn name(&self) -> &str;
    fn execute(&mut self, world: &mut World);
    fn undo(&mut self, world: &mut World);
}

/// Undo/redo stacks with a bounded history.
pub struct CommandStack {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
    limit: usize,
}

impl Default for CommandStack {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandStack {
    /// Default history length.
    pub const DEFAULT_LIMIT: usize = 128;

    pub fn new() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit: Self::DEFAULT_LIMIT,
        }
    }

    /// Run `command` against `world` and record it for undo.
    pub fn push(&mut self, mut command: Box<dyn Command>, world: &mut World) {
        command.execute(world);
        self.undo_stack.push(command);
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    /// Undo the most recent command. Returns `false` when empty.
    pub fn undo(&mut self, world: &mut World) -> bool {
        let Some(mut command) = self.undo_stack.pop() else {
            return false;
        };
        command.undo(world);
        self.redo_stack.push(command);
        true
    }

    /// Re-apply the most recently undone command. Returns `false` when
    /// there is nothing to redo.
    pub fn redo(&mut self, world: &mut World) -> bool {
        let Some(mut command) = self.redo_stack.pop() else {
            return false;
        };
        command.execute(world);
        self.undo_stack.push(command);
        true
    }

    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_count(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

/// A copy of the editor-relevant components of one entity.
#[derive(Debug, Clone, Default)]
pub struct EntitySnapshot {
    name: Option<NameComponent>,
    transform: Option<TransformComponent>,
    velocity: Option<VelocityComponent>,
    acceleration: Option<AccelerationComponent>,
    aabb: Option<AabbComponent>,
    lifetime: Option<LifetimeComponent>,
    sprite: Option<SpriteComponent>,
}

impl EntitySnapshot {
    pub fn capture(world: &World, entity: Entity) -> Option<Self> {
        let entity_ref = world.get_entity(entity).ok()?;
        let snapshot = Self {
            name: entity_ref.get::<NameComponent>().cloned(),
            transform: entity_ref.get::<TransformComponent>().cloned(),
            velocity: entity_ref.get::<VelocityComponent>().cloned(),
            acceleration: entity_ref.get::<AccelerationComponent>().cloned(),
            aabb: entity_ref.get::<AabbComponent>().cloned(),
            lifetime: entity_ref.get::<LifetimeComponent>().cloned(),
            sprite: entity_ref.get::<SpriteComponent>().cloned(),
        };
        let empty = snapshot.name.is_none()
            && snapshot.transform.is_none()
            && snapshot.velocity.is_none()
            && snapshot.acceleration.is_none()
            && snapshot.aabb.is_none()
            && snapshot.lifetime.is_none()
            && snapshot.sprite.is_none();
        (!empty).then_some(snapshot)
    }

    /// Re-spawn the snapshot as a new entity.
    pub fn restore(&self, world: &mut World) -> Entity {
        let mut entity = world.spawn_empty();
        if let Some(c) = &self.name {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.transform {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.velocity {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.acceleration {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.aabb {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.lifetime {
            entity.insert(c.clone());
        }
        if let Some(c) = &self.sprite {
            entity.insert(c.clone());
        }
        entity.id()
    }
}

/// Set one inspector field from JSON, capturing the previous value.
pub struct SetFieldCommand {
    entity: Entity,
    type_name: String,
    field: String,
    before: Value,
    after: Value,
}

impl SetFieldCommand {
    pub fn new(
        world: &World,
        entity: Entity,
        type_name: &str,
        field: &str,
        after: Value,
    ) -> Result<Self, String> {
        let before = InspectorState::get_field(world, entity, type_name, field)?;
        Ok(Self::with_before(entity, type_name, field, before, after))
    }

    /// Build from explicit values (used by live drag tools that already
    /// applied the new value while dragging).
    pub fn with_before(
        entity: Entity,
        type_name: &str,
        field: &str,
        before: Value,
        after: Value,
    ) -> Self {
        Self {
            entity,
            type_name: type_name.to_owned(),
            field: field.to_owned(),
            before,
            after,
        }
    }
}

impl Command for SetFieldCommand {
    fn name(&self) -> &str {
        "Set Field"
    }

    fn execute(&mut self, world: &mut World) {
        let _ = InspectorState::set_field(
            world,
            self.entity,
            &self.type_name,
            &self.field,
            self.after.clone(),
        );
    }

    fn undo(&mut self, world: &mut World) {
        let _ = InspectorState::set_field(
            world,
            self.entity,
            &self.type_name,
            &self.field,
            self.before.clone(),
        );
    }
}

/// Spawn a placeholder entity (used by asset drag-and-drop).
pub struct SpawnEntityCommand {
    name: String,
    position: Vec2,
    color: [f32; 3],
    spawned: Option<Entity>,
}

impl SpawnEntityCommand {
    pub fn new(name: impl Into<String>, position: Vec2, color: [f32; 3]) -> Self {
        Self {
            name: name.into(),
            position,
            color,
            spawned: None,
        }
    }

    pub fn from_asset(asset: &std::path::Path, position: Vec2) -> Self {
        let name = asset
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Asset");
        Self::new(name, position, [0.55, 0.65, 0.85])
    }

    /// Entity created by the most recent `execute`, if any.
    pub fn spawned(&self) -> Option<Entity> {
        self.spawned
    }
}

impl Command for SpawnEntityCommand {
    fn name(&self) -> &str {
        "Spawn Entity"
    }

    fn execute(&mut self, world: &mut World) {
        if let Some(entity) = self.spawned {
            if world.get_entity(entity).is_ok() {
                return;
            }
        }
        let entity = world
            .spawn((
                NameComponent(self.name.clone()),
                SpriteComponent::solid(self.position, Vec2::splat(1.0), self.color),
            ))
            .id();
        self.spawned = Some(entity);
    }

    fn undo(&mut self, world: &mut World) {
        if let Some(entity) = self.spawned.take() {
            let _ = world.despawn(entity);
        }
    }
}

/// Despawn an entity, keeping a snapshot for undo.
pub struct DespawnEntityCommand {
    entity: Entity,
    snapshot: Option<EntitySnapshot>,
}

impl DespawnEntityCommand {
    pub fn new(world: &World, entity: Entity) -> Self {
        Self {
            entity,
            snapshot: EntitySnapshot::capture(world, entity),
        }
    }
}

impl Command for DespawnEntityCommand {
    fn name(&self) -> &str {
        "Despawn Entity"
    }

    fn execute(&mut self, world: &mut World) {
        if self.snapshot.is_none() {
            self.snapshot = EntitySnapshot::capture(world, self.entity);
        }
        let _ = world.despawn(self.entity);
    }

    fn undo(&mut self, world: &mut World) {
        if let Some(snapshot) = &self.snapshot {
            self.entity = snapshot.restore(world);
        }
    }
}

/// Editor-only parent link (full hierarchy support arrives later).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParentComponent(pub Option<Entity>);

/// Re-parent an entity.
pub struct SetParentCommand {
    child: Entity,
    before: Option<Entity>,
    after: Option<Entity>,
}

impl SetParentCommand {
    pub fn new(world: &World, child: Entity, parent: Option<Entity>) -> Self {
        let before = world
            .get::<ParentComponent>(child)
            .map(|component| component.0)
            .unwrap_or(None);
        Self {
            child,
            before,
            after: parent,
        }
    }
}

impl Command for SetParentCommand {
    fn name(&self) -> &str {
        "Set Parent"
    }

    fn execute(&mut self, world: &mut World) {
        if let Ok(mut child) = world.get_entity_mut(self.child) {
            child.insert(ParentComponent(self.after));
        }
    }

    fn undo(&mut self, world: &mut World) {
        if let Ok(mut child) = world.get_entity_mut(self.child) {
            child.insert(ParentComponent(self.before));
        }
    }
}

/// Rename an entity.
pub struct SetEntityNameCommand {
    entity: Entity,
    before: Option<NameComponent>,
    after: NameComponent,
}

impl SetEntityNameCommand {
    pub fn new(world: &World, entity: Entity, name: impl Into<String>) -> Self {
        Self {
            entity,
            before: world.get::<NameComponent>(entity).cloned(),
            after: NameComponent(name.into()),
        }
    }
}

impl Command for SetEntityNameCommand {
    fn name(&self) -> &str {
        "Set Entity Name"
    }

    fn execute(&mut self, world: &mut World) {
        if let Ok(mut entity) = world.get_entity_mut(self.entity) {
            entity.insert(self.after.clone());
        }
    }

    fn undo(&mut self, world: &mut World) {
        if let Ok(mut entity) = world.get_entity_mut(self.entity) {
            match &self.before {
                Some(name) => {
                    entity.insert(name.clone());
                }
                None => {
                    entity.remove::<NameComponent>();
                }
            }
        }
    }
}

/// Replace an entity's sprite (e.g. switching the atlas region).
pub struct SetSpriteRegionCommand {
    entity: Entity,
    before: Option<SpriteComponent>,
    after: SpriteComponent,
}

impl SetSpriteRegionCommand {
    pub fn new(world: &World, entity: Entity, after: SpriteComponent) -> Self {
        Self {
            entity,
            before: world.get::<SpriteComponent>(entity).cloned(),
            after,
        }
    }
}

impl Command for SetSpriteRegionCommand {
    fn name(&self) -> &str {
        "Set Sprite Region"
    }

    fn execute(&mut self, world: &mut World) {
        if let Ok(mut entity) = world.get_entity_mut(self.entity) {
            entity.insert(self.after.clone());
        }
    }

    fn undo(&mut self, world: &mut World) {
        if let Ok(mut entity) = world.get_entity_mut(self.entity) {
            match &self.before {
                Some(sprite) => {
                    entity.insert(sprite.clone());
                }
                None => {
                    entity.remove::<SpriteComponent>();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::render::atlas::{AtlasId, AtlasRegion};
    use std::sync::{Arc, Mutex};

    /// Test double that records executions in a shared log.
    struct TestCommand {
        name: String,
        log: Arc<Mutex<Vec<&'static str>>>,
    }

    impl TestCommand {
        fn new(name: &str) -> Self {
            Self {
                name: name.to_owned(),
                log: Arc::new(Mutex::new(Vec::new())),
            }
        }
    }

    impl Command for TestCommand {
        fn name(&self) -> &str {
            &self.name
        }

        fn execute(&mut self, _world: &mut World) {
            self.log.lock().unwrap().push("execute");
        }

        fn undo(&mut self, _world: &mut World) {
            self.log.lock().unwrap().push("undo");
        }
    }

    #[test]
    fn command_stack_push_and_undo() {
        let mut world = World::new();
        let mut stack = CommandStack::new();
        stack.push(Box::new(TestCommand::new("set translation")), &mut world);
        assert_eq!(stack.undo_count(), 1);
        assert!(stack.undo(&mut world));
        assert_eq!(stack.undo_count(), 0);
        assert_eq!(stack.redo_count(), 1);
    }

    #[test]
    fn command_stack_redo() {
        let mut world = World::new();
        let mut stack = CommandStack::new();
        stack.push(Box::new(TestCommand::new("x")), &mut world);
        stack.undo(&mut world);
        assert!(stack.redo(&mut world));
        assert_eq!(stack.undo_count(), 1);
        assert_eq!(stack.redo_count(), 0);
    }

    #[test]
    fn command_stack_new_edit_clears_redo() {
        let mut world = World::new();
        let mut stack = CommandStack::new();
        stack.push(Box::new(TestCommand::new("a")), &mut world);
        stack.undo(&mut world);
        stack.push(Box::new(TestCommand::new("b")), &mut world);
        assert_eq!(stack.redo_count(), 0);
    }

    #[test]
    fn set_field_command_undoes_transform() {
        let mut world = World::new();
        let entity = world.spawn(TransformComponent::default()).id();
        let mut stack = CommandStack::new();

        let command = SetFieldCommand::new(
            &world,
            entity,
            "TransformComponent",
            "translation",
            serde_json::json!([4.0, 5.0, 0.0]),
        )
        .unwrap();
        stack.push(Box::new(command), &mut world);
        assert_eq!(
            world.get::<TransformComponent>(entity).unwrap().translation,
            glam::Vec3::new(4.0, 5.0, 0.0)
        );

        stack.undo(&mut world);
        assert_eq!(
            world.get::<TransformComponent>(entity).unwrap().translation,
            glam::Vec3::ZERO
        );
    }

    #[test]
    fn spawn_entity_command_undo_despawns() {
        let mut world = World::new();
        let mut stack = CommandStack::new();
        stack.push(
            Box::new(SpawnEntityCommand::new(
                "enemy",
                Vec2::new(1.0, 2.0),
                [1.0, 0.0, 0.0],
            )),
            &mut world,
        );
        assert_eq!(crate::engine::scene::count_user_entities(&world), 1);
        stack.undo(&mut world);
        assert_eq!(crate::engine::scene::count_user_entities(&world), 0);
    }

    #[test]
    fn despawn_entity_command_undo_restores() {
        let mut world = World::new();
        let entity = world
            .spawn((
                NameComponent("hero".into()),
                SpriteComponent::solid(Vec2::ZERO, Vec2::ONE, [0.0, 1.0, 0.0]),
            ))
            .id();
        let mut stack = CommandStack::new();
        stack.push(
            Box::new(DespawnEntityCommand::new(&world, entity)),
            &mut world,
        );
        assert!(world.get_entity(entity).is_err());

        stack.undo(&mut world);
        let restored = world
            .iter_entities()
            .find_map(|e| e.get::<NameComponent>().cloned())
            .expect("entity restored");
        assert_eq!(restored.0, "hero");
    }

    #[test]
    fn set_parent_command_sets_and_restores() {
        let mut world = World::new();
        let parent = world.spawn(NameComponent("parent".into())).id();
        let child = world.spawn(NameComponent("child".into())).id();
        let mut stack = CommandStack::new();

        stack.push(
            Box::new(SetParentCommand::new(&world, child, Some(parent))),
            &mut world,
        );
        assert_eq!(world.get::<ParentComponent>(child).unwrap().0, Some(parent));

        stack.undo(&mut world);
        assert_eq!(world.get::<ParentComponent>(child).unwrap().0, None);
    }

    #[test]
    fn set_entity_name_command_renames() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("before".into())).id();
        let mut stack = CommandStack::new();

        stack.push(
            Box::new(SetEntityNameCommand::new(&world, entity, "after")),
            &mut world,
        );
        assert_eq!(world.get::<NameComponent>(entity).unwrap().0, "after");

        stack.undo(&mut world);
        assert_eq!(world.get::<NameComponent>(entity).unwrap().0, "before");
    }

    #[test]
    fn set_sprite_region_command_swaps_sprite() {
        let mut world = World::new();
        let entity = world.spawn(SpriteComponent::default()).id();
        let region = AtlasRegion::full(AtlasId(2), (16, 16));
        let textured = SpriteComponent::textured(Vec2::new(3.0, 4.0), Vec2::ONE, region);

        let mut stack = CommandStack::new();
        stack.push(
            Box::new(SetSpriteRegionCommand::new(&world, entity, textured)),
            &mut world,
        );
        assert!(matches!(
            world.get::<SpriteComponent>(entity).unwrap(),
            SpriteComponent::Textured { .. }
        ));

        stack.undo(&mut world);
        assert!(matches!(
            world.get::<SpriteComponent>(entity).unwrap(),
            SpriteComponent::Solid { .. }
        ));
    }
}
