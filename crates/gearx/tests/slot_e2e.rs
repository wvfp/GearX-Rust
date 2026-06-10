//! End-to-end test of the `EquipmentComponent` + `EquipSlot` kernel.

use bevy_ecs::prelude::*;
use gearx::engine::ecs::components::{EquipSlot, EquipmentComponent};

#[test]
fn equip_and_unequip_round_trip() {
    let mut world = World::new();
    let hero = world.spawn_empty().id();
    let sword = world.spawn_empty().id();
    let shield = world.spawn_empty().id();

    world
        .entity_mut(hero)
        .insert(EquipmentComponent::new());

    // Equip main hand.
    world
        .entity_mut(hero)
        .get_mut::<EquipmentComponent>()
        .unwrap()
        .equip(EquipSlot::MainHand, sword);
    assert_eq!(
        world
            .entity(hero)
            .get::<EquipmentComponent>()
            .unwrap()
            .get(EquipSlot::MainHand),
        Some(sword)
    );

    // Swap: equip a shield in off-hand, then re-equip main hand and
    // verify the previous occupant comes back.
    world
        .entity_mut(hero)
        .get_mut::<EquipmentComponent>()
        .unwrap()
        .equip(EquipSlot::OffHand, shield);
    let prev = world
        .entity_mut(hero)
        .get_mut::<EquipmentComponent>()
        .unwrap()
        .equip(EquipSlot::MainHand, Entity::from_raw_u32(99).unwrap());
    assert_eq!(prev, Some(sword));
    assert!(world
        .entity(hero)
        .get::<EquipmentComponent>()
        .unwrap()
        .is_equipped(EquipSlot::OffHand));
}
