//! WasmModule: adapts a `WasmInstance` to the kernel's `Module` trait.
//!
//! A `WasmModule` wraps a loaded + instantiated `WasmInstance` and
//! surfaces it to the rest of the engine as an `impl Module`. On
//! `install`, every tool declared in the wasm manifest is registered
//! into the host `ToolRegistry` as a `WasmToolAdapter`. On `uninstall`
//! those entries are removed.
//!
//! v0.1 is a placeholder for `invoke_json` — the actual bridge from
//! `Box<dyn ErasedTool>` to the wasm export is wired in v0.2 once the
//! component model lands.

use std::sync::Arc;
use tracing::warn;

use crate::engine::kernel::agent_core::error::AgentError;
use crate::engine::kernel::agent_core::tool::ErasedTool;
use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleManifest};

use super::instance::WasmInstance;
use super::manifest::WasmModuleManifest;

/// Adapter that makes a `WasmInstance` look like a `Module` to the registry.
pub struct WasmModule {
    instance: Arc<WasmInstance>,
    manifest: ModuleManifest,
}

impl WasmModule {
    pub fn new(instance: Arc<WasmInstance>) -> Self {
        let wm = instance.manifest().clone();
        let manifest = ModuleManifest {
            id: wm.id.clone(),
            version: wm.version.clone(),
            tools: wm.tools.clone(),
            permissions: wm.permissions.clone(),
            depends_on: wm.depends_on.clone(),
        };
        Self { instance, manifest }
    }

    pub fn wasm_manifest(&self) -> &WasmModuleManifest { self.instance.manifest() }
    pub fn instance(&self) -> &WasmInstance { &self.instance }
}

impl Module for WasmModule {
    fn manifest(&self) -> &ModuleManifest { &self.manifest }

    fn install(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        for spec in &self.manifest.tools {
            let name = spec.name.clone();
            let description = spec.description.clone();
            let schema = spec.schema.clone();
            let instance = self.instance.clone();
            let tool = WasmToolAdapter { name, description, schema, instance };
            env.tools.register_erased(Box::new(tool));
        }
        Ok(())
    }

    fn uninstall(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        for spec in &self.manifest.tools {
            if !env.tools.unregister(&spec.name) {
                warn!(
                    target: "gearx::wasm_loader",
                    "uninstall: tool '{}' was not present in ToolRegistry", spec.name,
                );
            }
        }
        Ok(())
    }
}

/// A `Box<dyn ErasedTool>` whose `invoke_json` is a placeholder in v0.1.
///
/// The real bridge from the kernel to the wasm export is wired in v0.2
/// alongside the component-model migration; for now, calling a wasm
/// tool returns an explicit `AgentError::Tool` so callers can detect
/// the v0.1 limitation.
struct WasmToolAdapter {
    name: String,
    description: String,
    schema: serde_json::Value,
    instance: Arc<WasmInstance>,
}

impl ErasedTool for WasmToolAdapter {
    fn name(&self) -> &'static str {
        // The kernel stores tool names as &'static str. We leak the
        // name once per install; the entry is dropped on uninstall.
        Box::leak(self.name.clone().into_boxed_str())
    }
    fn description(&self) -> &'static str {
        Box::leak(self.description.clone().into_boxed_str())
    }
    fn permission(&self) -> crate::engine::kernel::module::Permission {
        // v0.1: every wasm tool runs with WorldRead. v0.2 will read the
        // permission from the manifest.
        crate::engine::kernel::module::Permission::WorldRead
    }
    fn schema(&self) -> serde_json::Value { self.schema.clone() }
    fn invoke_json(
        &self,
        _args: serde_json::Value,
    ) -> Result<serde_json::Value, AgentError> {
        let name = self.name.clone();
        let _ = &self.instance; // keep the link so the v0.2 bridge can use it
        Err(AgentError::Tool {
            name,
            source: "wasm tool invoke not yet implemented in v0.1".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::prompt::PromptRegistry;
    use crate::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
    use crate::engine::kernel::module::ToolSpec;
    use smallvec::smallvec;
    use tracing::Span;
    use wasmtime::Engine;
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection, ValType,
    };

    use super::super::instance::{HostState, WasmInstance};
    use super::super::manifest::{wrap_custom_section, WasmModuleManifest, MANIFEST_SECTION_NAME};

    fn build_wasm_with_tool_export(cbor: Vec<u8>, tool_name: &str) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        let mut types = TypeSection::new();
        types
            .ty()
            .function(Vec::<ValType>::new(), Vec::<ValType>::new());
        module.section(&types);
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        let mut exports = ExportSection::new();
        exports.export("start", ExportKind::Func, 0);
        exports.export(&format!("tool_{tool_name}"), ExportKind::Func, 0);
        module.section(&exports);
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types(Vec::<ValType>::new());
        f.instruction(&Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        bytes.extend_from_slice(&wrap_custom_section(MANIFEST_SECTION_NAME, &cbor));
        bytes
    }

    fn env<'a>(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
        span: &'a Span,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, span)
    }

    #[tokio::test]
    async fn install_registers_tools_and_uninstall_removes_them() {
        let manifest = WasmModuleManifest {
            id: crate::engine::kernel::module::ModuleId::new("acme/echo"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec {
                name: "echo".into(),
                description: "echo back".into(),
                schema: serde_json::json!({"type": "object"}),
            }],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm_with_tool_export(cbor, "echo");
        let engine = Engine::default();
        let instance = WasmInstance::instantiate(&engine, &wasm, HostState::default())
            .await
            .unwrap();

        let m = WasmModule::new(Arc::new(instance));
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::none();
        {
            let mut e = env(&mut tools, &mut backends, &memory, &mut prompt, &span);
            m.install(&mut e).unwrap();
        }
        assert!(tools.get("echo").is_some(), "tool should be registered after install");

        {
            let mut e = env(&mut tools, &mut backends, &memory, &mut prompt, &span);
            m.uninstall(&mut e).unwrap();
        }
        assert!(tools.get("echo").is_none(), "tool should be removed after uninstall");
    }
}
