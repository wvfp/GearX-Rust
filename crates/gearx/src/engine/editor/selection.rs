//! E1.5 — editor selection state.
//!
//! Kept outside the ECS world as an editor-only resource so play mode
//! (E1.8) can clone the world without carrying selection along.

use bevy_ecs::entity::Entity;

/// The entity currently selected in the editor, if any.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SelectionResource(pub Option<Entity>);

impl SelectionResource {
    pub fn new() -> Self {
        Self(None)
    }

    pub fn selected(&self) -> Option<Entity> {
        self.0
    }

    pub fn select(&mut self, entity: Option<Entity>) {
        self.0 = entity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_resource_starts_empty() {
        let s = SelectionResource::new();
        assert!(s.selected().is_none());
    }

    #[test]
    fn selection_resource_updates() {
        let entity = Entity::from_raw_u32(42).unwrap();
        let mut s = SelectionResource::new();
        s.select(Some(entity));
        assert_eq!(s.selected(), Some(entity));
    }

    #[test]
    fn selection_resource_can_be_cleared() {
        let entity = Entity::from_raw_u32(7).unwrap();
        let mut s = SelectionResource::new();
        s.select(Some(entity));
        s.select(None);
        assert!(s.selected().is_none());
    }
}
