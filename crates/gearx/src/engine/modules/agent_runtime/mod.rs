//! AgentRuntimeModule: owns the bevy_ecs-dependent Agent types.

use std::sync::OnceLock;
use smallvec::SmallVec;
use semver::Version;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest,
};

pub mod id;
pub mod persona;
pub mod state;
pub mod trigger;
pub mod ticket;
pub mod perception;
pub mod bundle;

pub use id::AgentId;
pub use persona::Persona;
pub use state::{AgentState, DisableReason};
pub use trigger::{DecisionTrigger, EventKind, DEFAULT_INTERVAL, DEFAULT_EVENT_COOLDOWN};
pub use ticket::{DecisionTicket, TicketId};
pub use perception::{Perception, EntitySnapshot, EventRecord, EcsPerception};
pub use bundle::{AgentBundle, MemoryHandle};

pub const MODULE_ID: &str = "gearx/agent_runtime";

pub struct AgentRuntimeModule;

impl Module for AgentRuntimeModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId_const(MODULE_ID),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "AgentRuntimeModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "AgentRuntimeModule uninstalled");
        Ok(())
    }
}
