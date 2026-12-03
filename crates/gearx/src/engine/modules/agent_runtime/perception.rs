//! EcsPerception: snapshot of the world as the Agent sees it (spec §4.3).

use std::collections::VecDeque;

use crate::engine::modules::agent_runtime::id::AgentId;
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub entity: u32,
    pub label: String,
    pub position: Option<Vec3>,
    pub distance: f32,
}

#[derive(Debug, Clone)]
pub struct EventRecord {
    pub kind: String,
    pub payload: String,
}

#[derive(Debug, Clone)]
pub struct Perception {
    pub agent_id: AgentId,
    pub position: Option<Vec3>,
    pub nearby_entities: Vec<EntitySnapshot>,
    pub recent_events: VecDeque<EventRecord>,
    pub world_summary: String,
}

impl Default for Perception {
    fn default() -> Self {
        Self {
            agent_id: AgentId::new("anonymous"),
            position: None,
            nearby_entities: Vec::new(),
            recent_events: VecDeque::new(),
            world_summary: String::new(),
        }
    }
}

/// v0.1 perception: just returns a minimal snapshot. v0.2+ will query
/// bevy_ecs for nearby entities and event history.
pub struct EcsPerception;

impl EcsPerception {
    pub fn snapshot(
        agent_id: AgentId,
        position: Option<Vec3>,
        world_summary: impl Into<String>,
    ) -> Perception {
        Perception {
            agent_id,
            position,
            nearby_entities: Vec::new(),
            recent_events: VecDeque::new(),
            world_summary: world_summary.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_perception() {
        let p = Perception::default();
        assert_eq!(p.agent_id.as_str(), "anonymous");
        assert!(p.position.is_none());
        assert!(p.nearby_entities.is_empty());
    }

    #[test]
    fn snapshot_includes_position_and_summary() {
        let p = EcsPerception::snapshot(
            AgentId::new("a1"),
            Some(Vec3::new(1.0, 2.0, 3.0)),
            "world has 3 entities",
        );
        assert_eq!(p.position, Some(Vec3::new(1.0, 2.0, 3.0)));
        assert_eq!(p.world_summary, "world has 3 entities");
    }
}
