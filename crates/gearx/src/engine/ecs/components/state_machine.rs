//! Generic state-machine component.
//!
//! `StateMachine<S>` is parameterised over the state type `S`.
//! The kernel does **not** ship any state enum — user-side modules
//! define their own (e.g. `enum PlayerState { Idle, Run, Attack,
//! Hit, Dead }`) and the engine treats them opaquely.
//!
//! ## Why a generic struct?
//!
//! Different games need radically different state graphs
//! (platformer / fighting / RPG / RTS). The kernel's job is to:
//!
//! 1. Remember the current state, the previous state, and how long
//!    the entity has been in the current state.
//! 2. Detect edge transitions (`previous != current`).
//!
//! Transition rules ("if HP <= 0 then transition to Dead") are
//! user-side `System` code, not kernel logic.
//!
//! ## Becoming a Component
//!
//! The kernel ships a blanket impl: `impl<S: Component> Component
//! for StateMachine<S>`. To use it as a bevy_ecs component, the
//! user-side state enum just needs to `#[derive(Component)]`:
//!
//! ```ignore
//! use bevy_ecs::prelude::*;
//! use gearx::engine::ecs::components::StateMachine;
//!
//! #[derive(Component, Clone, PartialEq)]
//! enum PlayerState { Idle, Run, Attack, Hit, Dead }
//!
//! // `StateMachine<PlayerState>` is now a bevy_ecs Component
//! // — usable in `Query<&mut StateMachine<PlayerState>>` etc.
//! ```

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

/// A generic state-machine record. Auto-impls `Component` for any
/// `S: Component` — see the module docs.
#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[cfg_attr(feature = "editor", reflect(from_reflect = false))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StateMachine<S> {
    /// Current state.
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub current: S,
    /// Previous state, or `None` on the very first frame.
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub previous: Option<S>,
    /// Seconds spent in `current`. Reset to 0 on every transition.
    pub elapsed: f32,
}

// Blanket Component impl: orphan rule is satisfied because
// `StateMachine` is local. The user only needs to make `S`
// `Component` (e.g. via `#[derive(Component)]` on a state enum).
//
// `STORAGE_TYPE` is set to `Table` to match the layout bevy would
// pick for a derive-`Component` struct of the same shape; v0.1 has
// no reason to force `SparseSet` for the kernel-defined state.
impl<S: Component> Component for StateMachine<S> {
    const STORAGE_TYPE: bevy_ecs::component::StorageType = bevy_ecs::component::StorageType::Table;
    type Mutability = bevy_ecs::component::Mutable;
}

impl<S: Clone + PartialEq> StateMachine<S> {
    /// Start in `initial` with no recorded previous state.
    pub fn new(initial: S) -> Self {
        Self {
            current: initial,
            previous: None,
            elapsed: 0.0,
        }
    }

    /// Transition to `next`. No-op if `next == current`. Records
    /// the previous state and resets `elapsed`.
    pub fn set(&mut self, next: S) {
        if next != self.current {
            self.previous = Some(std::mem::replace(&mut self.current, next));
            self.elapsed = 0.0;
        }
    }

    /// Advance the in-state timer by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.elapsed += dt;
    }

    /// True if the previous frame was in a different state. Useful
    /// for "on-enter" effects (VFX, audio cues) that should fire
    /// exactly once per transition.
    pub fn just_transitioned(&self) -> bool {
        self.previous.as_ref() != Some(&self.current) && self.elapsed.abs() < f32::EPSILON
    }
}

// ---------------------------------------------------------------------------
// Unit tests (use a tiny private state enum so the tests are
// kernel-internal and don't need a user-defined type.)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum DummyState {
        A,
        B,
    }

    #[test]
    fn new_starts_in_initial_with_no_previous() {
        let m = StateMachine::new(DummyState::A);
        assert_eq!(m.current, DummyState::A);
        assert_eq!(m.previous, None);
        assert_eq!(m.elapsed, 0.0);
    }

    #[test]
    fn set_records_previous_and_resets_elapsed() {
        let mut m = StateMachine::new(DummyState::A);
        m.tick(0.5);
        m.set(DummyState::B);
        assert_eq!(m.current, DummyState::B);
        assert_eq!(m.previous, Some(DummyState::A));
        assert_eq!(m.elapsed, 0.0);
        assert!(m.just_transitioned());
    }

    #[test]
    fn set_to_same_state_is_noop() {
        let mut m = StateMachine::new(DummyState::A);
        m.tick(0.25);
        m.set(DummyState::A);
        assert_eq!(m.previous, None); // unchanged
        assert!((m.elapsed - 0.25).abs() < 1e-5); // unchanged
    }

    #[test]
    fn tick_advances_elapsed() {
        let mut m = StateMachine::new(DummyState::A);
        m.tick(1.0);
        m.tick(2.5);
        assert!((m.elapsed - 3.5).abs() < 1e-5);
    }
}
