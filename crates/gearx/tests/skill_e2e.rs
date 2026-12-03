//! End-to-end test of the `SkillComponent` cooldown clock.

use bevy_ecs::prelude::*;
use gearx::engine::ecs::components::SkillComponent;

#[test]
fn skill_cooldown_progresses_then_clears() {
    let mut world = World::new();
    let entity = world.spawn(SkillComponent::new("dash", 1.0)).id();

    // Initial state: ready.
    assert!(world
        .entity(entity)
        .get::<SkillComponent>()
        .unwrap()
        .is_ready());

    // Trigger via mut query, then tick three times.
    world
        .entity_mut(entity)
        .get_mut::<SkillComponent>()
        .unwrap()
        .trigger();

    let skill = world.entity(entity).get::<SkillComponent>().unwrap();
    assert!(!skill.is_ready());
    assert!((skill.cooldown_remaining - 1.0).abs() < 1e-5);
    let _ = skill;

    // Two half-second ticks.
    for _ in 0..2 {
        let mut em = world.entity_mut(entity);
        let mut skill = em.get_mut::<SkillComponent>().unwrap();
        skill.tick(0.5);
    }

    let skill = world.entity(entity).get::<SkillComponent>().unwrap();
    assert_eq!(skill.cooldown_remaining, 0.0);
    assert!(skill.is_ready());
}

#[test]
fn multiple_skills_track_independent_cooldowns() {
    let mut world = World::new();
    let e1 = world.spawn(SkillComponent::new("fireball", 5.0)).id();
    let e2 = world.spawn(SkillComponent::new("dash", 0.5)).id();

    world
        .entity_mut(e1)
        .get_mut::<SkillComponent>()
        .unwrap()
        .trigger();
    // e2 stays ready.

    assert!(!world.entity(e1).get::<SkillComponent>().unwrap().is_ready());
    assert!(world.entity(e2).get::<SkillComponent>().unwrap().is_ready());
}
