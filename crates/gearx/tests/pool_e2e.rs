//! End-to-end test of the generic `Pool` component.

use bevy_ecs::prelude::*;
use gearx::engine::ecs::components::Pool;

#[test]
fn pool_survives_spawn_and_query() {
    let mut world = World::new();
    let entity = world.spawn(Pool::new(100.0, 1.0)).id();

    let pool = world
        .query::<&Pool>()
        .get(&world, entity)
        .expect("entity has Pool");
    assert_eq!(pool.current, 100.0);
    assert_eq!(pool.max, 100.0);
    assert!(pool.is_full());
}

#[test]
fn apply_clamps_observable_from_fresh_query() {
    let mut world = World::new();
    let entity = world.spawn(Pool::new(50.0, 0.0)).id();

    {
        let mut q = world.query::<&mut Pool>();
        let mut pool = q.get_mut(&mut world, entity).unwrap();
        pool.apply(-200.0); // lethal
    }

    let pool = world.query::<&Pool>().get(&world, entity).unwrap();
    assert!(pool.is_empty());
    assert_eq!(pool.current, 0.0);

    // Heal back via a fresh query.
    {
        let mut q = world.query::<&mut Pool>();
        q.get_mut(&mut world, entity).unwrap().apply(75.0);
    }
    let pool = world.query::<&Pool>().get(&world, entity).unwrap();
    assert_eq!(pool.current, 50.0); // clamped to max
}
