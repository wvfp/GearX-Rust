//! WasmModule: adapts a `WasmInstance` to the kernel's `Module` trait.
//!
//! A `WasmModule` wraps a loaded + instantiated `WasmInstance` and
//! surfaces it to the rest of the engine as an `impl Module`. On
//! `install`, every tool declared in the wasm manifest is registered
//! into the host `ToolRegistry` as a `WasmToolAdapter`. On `uninstall`
//! those entries are removed.
//!
//! `WasmToolAdapter::invoke_json` bridges `ErasedTool` (sync) to
//! `WasmInstance::invoke_tool` (sync). The bridge writes the JSON args
//! into the wasm's linear memory, calls the `gearx_tool_<name>` export,
//! and reads the result back. See `WasmInstance::invoke_tool` for the
//! full ABI.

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

    pub fn wasm_manifest(&self) -> &WasmModuleManifest {
        self.instance.manifest()
    }
    pub fn instance(&self) -> &WasmInstance {
        &self.instance
    }
}

impl Module for WasmModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    fn install(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        for spec in &self.manifest.tools {
            let name = spec.name.clone();
            let description = spec.description.clone();
            let schema = spec.schema.clone();
            let instance = self.instance.clone();
            let tool = WasmToolAdapter {
                name,
                description,
                schema,
                instance,
            };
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

/// A `Box<dyn ErasedTool>` backed by a single `gearx_tool_<name>` export
/// in the underlying `WasmInstance`. `invoke_json` writes the args JSON
/// to the wasm's linear memory, calls the export, and decodes the
/// returned `(ptr << 32) | len` packed u64.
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
    fn schema(&self) -> serde_json::Value {
        self.schema.clone()
    }
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError> {
        self.instance
            .invoke_tool(&self.name, args)
            .map_err(|e| AgentError::Tool {
                name: self.name.clone(),
                source: Box::new(e),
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
    use wasm_encoder::{
        CodeSection, ConstExpr, DataSection, ExportKind, ExportSection, Function, FunctionSection,
        Instruction, MemorySection, MemoryType, Module as WasmModuleEncoder, TypeSection, ValType,
    };
    use wasmtime::Engine;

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

    /// Build a wasm with:
    ///   * a 1-page `memory` export,
    ///   * a `gearx_tool_<name>` function with the macro ABI `(i32, i32) -> i64`,
    ///   * a data segment at `DATA_OFFSET` carrying `result_json`,
    ///   * the tool function body returns the packed `(DATA_OFFSET << 32) | result_len`,
    ///
    /// Used to exercise the real `invoke_tool` bridge: the host writes args
    /// at offset 0 (the IPC region), the wasm ignores them and returns the
    /// packed pointer/length that points at the data segment above the
    /// IPC region, the host then reads & parses JSON from there.
    fn build_wasm_with_invokeable_tool(
        cbor: Vec<u8>,
        tool_name: &str,
        result_json: &str,
    ) -> Vec<u8> {
        const DATA_OFFSET: usize = 8192;
        let result_len = result_json.len() as i64;
        let packed: i64 = ((DATA_OFFSET as i64) << 32) | result_len;

        let mut module = WasmModuleEncoder::new();
        // type 0: () -> ()           (a placeholder "start" func — unused)
        // type 1: (i32, i32) -> i64  (the tool function — macro ABI)
        let mut types = TypeSection::new();
        types
            .ty()
            .function(Vec::<ValType>::new(), Vec::<ValType>::new());
        types
            .ty()
            .function(vec![ValType::I32, ValType::I32], vec![ValType::I64]);
        module.section(&types);

        // function 0 = start (type 0), function 1 = gearx_tool_<name> (type 1)
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        funcs.function(1);
        module.section(&funcs);

        // 1-page memory (64 KiB). Our IPC region lives in 0..4096; the
        // data segment is at 8192 so the two never collide.
        let mut memories = MemorySection::new();
        memories.memory(MemoryType {
            minimum: 1,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        module.section(&memories);

        // Exports.
        let mut exports = ExportSection::new();
        exports.export("memory", ExportKind::Memory, 0);
        exports.export("start", ExportKind::Func, 0);
        exports.export(&format!("gearx_tool_{tool_name}"), ExportKind::Func, 1);
        module.section(&exports);

        // Code bodies.
        let mut code = CodeSection::new();
        // function 0: nop
        let mut f0 = Function::new_with_locals_types(Vec::<ValType>::new());
        f0.instruction(&Instruction::End);
        code.function(&f0);
        // function 1: return packed (offset, len)
        let mut f1 = Function::new_with_locals_types(Vec::<ValType>::new());
        f1.instruction(&Instruction::I64Const(packed));
        f1.instruction(&Instruction::End);
        code.function(&f1);
        module.section(&code);

        // Data segment: result_json at DATA_OFFSET.
        let mut data = DataSection::new();
        data.active(
            0,
            &ConstExpr::i32_const(DATA_OFFSET as i32),
            result_json.as_bytes().to_vec(),
        );
        module.section(&data);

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
            id: crate::engine::kernel::module::ModuleId_const("acme/echo"),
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
        assert!(
            tools.get("echo").is_some(),
            "tool should be registered after install"
        );

        {
            let mut e = env(&mut tools, &mut backends, &memory, &mut prompt, &span);
            m.uninstall(&mut e).unwrap();
        }
        assert!(
            tools.get("echo").is_none(),
            "tool should be removed after uninstall"
        );
    }

    /// The engine's `WasmInstance::invoke_tool` writes args to linear
    /// memory, calls `gearx_tool_<name>`, and reads the result bytes
    /// from the (ptr, len) packed u64. This test exercises the happy
    /// path with a fixture wasm whose tool function points at a
    /// pre-baked data segment above the IPC region.
    #[tokio::test]
    async fn invoke_tool_reads_result_from_linear_memory() {
        let manifest = WasmModuleManifest {
            id: crate::engine::kernel::module::ModuleId_const("acme/greeter"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec {
                name: "greet".into(),
                description: "say hello".into(),
                schema: serde_json::json!({"type": "object"}),
            }],
        };
        let cbor = manifest.to_cbor().unwrap();
        let result_json = r#"{"greeting":"hello"}"#;
        let wasm = build_wasm_with_invokeable_tool(cbor, "greet", result_json);
        let engine = Engine::default();
        let instance = WasmInstance::instantiate(&engine, &wasm, HostState::default())
            .await
            .unwrap();

        let out = instance
            .invoke_tool("greet", serde_json::json!({"name": "world"}))
            .expect("invoke");
        assert_eq!(out, serde_json::json!({"greeting": "hello"}));
    }

    /// When the underlying wasm has no `memory` export (e.g. the
    /// lifecycle-test fixture), the host cannot perform the IPC bridge
    /// and returns a clear error rather than panicking.
    #[tokio::test]
    async fn invoke_tool_without_memory_export_errors() {
        let manifest = WasmModuleManifest {
            id: crate::engine::kernel::module::ModuleId_const("acme/no-mem"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec {
                name: "noop".into(),
                description: "no-op".into(),
                schema: serde_json::json!({}),
            }],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm_with_tool_export(cbor, "noop");
        let engine = Engine::default();
        let instance = WasmInstance::instantiate(&engine, &wasm, HostState::default())
            .await
            .unwrap();

        let r = instance.invoke_tool("noop", serde_json::json!({}));
        match r {
            Err(crate::engine::modules::wasm_loader::manifest::WasmLoadError::ToolFailed(
                name,
                msg,
            )) => {
                assert_eq!(name, "noop");
                assert!(msg.contains("memory"), "expected 'memory' in: {msg}");
            }
            other => panic!("expected ToolFailed(no memory export), got {other:?}"),
        }
    }
}
