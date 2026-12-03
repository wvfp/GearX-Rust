//! Module trait, HostEnv, ModuleRegistry, ModuleManifest.
//!
//! The kernel's public surface for the Module system. Concrete implementations
//! live in `engine::modules::*` as `impl Module`.
//!
//! Pure-data schema types (`ModuleId`, `SemVer`, `SemVerReq`, `Permission`,
//! `ToolSpec`, `Dep`) are defined in the separate `gearx-kernel-types` crate so
//! that the WASM author SDK can depend on them without pulling the engine.

pub use gearx_kernel_types::{Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec};

// Convenience for engine internals where we know the id is well-formed at
// compile time (e.g. `ModuleId_const("render_wgpu")` in `impl Module` blocks).
// Module authors should use the fallible `ModuleId::new` from `gearx-kernel-types`.
#[allow(non_snake_case)]
pub fn ModuleId_const(id: &'static str) -> ModuleId {
    match ModuleId::new(id) {
        Ok(m) => m,
        Err(e) => panic!("kernel-internal module id `{id}` is invalid: {e}"),
    }
}

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::collections::HashMap;
use std::sync::Arc;
use thiserror::Error;
use tracing::Span;

use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;
use crate::engine::kernel::agent_core::tool::ToolRegistry;

// ---------------------------------------------------------------------------
// ModuleManifest
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    /// Tools this module registers on install.
    pub tools: SmallVec<ToolSpec, 4>,
    /// Permissions required to install this module.
    pub permissions: SmallVec<Permission, 4>,
    /// Dependencies on other modules. Each `Dep` carries a `SemVerReq`
    /// that is matched against the installed version at install time.
    /// `range = SemVerReq::any()` means "any version is fine".
    pub depends_on: SmallVec<Dep, 4>,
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
    #[error("incompatible dependency: module '{module}' requires '{dep}' at version '{range}', but '{found}' is installed")]
    IncompatibleDependency {
        module: ModuleId,
        dep: ModuleId,
        range: SemVerReq,
        found: SemVer,
    },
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

    /// Register systems / resources into the engine runtime.
    ///
    /// Default is a no-op so tool-only modules (WASM, LLM backends)
    /// do not need to implement it. Subsystem modules use this to add
    /// their systems to a specific [`FramePhase`](crate::engine::runtime::FramePhase).
    fn register(&self, _builder: &mut crate::engine::runtime::RuntimeBuilder<'_>) {}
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
    /// Live engine world. `None` for tool-only hosts (e.g. the dev
    /// server) that install modules without a runtime.
    pub world: Option<&'a mut bevy_ecs::world::World>,
}

impl<'a> HostEnv<'a> {
    pub fn new(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
        log: &'a Span,
    ) -> Self {
        Self {
            tools,
            backends,
            memory,
            prompt,
            log,
            world: None,
        }
    }

    /// Attach the runtime world so modules can spawn entities /
    /// insert resources during install.
    pub fn with_world(mut self, world: &'a mut bevy_ecs::world::World) -> Self {
        self.world = Some(world);
        self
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
    fn default() -> Self {
        Self::new()
    }
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
        }
    }

    pub fn install(
        &mut self,
        m: Arc<dyn Module>,
        env: &mut HostEnv<'_>,
    ) -> Result<(), ModuleError> {
        let manifest = m.manifest().clone();
        let id = manifest.id.clone();

        // Verify dependencies are installed AND satisfy the declared range.
        for dep in &manifest.depends_on {
            let installed = self
                .modules
                .get(&dep.id)
                .ok_or_else(|| ModuleError::MissingDependency(id.clone(), dep.id.clone()))?;
            if !dep.range.matches(&installed.manifest.version) {
                return Err(ModuleError::IncompatibleDependency {
                    module: id.clone(),
                    dep: dep.id.clone(),
                    range: dep.range.clone(),
                    found: installed.manifest.version.clone(),
                });
            }
        }
        if self.modules.contains_key(&id) {
            return Err(ModuleError::AlreadyInstalled(id));
        }
        m.install(env)?;
        self.modules.insert(
            id,
            InstalledModule {
                _module: m,
                manifest,
            },
        );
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
    use crate::engine::kernel::agent_core::{
        BackendRegistry, MemoryStore, PromptRegistry, ToolRegistry,
    };
    use std::sync::Arc;
    use tracing::Span;

    #[test]
    fn module_id_round_trip() {
        let id = ModuleId_const("gearx/render_wgpu");
        assert_eq!(id.as_str(), "gearx/render_wgpu");
        assert_eq!(id.to_string(), "gearx/render_wgpu");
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
            id: ModuleId_const("gearx/render_wgpu"),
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
                id: ModuleId_const("acme/hello"),
                version: "0.1.0".parse().unwrap(),
                tools: SmallVec::new(),
                permissions: SmallVec::new(),
                depends_on: SmallVec::new(),
            })
        }
        fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
            Ok(())
        }
        fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
            Ok(())
        }
    }

    fn make_env<'a>(
        span: &'a Span,
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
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
        assert!(reg.is_installed(&ModuleId_const("acme/hello")));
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
            reg.uninstall(&ModuleId_const("acme/hello"), &mut env)
                .unwrap();
        }
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(HelloModule), &mut env).unwrap();
        }
        assert!(reg.is_installed(&ModuleId_const("acme/hello")));
    }

    #[test]
    fn missing_dependency_fails() {
        struct DepModule;
        impl Module for DepModule {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId_const("acme/needs_foo"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: smallvec::smallvec![Dep {
                        id: ModuleId_const("acme/foo"),
                        range: SemVerReq::any(),
                    }],
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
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

    /// `acme/lower` v0.1.0 is installed first. `acme/needs_at_least_two`
    /// requires `acme/lower` at `>=0.2.0`; install must fail with
    /// `IncompatibleDependency`.
    #[test]
    fn incompatible_dependency_fails() {
        use crate::engine::kernel::module::Dep;

        struct Lower;
        impl Module for Lower {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId_const("acme/lower"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: SmallVec::new(),
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
        }

        struct NeedsAtLeastTwo;
        impl Module for NeedsAtLeastTwo {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId_const("acme/needs_at_least_two"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: smallvec::smallvec![Dep {
                        id: ModuleId_const("acme/lower"),
                        range: SemVerReq::parse(">=0.2.0").unwrap(),
                    }],
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
        }

        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();

        // Install Lower 0.1.0 first.
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(Lower), &mut env).unwrap();
        }

        // Now try to install a module that requires `acme/lower >=0.2.0`.
        let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
        let r = reg.install(Arc::new(NeedsAtLeastTwo), &mut env);
        match r {
            Err(ModuleError::IncompatibleDependency {
                module,
                dep,
                range,
                found,
            }) => {
                assert_eq!(module.as_str(), "acme/needs_at_least_two");
                assert_eq!(dep.as_str(), "acme/lower");
                assert_eq!(range.to_string(), ">=0.2.0");
                assert_eq!(found.to_string(), "0.1.0");
            }
            other => panic!("expected IncompatibleDependency, got {other:?}"),
        }
    }

    /// `SemVerReq::any()` (the default) accepts any installed version.
    /// The Dep id matches, the range is `*`, and install succeeds.
    #[test]
    fn any_range_accepts_installed_version() {
        use crate::engine::kernel::module::Dep;

        struct Lower;
        impl Module for Lower {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId_const("acme/lower2"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: SmallVec::new(),
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
        }

        struct AnyDep;
        impl Module for AnyDep {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId_const("acme/any_dep"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: smallvec::smallvec![Dep {
                        id: ModuleId_const("acme/lower2"),
                        range: SemVerReq::any(),
                    }],
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> {
                Ok(())
            }
        }

        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        {
            let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(Lower), &mut env).unwrap();
        }
        let mut env = make_env(&span, &mut tools, &mut backends, &memory, &mut prompt);
        reg.install(Arc::new(AnyDep), &mut env).unwrap();
        assert!(reg.is_installed(&ModuleId_const("acme/any_dep")));
    }
}
