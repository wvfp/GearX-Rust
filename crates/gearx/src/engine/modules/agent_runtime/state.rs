//! AgentState: state machine with a Disabled soft state (spec §4.5).

use bevy_ecs::prelude::*;
use std::time::Instant;

#[derive(Component, Debug, Clone, Default)]
pub enum AgentState {
    #[default]
    Idle,
    Thinking {
        ticket_id: Option<uuid::Uuid>,
    },
    Acting {
        tool: String,
        started: Instant,
    },
    Cooldown {
        until: Instant,
    },
    Disabled {
        reason: DisableReason,
        recoverable: bool,
    },
}

#[derive(Component, Debug, Clone)]
pub enum DisableReason {
    AuthFailed(String),
    QuotaExceeded { resets_at: Instant },
    SuspendedByUser,
}

impl AgentState {
    pub fn is_idle(&self) -> bool {
        matches!(self, AgentState::Idle)
    }
    pub fn is_thinking(&self) -> bool {
        matches!(self, AgentState::Thinking { .. })
    }
    pub fn is_acting(&self) -> bool {
        matches!(self, AgentState::Acting { .. })
    }
    pub fn is_cooldown(&self) -> bool {
        matches!(self, AgentState::Cooldown { .. })
    }
    pub fn is_disabled(&self) -> bool {
        matches!(self, AgentState::Disabled { .. })
    }

    /// If the Agent is in Cooldown and the deadline has passed, transition to Idle.
    pub fn tick_cooldown(self, now: Instant) -> Self {
        if let AgentState::Cooldown { until } = &self {
            if now >= *until {
                return AgentState::Idle;
            }
        }
        self
    }

    /// If the Agent is Disabled with a recoverable QuotaExceeded that has elapsed, recover.
    pub fn health_check(self, now: Instant) -> Self {
        if let AgentState::Disabled {
            reason: DisableReason::QuotaExceeded { resets_at },
            recoverable: true,
        } = &self
        {
            if now >= *resets_at {
                return AgentState::Idle;
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn default_is_idle() {
        assert!(AgentState::default().is_idle());
    }

    #[test]
    fn tick_cooldown_transitions_to_idle() {
        let now = Instant::now();
        let s = AgentState::Cooldown { until: now };
        assert!(s.tick_cooldown(now + Duration::from_secs(1)).is_idle());
    }

    #[test]
    fn tick_cooldown_keeps_active_when_not_elapsed() {
        let now = Instant::now();
        let s = AgentState::Cooldown {
            until: now + Duration::from_secs(5),
        };
        assert!(s.tick_cooldown(now).is_cooldown());
    }

    #[test]
    fn quota_recovery_works() {
        let now = Instant::now();
        let s = AgentState::Disabled {
            reason: DisableReason::QuotaExceeded { resets_at: now },
            recoverable: true,
        };
        assert!(s.health_check(now + Duration::from_secs(1)).is_idle());
    }

    #[test]
    fn auth_failed_does_not_recover() {
        let now = Instant::now();
        let s = AgentState::Disabled {
            reason: DisableReason::AuthFailed("bad key".into()),
            recoverable: false,
        };
        assert!(s.health_check(now + Duration::from_secs(60)).is_disabled());
    }
}
