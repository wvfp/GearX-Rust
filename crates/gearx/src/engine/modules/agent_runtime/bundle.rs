//! AgentBundle: bevy_ecs Bundle that brings up one Agent (spec §4.4).
//!
//! Lives in `modules/agent_runtime` (not kernel) because bevy_ecs is not a
//! kernel dep.

use std::sync::Arc;

use crate::engine::kernel::agent_core::memory::MemoryStore;
use bevy_ecs::prelude::*;

use super::id::AgentId;
use super::persona::Persona;
use super::state::AgentState;
use super::trigger::DecisionTrigger;

/// Handle to the agent's long-term memory (optional; if None, Agent uses
/// the engine-wide `MemoryStore` resource from the kernel).
#[derive(Component, Debug, Clone, Default)]
pub struct MemoryHandle {
    pub store: Option<Arc<MemoryStore>>,
}

#[derive(Debug, Clone)]
pub struct AgentBundle {
    pub id: AgentId,
    pub persona: Persona,
    pub state: AgentState,
    pub trigger: DecisionTrigger,
    pub memory_link: MemoryHandle,
}

impl AgentBundle {
    /// Convert this bundle into a tuple of components suitable for
    /// `World::spawn(...)`. Needed because `#[derive(Bundle)]` was removed
    /// in bevy 0.16+ — tuples are the canonical bundle form now.
    pub fn into_components(self) -> (AgentId, Persona, AgentState, DecisionTrigger, MemoryHandle) {
        (
            self.id,
            self.persona,
            self.state,
            self.trigger,
            self.memory_link,
        )
    }
}

impl Default for AgentBundle {
    fn default() -> Self {
        Self {
            id: AgentId::new("anon"),
            persona: Persona::default(),
            state: AgentState::Idle,
            trigger: DecisionTrigger::default(),
            memory_link: MemoryHandle::default(),
        }
    }
}

impl AgentBundle {
    pub fn new(id: AgentId, persona: Persona) -> Self {
        Self {
            id,
            persona,
            state: AgentState::Idle,
            trigger: DecisionTrigger::default(),
            memory_link: MemoryHandle::default(),
        }
    }
    pub fn with_trigger(mut self, t: DecisionTrigger) -> Self {
        self.trigger = t;
        self
    }
    pub fn with_memory(mut self, m: Arc<MemoryStore>) -> Self {
        self.memory_link = MemoryHandle { store: Some(m) };
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::MemoryStore;

    #[test]
    fn bundle_default_constructs() {
        let b = AgentBundle::default();
        assert!(b.state.is_idle());
    }

    #[test]
    fn bundle_with_memory() {
        let mem = Arc::new(MemoryStore::default());
        let b = AgentBundle::new(AgentId::new("a"), Persona::new("a")).with_memory(mem.clone());
        assert!(b.memory_link.store.is_some());
    }
}
