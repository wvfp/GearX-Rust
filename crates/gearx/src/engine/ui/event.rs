//! UI events emitted by the input layer and consumed by the
//! [`super::AppStateMachine`] or business logic.

use bevy_ecs::prelude::*;

/// `Entity` is re-exported from `bevy_ecs` to avoid forcing every
/// caller to also import the prelude.
pub use bevy_ecs::entity::Entity;

/// UI events are runtime-only (emitted by the input layer, consumed
/// by the state machine). They never need to be serialized to disk,
/// and `bevy_ecs::Entity` doesn't implement `Serialize` / `Deserialize`
/// / `Default`, so we keep the enum plain.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    /// Primary mouse button pressed on the entity's rect.
    Click { entity: Entity },
    /// Cursor entered / left the entity's rect.
    Hover { entity: Entity, entered: bool },
    /// Slider value changed (already clamped 0..=1).
    ValueChange { entity: Entity, value: f32 },
}

/// Append-only queue drained once per frame by the event consumer.
#[derive(Resource, Default, Debug)]
pub struct UiEventQueue {
    pub events: Vec<UiEvent>,
}

impl UiEventQueue {
    pub fn push(&mut self, ev: UiEvent) {
        self.events.push(ev);
    }

    pub fn drain(&mut self) -> std::vec::Drain<'_, UiEvent> {
        self.events.drain(..)
    }
}
