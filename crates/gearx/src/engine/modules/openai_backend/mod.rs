//! OpenAI-compatible HTTP LLM backend (Plan 2).
//!
//! Implements the `LlmBackend` trait on top of the OpenAI `/v1/chat/completions`
//! HTTP+SSE protocol. Covers OpenAI, DeepSeek, TogetherAI, Cerebras, and any
//! other OpenAI-compatible deployment.
//!
//! Architecture mirrors OpenNoval's four-axis decomposition:
//!   - `protocol` — request body + stream state machine
//!   - `endpoint` — `baseURL` + `path` (configurable)
//!   - `auth`     — Bearer token
//!   - `framing`  — SSE (provided by `kernel::agent_core::transport`)

pub mod protocol;
pub mod endpoint;
pub mod auth;
pub mod backend;
pub mod retry;
pub mod transport;

use std::sync::OnceLock;

use semver::Version;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId, ModuleId_const, ModuleManifest, Permission,
};

pub const MODULE_ID: &str = "gearx/openai_backend";

pub struct OpenAIBackendModule;

impl Module for OpenAIBackendModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId_const(MODULE_ID),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: {
                let mut p = SmallVec::new();
                p.push(Permission::Network);
                p
            },
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "OpenAIBackendModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "OpenAIBackendModule uninstalled");
        Ok(())
    }
}
