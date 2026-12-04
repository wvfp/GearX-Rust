//! Generic bounded numeric pool.
//!
//! Use for HP, MP, stamina, ammo, energy, focus, sanity, oxygen,
//! temperature, hunger, currency, reputation, ... — any game-logic
//! value with a cap and a per-second regen rate.
//!
//! ## Design boundary
//!
//! The kernel ships `Pool` as a single, domain-agnostic building
//! block. **Domain-specific pools** (e.g. `PlayerHealth { hp, mp }`)
//! belong in user-side `Module` impls that wrap or compose `Pool` —
//! the kernel does not pick favourites.
//!
//! ## Conventions
//!
//! - `current` and `max` are `f32` to support fractional regen per
//!   frame (e.g. "1.5 MP recovered per 0.5s").
//! - `apply` always **clamps** to `[0, max]` — no overheal, no
//!   "lethal blow" leakage below zero.
//! - `is_empty` and `is_full` are convenience predicates; `ratio`
//!   returns `0.0` when `max <= 0` (uninitialised state) so the UI
//!   never NaNs out.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

/// A bounded numeric pool with per-second regeneration.
#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    /// Current value. Clamped to `[0, max]` by [`Pool::apply`].
    pub current: f32,
    /// Upper bound. Mutating this in place is allowed but `apply`
    /// will clamp `current` accordingly.
    pub max: f32,
    /// Per-second regeneration rate. May be negative for "drain"
    /// pools (e.g. hunger increasing over time when `current` is
    /// the "fullness" axis).
    pub regen_per_sec: f32,
}

impl Pool {
    /// Build a pool that starts full and regens at `regen_per_sec`.
    pub fn new(max: f32, regen_per_sec: f32) -> Self {
        Self {
            current: max,
            max,
            regen_per_sec,
        }
    }

    /// Add (or subtract) `delta` to `current`, clamping to `[0, max]`.
    pub fn apply(&mut self, delta: f32) {
        self.current = (self.current + delta).clamp(0.0, self.max);
    }

    /// Advance the regen clock by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.apply(self.regen_per_sec * dt);
    }

    pub fn is_empty(&self) -> bool {
        self.current <= 0.0
    }

    pub fn is_full(&self) -> bool {
        self.current >= self.max
    }

    /// `current / max` in `[0, 1]`. Returns `0.0` if `max <= 0`.
    pub fn ratio(&self) -> f32 {
        if self.max <= 0.0 {
            0.0
        } else {
            self.current / self.max
        }
    }
}

impl Default for Pool {
    /// A zero-capacity, zero-regen pool. Useful as a placeholder;
    /// real entities should call `Pool::new` explicitly.
    fn default() -> Self {
        Self {
            current: 0.0,
            max: 0.0,
            regen_per_sec: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_full() {
        let p = Pool::new(100.0, 1.0);
        assert_eq!(p.current, 100.0);
        assert_eq!(p.max, 100.0);
        assert!(p.is_full());
        assert!(!p.is_empty());
    }

    #[test]
    fn apply_clamps_damage_to_zero() {
        let mut p = Pool::new(100.0, 0.0);
        p.apply(-150.0);
        assert_eq!(p.current, 0.0);
        assert!(p.is_empty());
    }

    #[test]
    fn apply_clamps_heal_to_max() {
        let mut p = Pool::new(100.0, 0.0);
        p.apply(-30.0); // current = 70
        p.apply(50.0); // would be 120, clamped
        assert_eq!(p.current, 100.0);
    }

    #[test]
    fn tick_advances_regen_and_clamps() {
        let mut p = Pool::new(100.0, 10.0);
        p.apply(-50.0); // current = 50
        p.tick(3.0); // +30 -> 80
        assert!((p.current - 80.0).abs() < 1e-5);
        p.tick(10.0); // +100 -> 100 (clamp)
        assert_eq!(p.current, 100.0);
    }

    #[test]
    fn ratio_handles_zero_max() {
        let p = Pool::default();
        assert_eq!(p.ratio(), 0.0);
        let mut p = Pool::new(100.0, 0.0);
        p.apply(-50.0);
        assert!((p.ratio() - 0.5).abs() < 1e-5);
    }
}
