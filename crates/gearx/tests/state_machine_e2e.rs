//! End-to-end test of the generic `StateMachine<S>` component.
//!
//! Demonstrates the user-side pattern: derive `Component` on a
//! state enum, then `StateMachine<MyState>` is automatically a
//! bevy_ecs component (via the kernel's blanket impl).

use bevy_ecs::prelude::*;
use gearx::engine::ecs::components::StateMachine;

#[derive(Component, Clone, Debug, PartialEq)]
enum PlayerState {
    Idle,
    Run,
    Attack,
}

#[test]
fn state_machine_drives_through_full_lifecycle() {
    let mut world = World::new();
    let hero = world.spawn(StateMachine::new(PlayerState::Idle)).id();

    // Tick + transition Idle → Run. Use two-step `let` to avoid
    // the temporary-`EntityMut` borrow trap.
    {
        let mut em = world.entity_mut(hero);
        let mut sm = em.get_mut::<StateMachine<PlayerState>>().unwrap();
        sm.tick(0.25);
        sm.set(PlayerState::Run);
    }
    let sm = world
        .entity(hero)
        .get::<StateMachine<PlayerState>>()
        .unwrap();
    assert_eq!(sm.current, PlayerState::Run);
    assert_eq!(sm.previous, Some(PlayerState::Idle));
    assert_eq!(sm.elapsed, 0.0);
    assert!(sm.just_transitioned());

    // Tick in Run for 1.5s then transition to Attack.
    {
        let mut em = world.entity_mut(hero);
        let mut sm = em.get_mut::<StateMachine<PlayerState>>().unwrap();
        sm.tick(1.5);
        assert!((sm.elapsed - 1.5).abs() < 1e-5);
        sm.set(PlayerState::Attack);
    }
    let sm = world
        .entity(hero)
        .get::<StateMachine<PlayerState>>()
        .unwrap();
    assert_eq!(sm.current, PlayerState::Attack);
    assert_eq!(sm.previous, Some(PlayerState::Run));
    assert_eq!(sm.elapsed, 0.0);
}

#[test]
fn transitioning_to_same_state_is_observable_noop() {
    let mut world = World::new();
    let hero = world.spawn(StateMachine::new(PlayerState::Idle)).id();

    {
        let mut em = world.entity_mut(hero);
        let mut sm = em.get_mut::<StateMachine<PlayerState>>().unwrap();
        sm.set(PlayerState::Idle);
    }

    let sm = world
        .entity(hero)
        .get::<StateMachine<PlayerState>>()
        .unwrap();
    assert_eq!(sm.previous, None);
    assert_eq!(sm.elapsed, 0.0);
}
