//! Anthropic Messages API backend (Plan 3).
//!
//! Four-axis decomposition reused from Plan 2:
//!   - `protocol` — `/v1/messages` body + `content` block stream
//!   - `endpoint` — `https://api.anthropic.com/v1/messages`
//!   - `auth`     — `x-api-key` header + `anthropic-version` header
//!   - `framing`  — SSE, parsed by `AnthropicAccumulator`

pub mod protocol;
pub mod endpoint;
pub mod auth;
pub mod backend;

use std::sync::OnceLock;

use semver::Version;
use smallvec::SmallVec;

use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId, ModuleId_const, ModuleManifest, Permission,
};

pub const MODULE_ID: &str = "gearx/anthropic_backend";

pub struct AnthropicBackendModule;

impl Module for AnthropicBackendModule {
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
        tracing::info!(module = MODULE_ID, "AnthropicBackendModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!(module = MODULE_ID, "AnthropicBackendModule uninstalled");
        Ok(())
    }
}
