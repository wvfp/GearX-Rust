//! Module trait, HostEnv, ModuleRegistry, ModuleManifest.
//!
//! The kernel's public surface for the Module system. Concrete implementations
//! live in `engine::modules::*` as `impl Module`.

use semver::Version;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::Arc;
use thiserror::Error;
use tracing::Span;

use crate::engine::kernel::agent_core::tool::ToolRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;

// ---------------------------------------------------------------------------
// ModuleId and SemVer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModuleId(String);

impl ModuleId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ModuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type SemVer = Version;

// ---------------------------------------------------------------------------
// ModuleManifest
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    /// Tools this module registers on install.
    pub tools: SmallVec<[ToolSpec; 4]>,
    /// Permissions required to install this module.
    pub permissions: SmallVec<[Permission; 4]>,
    /// Dependencies on other modules (by ModuleId).
    pub depends_on: SmallVec<[ModuleId; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema describing the tool's arguments.
    pub schema: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    ReadSource,
    WriteSource,
    Network,
    WorldRead,
    WorldWrite,
    ProcessExec,
}

// ---------------------------------------------------------------------------
// Module trait and HostEnv
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ModuleError {
    #[error("module '{0}' already installed")]
    AlreadyInstalled(ModuleId),
    #[error("module '{0}' not found")]
    NotFound(ModuleId),
    #[error("install failed: {0}")]
    InstallFailed(String),
    #[error("uninstall failed: {0}")]
    UninstallFailed(String),
    #[error("missing dependency: module '{0}' requires '{1}'")]
    MissingDependency(ModuleId, ModuleId),
}

/// The core trait that every Module implements.
///
/// A Module registers Tools, Backends, Memory stores, or Prompt templates
/// when `install` is called, and releases them on `uninstall`.
///
/// Modules must be idempotent: calling `uninstall` twice is a no-op.
pub trait Module: Send + Sync {
    fn manifest(&self) -> &ModuleManifest;
    fn install(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError>;
    fn uninstall(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError>;
}

/// The context a Module sees during install/uninstall.
///
/// Modules may not retain references to fields in HostEnv beyond the
/// install/uninstall call.
pub struct HostEnv<'a> {
    pub tools: &'a mut ToolRegistry,
    pub backends: &'a mut BackendRegistry,
    pub memory: &'a MemoryStore,
    pub prompt: &'a mut PromptRegistry,
    pub log: &'a Span,
    /// World access (deferred to Plan 1; v0.1 we don't have a real World yet)
    pub world_seed: u64,
}

impl<'a> HostEnv<'a> {
    pub fn new(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
        log: &'a Span,
    ) -> Self {
        Self { tools, backends, memory, prompt, log, world_seed: 0 }
    }
}

// ---------------------------------------------------------------------------
// ModuleRegistry
// ---------------------------------------------------------------------------

pub struct ModuleRegistry {
    modules: HashMap<ModuleId, InstalledModule>,
}

struct InstalledModule {
    _module: Arc<dyn Module>,
    manifest: ModuleManifest,
}

impl Default for ModuleRegistry {
    fn default() -> Self { Self::new() }
}

impl ModuleRegistry {
    pub fn new() -> Self { Self { modules: HashMap::new() } }

    pub fn install(&mut self, m: Arc<dyn Module>, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        let manifest = m.manifest().clone();
        let id = manifest.id.clone();

        // Verify dependencies are installed
        for dep in &manifest.depends_on {
            if !self.modules.contains_key(dep) {
                return Err(ModuleError::MissingDependency(id.clone(), dep.clone()));
            }
        }
        if self.modules.contains_key(&id) {
            return Err(ModuleError::AlreadyInstalled(id));
        }
        m.install(env)?;
        self.modules.insert(id, InstalledModule { _module: m, manifest });
        Ok(())
    }

    pub fn uninstall(&mut self, id: &ModuleId, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        match self.modules.remove(id) {
            Some(im) => im._module.uninstall(env)?,
            None => return Err(ModuleError::NotFound(id.clone())),
        }
        Ok(())
    }

    pub fn list(&self) -> Vec<&ModuleManifest> {
        self.modules.values().map(|m| &m.manifest).collect()
    }

    pub fn get(&self, id: &ModuleId) -> Option<&ModuleManifest> {
        self.modules.get(id).map(|m| &m.manifest)
    }

    pub fn is_installed(&self, id: &ModuleId) -> bool {
        self.modules.contains_key(id)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::{ToolRegistry, BackendRegistry, PromptRegistry, MemoryStore};
    use std::sync::Arc;
    use tracing::Span;

    #[test]
    fn module_id_round_trip() {
        let id = ModuleId::new("render_wgpu");
        assert_eq!(id.as_str(), "render_wgpu");
        assert_eq!(id.to_string(), "render_wgpu");
    }

    #[test]
    fn semver_parsing() {
        let v: SemVer = "0.1.0".parse().unwrap();
        assert_eq!(v.major, 0);
        assert_eq!(v.minor, 1);
        assert_eq!(v.patch, 0);
    }

    #[test]
    fn manifest_serializes_round_trip() {
        let m = ModuleManifest {
            id: ModuleId::new("render_wgpu"),
            version: "0.1.0".parse().unwrap(),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        };
        let json = serde_json::to_string(&m).unwrap();
        let back: ModuleManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, m.id);
    }

    #[test]
    fn permission_equality() {
        assert_eq!(Permission::Network, Permission::Network);
        assert_ne!(Permission::ReadSource, Permission::WriteSource);
    }

    struct HelloModule;
    impl Module for HelloModule {
        fn manifest(&self) -> &ModuleManifest {
            use std::sync::OnceLock;
            static M: OnceLock<ModuleManifest> = OnceLock::new();
            M.get_or_init(|| ModuleManifest {
                id: ModuleId::new("hello"),
                version: "0.1.0".parse().unwrap(),
                tools: SmallVec::new(),
                permissions: SmallVec::new(),
                depends_on: SmallVec::new(),
            })
        }
        fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
        fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
    }

    fn make_env<'a>(
        span: &'a Span,
        tools: &'a mut ToolRegistry, backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore, prompt: &'a mut PromptRegistry,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, span)
    }

    #[test]
    fn install_and_list() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
        reg.install(Arc::new(HelloModule), &mut env).unwrap();
        assert!(reg.is_installed(&ModuleId::new("hello")));
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn install_twice_fails() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
        reg.install(Arc::new(HelloModule), &mut env).unwrap();
        let r = reg.install(Arc::new(HelloModule), &mut env);
        assert!(matches!(r, Err(ModuleError::AlreadyInstalled(_))));
    }

    #[test]
    fn uninstall_then_reinstall() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(HelloModule), &mut env).unwrap();
        }
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.uninstall(&ModuleId::new("hello"), &mut env).unwrap();
        }
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(HelloModule), &mut env).unwrap();
        }
        assert!(reg.is_installed(&ModuleId::new("hello")));
    }

    #[test]
    fn missing_dependency_fails() {
        struct DepModule;
        impl Module for DepModule {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId::new("needs_foo"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: {
                        let mut v: SmallVec<[ModuleId; 4]> = SmallVec::new();
                        v.push(ModuleId::new("foo"));
                        v
                    },
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
        }
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
        let r = reg.install(Arc::new(DepModule), &mut env);
        assert!(matches!(r, Err(ModuleError::MissingDependency(_, _))));
    }
}
