//! DecisionTrigger: when should an Agent re-evaluate its decision?

use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;

/// Default polling interval (spec §7).
pub const DEFAULT_INTERVAL: Duration = Duration::from_millis(2000);
/// Default cooldown after an event-driven re-eval (spec §7).
pub const DEFAULT_EVENT_COOLDOWN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum EventKind {
    #[default]
    None,
    DamageTaken,
    PlayerSpoken,
    ItemReceived,
    QuestCompleted,
    Custom(String),
}

#[derive(Component, Debug, Clone)]
pub struct DecisionTrigger {
    pub interval: Duration,
    pub on_events: Vec<EventKind>,
    pub cooldown_after_event: Duration,
    pub last_decided: Option<Instant>,
    pub last_event_at: Option<Instant>,
}

impl Default for DecisionTrigger {
    fn default() -> Self {
        Self {
            interval: DEFAULT_INTERVAL,
            on_events: Vec::new(),
            cooldown_after_event: DEFAULT_EVENT_COOLDOWN,
            last_decided: None,
            last_event_at: None,
        }
    }
}

impl DecisionTrigger {
    pub fn with_interval(mut self, d: Duration) -> Self {
        self.interval = d;
        self
    }
    pub fn on(mut self, ev: EventKind) -> Self {
        self.on_events.push(ev);
        self
    }
    pub fn with_event_cooldown(mut self, d: Duration) -> Self {
        self.cooldown_after_event = d;
        self
    }

    /// Did an event of a watched kind just fire? (Caller records the new last_event_at.)
    pub fn event_fired(&mut self, ev: &EventKind, now: Instant) -> bool {
        if self.on_events.contains(ev) {
            self.last_event_at = Some(now);
            true
        } else {
            false
        }
    }

    /// Should the Agent fire a new decision now?
    pub fn should_fire(&self, now: Instant) -> bool {
        // Interval check
        let interval_due = match self.last_decided {
            None => true,
            Some(t) => now.duration_since(t) >= self.interval,
        };
        if interval_due {
            return true;
        }
        // Event check (must respect cooldown_after_event)
        if let Some(t) = self.last_event_at {
            if now.duration_since(t) >= self.cooldown_after_event {
                return true;
            }
        }
        false
    }

    pub fn mark_decided(&mut self, now: Instant) {
        self.last_decided = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_fires_immediately_when_no_last_decided() {
        let t = DecisionTrigger::default();
        assert!(t.should_fire(Instant::now()));
    }

    #[test]
    fn interval_blocks_recent_decisions() {
        let now = Instant::now();
        let mut t = DecisionTrigger::default();
        t.mark_decided(now);
        assert!(!t.should_fire(now));
        assert!(t.should_fire(now + DEFAULT_INTERVAL));
    }

    #[test]
    fn event_can_force_fire() {
        let now = Instant::now();
        let mut t = DecisionTrigger::default().on(EventKind::PlayerSpoken);
        t.mark_decided(now);
        assert!(!t.should_fire(now));
        t.event_fired(&EventKind::PlayerSpoken, now);
        // cooldown 0.5s
        assert!(!t.should_fire(now));
        assert!(t.should_fire(now + DEFAULT_EVENT_COOLDOWN));
    }
}
