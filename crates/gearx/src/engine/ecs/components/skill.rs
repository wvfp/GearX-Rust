//! Skill / cooldown abstraction.
//!
//! `SkillComponent` stores only the cooldown clock and a stable
//! skill identifier. The actual skill behaviour (effect, target
//! selection, cost, VFX hook) belongs in user-side `Module` impls
//! keyed off `SkillComponent::id` — the kernel does not pick
//! favourites like "fireball" or "dash".
//!
//! ## Use pattern
//!
//! ```ignore
//! fn cast_skill_system(
//!     mut q: Query<&mut SkillComponent>,
//!     input: Res<InputState>,
//!     // user-defined resource or component for skill definitions
//! ) {
//!     for mut skill in q.iter_mut() {
//!         if !skill.is_ready() { continue; }
//!         if !input.just_pressed(/* KeyCode bound to this skill */) { continue; }
//!         // user code: resolve `skill.id` against a registry, apply effect
//!         skill.trigger();
//!     }
//! }
//! ```

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

/// Cooldown clock for a single named skill.
///
/// The skill's behaviour is intentionally **not** stored on this
/// component — look it up in a user-defined registry by `id`.
#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkillComponent {
    /// Stable identifier (e.g. `"fireball"`, `"dash"`, `"heal"`).
    /// User-side registry maps this to the actual effect.
    pub id: String,
    /// Seconds remaining until the skill can be cast again. `0.0`
    /// means "ready".
    pub cooldown_remaining: f32,
    /// Seconds of cooldown imposed by [`Self::trigger`]. Must be
    /// non-negative.
    pub max_cooldown: f32,
}

impl SkillComponent {
    pub fn new(id: impl Into<String>, max_cooldown: f32) -> Self {
        Self {
            id: id.into(),
            cooldown_remaining: 0.0,
            max_cooldown: max_cooldown.max(0.0),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.cooldown_remaining <= 0.0
    }

    /// Restart the cooldown at `max_cooldown`. No-op if the skill
    /// was already on cooldown (i.e. cannot reduce an active cooldown).
    pub fn trigger(&mut self) {
        self.cooldown_remaining = self.cooldown_remaining.max(self.max_cooldown);
    }

    /// Advance the cooldown clock by `dt` seconds, clamped at 0.
    pub fn tick(&mut self, dt: f32) {
        self.cooldown_remaining = (self.cooldown_remaining - dt).max(0.0);
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_skill_is_ready() {
        let s = SkillComponent::new("dash", 1.5);
        assert!(s.is_ready());
        assert_eq!(s.id, "dash");
        assert_eq!(s.max_cooldown, 1.5);
    }

    #[test]
    fn trigger_arms_full_cooldown() {
        let mut s = SkillComponent::new("fireball", 3.0);
        s.trigger();
        assert!(!s.is_ready());
        assert_eq!(s.cooldown_remaining, 3.0);
    }

    #[test]
    fn tick_decrements_and_clamps_to_zero() {
        let mut s = SkillComponent::new("heal", 2.0);
        s.trigger();
        s.tick(0.5); // 2.0 -> 1.5
        assert!((s.cooldown_remaining - 1.5).abs() < 1e-5);
        s.tick(2.0); // 1.5 -> 0 (clamp)
        assert_eq!(s.cooldown_remaining, 0.0);
        assert!(s.is_ready());
    }

    #[test]
    fn negative_max_cooldown_is_clamped_to_zero() {
        let s = SkillComponent::new("broken", -1.0);
        assert_eq!(s.max_cooldown, 0.0);
        // Triggering a zero-cooldown skill keeps it ready.
        let mut s = SkillComponent::new("instant", 0.0);
        s.trigger();
        assert!(s.is_ready());
    }
}
