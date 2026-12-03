//! AgentId: stable, human-readable identifier for an Agent entity.

use bevy_ecs::prelude::*;
use std::fmt;

#[derive(Component, Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AgentId(pub String);

impl AgentId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let id = AgentId::new("npc.guide");
        assert_eq!(id.as_str(), "npc.guide");
        assert_eq!(id.to_string(), "npc.guide");
    }
}
