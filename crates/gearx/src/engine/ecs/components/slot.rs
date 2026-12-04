//! Equipment slot abstraction.
//!
//! v0.1 ships a fixed set of slot kinds (`Head`, `Chest`, `MainHand`,
//! `OffHand`, `Accessory1`, `Accessory2`) and a generic
//! `EquipmentComponent` that maps slots to the entity currently
//! holding the slot. The kernel does **not** enforce which item
//! type goes in which slot — that validation belongs in user-side
//! `Module` impls (e.g. an RPG module can refuse to put a helmet in
//! `MainHand`).
//!
//! ## Why a fixed enum and not a trait?
//!
//! A trait would let user modules declare custom slot kinds
//! (`PirateHook`, `MechanicalWing`), but at the cost of every
//! downstream system having to be generic over the slot type. The
//! fixed enum keeps the engine non-generic; modules that need a
//! niche slot can add their own marker component on the item entity
//! without changing `EquipmentComponent`.

use bevy_ecs::prelude::*;
use std::collections::HashMap;

/// The set of equipment slots the kernel knows about.
///
/// Add new variants here **only** if the new slot is universally
/// applicable (e.g. `Back` in many RPGs). Domain-specific slots
/// should be modelled as a marker component on the item entity.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum EquipSlot {
    Head,
    Chest,
    MainHand,
    OffHand,
    Accessory1,
    Accessory2,
}

/// A map of slot → entity currently occupying the slot.
///
/// Multiple slot entries may point at the same entity (e.g. a
/// two-handed weapon filling both `MainHand` and `OffHand`); the
/// kernel does not enforce uniqueness.
///
/// v0.1 deliberately does **not** derive `Serialize` / `Deserialize`:
/// `bevy_ecs::entity::Entity` has no serde impl without the upstream
/// `serde` feature, and entity IDs are not stable across scene
/// reloads anyway. User-side modules that need to persist equipment
/// should look up entity IDs through a `NameComponent` / asset handle
/// table after scene load.
#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct EquipmentComponent {
    // `EquipSlot` / `Entity` are not registered with bevy_reflect; the
    // inspector shows the slot count and leaves deep editing to tools.
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub slots: HashMap<EquipSlot, Entity>,
}

impl EquipmentComponent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Equip `item` in `slot`. Returns the previously-equipped item
    /// entity, if any, so the caller can decide what to do with it
    /// (drop to inventory, swap, destroy, ...).
    pub fn equip(&mut self, slot: EquipSlot, item: Entity) -> Option<Entity> {
        self.slots.insert(slot, item)
    }

    /// Remove whatever is in `slot` and return it.
    pub fn unequip(&mut self, slot: EquipSlot) -> Option<Entity> {
        self.slots.remove(&slot)
    }

    pub fn get(&self, slot: EquipSlot) -> Option<Entity> {
        self.slots.get(&slot).copied()
    }

    pub fn is_equipped(&self, slot: EquipSlot) -> bool {
        self.slots.contains_key(&slot)
    }

    pub fn occupied_slots(&self) -> impl Iterator<Item = EquipSlot> + '_ {
        self.slots.keys().copied()
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_equipment_has_no_slots() {
        let eq = EquipmentComponent::new();
        assert!(eq.get(EquipSlot::MainHand).is_none());
        assert!(!eq.is_equipped(EquipSlot::Head));
        assert_eq!(eq.occupied_slots().count(), 0);
    }

    #[test]
    fn equip_returns_previous_occupant() {
        let mut eq = EquipmentComponent::new();
        let placeholder = Entity::from_raw_u32(1).unwrap();
        let replacement = Entity::from_raw_u32(2).unwrap();
        assert_eq!(eq.equip(EquipSlot::MainHand, placeholder), None);
        assert_eq!(
            eq.equip(EquipSlot::MainHand, replacement),
            Some(placeholder)
        );
        assert_eq!(eq.get(EquipSlot::MainHand), Some(replacement));
    }

    #[test]
    fn unequip_clears_slot() {
        let mut eq = EquipmentComponent::new();
        let item = Entity::from_raw_u32(7).unwrap();
        eq.equip(EquipSlot::Head, item);
        assert_eq!(eq.unequip(EquipSlot::Head), Some(item));
        assert!(!eq.is_equipped(EquipSlot::Head));
        // Unequipping an empty slot returns None.
        assert_eq!(eq.unequip(EquipSlot::Head), None);
    }

    #[test]
    fn multiple_slots_track_independently() {
        let mut eq = EquipmentComponent::new();
        let sword = Entity::from_raw_u32(10).unwrap();
        let helm = Entity::from_raw_u32(11).unwrap();
        eq.equip(EquipSlot::MainHand, sword);
        eq.equip(EquipSlot::Head, helm);
        assert_eq!(eq.get(EquipSlot::MainHand), Some(sword));
        assert_eq!(eq.get(EquipSlot::Head), Some(helm));
        assert_eq!(eq.occupied_slots().count(), 2);
    }
}
