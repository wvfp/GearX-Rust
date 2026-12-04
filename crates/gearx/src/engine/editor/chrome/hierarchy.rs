//! E1.5 — Hierarchy panel: scene tree extraction, rendering, selection.
//!
//! The tree is flat for now (parent/child relations land later); every
//! authoring-relevant entity is listed once, sorted by display name.
//! Selection lives in [`SelectionResource`]; `Delete` despawns the
//! selected entity.

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use egui::Ui;

use crate::engine::ecs::components::{NameComponent, SpriteComponent};
use crate::engine::ecs::{CameraComponent, TransformComponent};
use crate::engine::editor::commands::{CommandStack, DespawnEntityCommand};
use crate::engine::editor::selection::SelectionResource;

/// Snapshot of the entities shown in the Hierarchy panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hierarchy {
    roots: Vec<Entity>,
}

impl Hierarchy {
    /// Collect every scene entity, sorted by display name.
    ///
    /// Bevy allocates an implicit "resource entity" that hosts the
    /// `Resources` table; it has none of the scene components below, so
    /// the filter naturally excludes it.
    pub fn extract(world: &World) -> Self {
        let mut roots: Vec<Entity> = world
            .iter_entities()
            .filter(is_scene_entity)
            .map(|e| e.id())
            .collect();
        roots.sort_by_key(|e| entity_label(world, *e).to_lowercase());
        Self { roots }
    }

    pub fn roots(&self) -> &[Entity] {
        &self.roots
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.roots.contains(&entity)
    }
}

/// Display name used in the hierarchy (falls back to the raw entity id).
pub fn entity_label(world: &World, entity: Entity) -> String {
    world
        .get::<NameComponent>(entity)
        .map(|name| name.0.clone())
        .unwrap_or_else(|| format!("Entity {}", entity.index_u32()))
}

fn is_scene_entity(entity: &bevy_ecs::world::EntityRef<'_>) -> bool {
    entity.get::<NameComponent>().is_some()
        || entity.get::<TransformComponent>().is_some()
        || entity.get::<SpriteComponent>().is_some()
        || entity.get::<CameraComponent>().is_some()
}

/// Select `entity` (single selection for now; multi-select lands later).
pub fn on_tree_click(entity: Entity, selection: &mut SelectionResource) {
    selection.select(Some(entity));
}

/// Despawn the selected entity and clear the selection.
pub fn despawn_selected(world: &mut World, selection: &mut SelectionResource) {
    if let Some(entity) = selection.selected() {
        let _ = world.despawn(entity);
    }
    selection.select(None);
}

/// Despawn the selected entity through the undo stack.
pub fn despawn_selected_via_command(
    world: &mut World,
    selection: &mut SelectionResource,
    commands: &mut CommandStack,
) {
    if let Some(entity) = selection.selected() {
        commands.push(Box::new(DespawnEntityCommand::new(world, entity)), world);
    }
    selection.select(None);
}

/// Render the hierarchy list and apply click / Delete interactions.
pub fn render_hierarchy(
    ui: &mut Ui,
    world: &mut World,
    selection: &mut SelectionResource,
    commands: &mut CommandStack,
) {
    let tree = Hierarchy::extract(world);
    if tree.roots().is_empty() {
        ui.label("No entities in the scene.");
        return;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for &entity in tree.roots() {
                let label = entity_label(world, entity);
                let selected = selection.selected() == Some(entity);
                if ui.selectable_label(selected, label).clicked() {
                    on_tree_click(entity, selection);
                }
            }
        });

    // Ignore Delete while a text field has focus (e.g. renaming an entity).
    if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
        despawn_selected_via_command(world, selection, commands);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchy_extracts_scene_entities() {
        let mut world = World::new();
        let a = world.spawn(NameComponent("foo".into())).id();
        let b = world.spawn(NameComponent("bar".into())).id();
        let tree = Hierarchy::extract(&world);
        assert_eq!(tree.roots().len(), 2);
        assert!(tree.contains(a));
        assert!(tree.contains(b));
    }

    #[test]
    fn hierarchy_sorts_by_name() {
        let mut world = World::new();
        world.spawn(NameComponent("banana".into()));
        world.spawn(NameComponent("aardvark".into()));
        let tree = Hierarchy::extract(&world);
        let names: Vec<_> = tree
            .roots()
            .iter()
            .map(|e| entity_label(&world, *e))
            .collect();
        assert_eq!(names, vec!["aardvark", "banana"]);
    }

    #[test]
    fn hierarchy_click_selects_entity() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("foo".into())).id();
        let mut selection = SelectionResource::new();
        on_tree_click(entity, &mut selection);
        assert_eq!(selection.selected(), Some(entity));
    }

    #[test]
    fn hierarchy_del_despawns_selected() {
        let mut world = World::new();
        let entity = world.spawn(NameComponent("foo".into())).id();
        let mut selection = SelectionResource::new();
        selection.select(Some(entity));
        despawn_selected(&mut world, &mut selection);
        assert!(world.get_entity(entity).is_err());
        assert!(selection.selected().is_none());
    }

    #[test]
    fn entity_label_falls_back_to_id() {
        let mut world = World::new();
        let entity = world.spawn(TransformComponent::default()).id();
        assert_eq!(
            entity_label(&world, entity),
            format!("Entity {}", entity.index_u32())
        );
    }
}
