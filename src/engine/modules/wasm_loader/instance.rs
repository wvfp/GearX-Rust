//! WasmInstance: one loaded + instantiated wasm module.
//!
//! The manifest is parsed from the `gearx.manifest` custom section,
//! validated, and the module is then compiled + instantiated. v0.1 uses
//! core wasm (no component model); the import set is empty. v0.2 will
//! wire the WIT-defined imports and gate them by the manifest's
//! `permissions` field.

use std::sync::Arc;
use tokio::sync::Mutex;
use wasmtime::{Engine, Instance, Module, Store};

use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::tool::ToolRegistry;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;
use crate::engine::kernel::module::Permission;

use super::manifest::{WasmLoadError, WasmModuleManifest};

/// Host-side state passed to every wasm import.
#[derive(Default, Clone)]
pub struct HostState {
    pub module_id: Option<String>,
    pub memory: Option<Arc<MemoryStore>>,
    pub tools: Option<Arc<ToolRegistry>>,
    pub backends: Option<Arc<BackendRegistry>>,
    pub prompt: Option<Arc<PromptRegistry>>,
}

/// A loaded wasm module plus its manifest.
pub struct WasmInstance {
    manifest: WasmModuleManifest,
    store: Mutex<Store<HostState>>,
    instance: Instance,
}

impl WasmInstance {
    /// Parse the manifest, instantiate the wasm, and validate that every
    /// tool declared in the manifest is exported by the module.
    pub async fn instantiate(
        engine: &Engine,
        wasm: &[u8],
        host: HostState,
    ) -> Result<Self, WasmLoadError> {
        let manifest = super::manifest::find_manifest_section(wasm)?
            .ok_or_else(|| WasmLoadError::BadManifest("no gearx.manifest section".into()))?;

        // Validate id format: "vendor/name".
        let id_str = manifest.id.as_str().to_string();
        if !id_str.contains('/') || id_str.split('/').count() != 2 {
            return Err(WasmLoadError::BadId(id_str));
        }

        // Validate declared permissions are all known and supported in v0.1.
        for p in &manifest.permissions {
            if !is_supported_in_v01(p) {
                return Err(WasmLoadError::UnsupportedPermission(*p));
            }
        }

        let module = Module::new(engine, wasm)
            .map_err(|e| WasmLoadError::Instantiate(e.to_string()))?;
        let mut store = Store::new(engine, host);
        let instance = Instance::new(&mut store, &module, &[])
            .map_err(|e| WasmLoadError::Instantiate(e.to_string()))?;

        // Validate that every tool declared in the manifest is exported.
        // v0.1 only checks for the existence of an export named `tool_<name>`.
        for spec in &manifest.tools {
            let export_name = format!("tool_{}", spec.name);
            let found = instance
                .get_export(&mut store, &export_name)
                .is_some();
            if !found {
                tracing::warn!(
                    target: "gearx::wasm_loader",
                    "tool '{}' declared in manifest but not exported",
                    spec.name
                );
            }
        }

        Ok(Self {
            manifest,
            store: Mutex::new(store),
            instance,
        })
    }

    pub fn manifest(&self) -> &WasmModuleManifest { &self.manifest }

    /// Invoke a tool by name with JSON args. Returns JSON result.
    /// v0.1 is a placeholder; the actual wasm-export bridge is v0.2.
    pub async fn invoke_tool(
        &self,
        name: &str,
        _args: serde_json::Value,
    ) -> Result<serde_json::Value, WasmLoadError> {
        Err(WasmLoadError::ToolFailed(
            name.into(),
            "v0.1 invokes through ToolRegistry".into(),
        ))
    }
}

fn is_supported_in_v01(p: &Permission) -> bool {
    matches!(p, Permission::WorldRead | Permission::WorldWrite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::module::ToolSpec;
    use smallvec::smallvec;
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection, ValType,
    };

    use super::super::manifest::{wrap_custom_section, find_manifest_section, MANIFEST_SECTION_NAME};

    /// Build a minimal wasm module that exports `start` (no-op) and
    /// optionally `tool_<name>`. Used as a fixture for tests that need a
    /// valid wasm blob.
    fn build_wasm(cbor: Vec<u8>, with_tool: Option<&str>) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        // type section: () -> ()
        let mut types = TypeSection::new();
        types
            .ty()
            .function(Vec::<ValType>::new(), Vec::<ValType>::new());
        module.section(&types);
        // function section: 1 function of type 0
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        // export section: "start" -> func 0, optionally "tool_<name>" -> func 0
        let mut exports = ExportSection::new();
        exports.export("start", ExportKind::Func, 0);
        if let Some(name) = with_tool {
            exports.export(&format!("tool_{name}"), ExportKind::Func, 0);
        }
        module.section(&exports);
        // code section: function 0 is a no-op
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types(Vec::<ValType>::new());
        f.instruction(&Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        bytes.extend_from_slice(&wrap_custom_section(MANIFEST_SECTION_NAME, &cbor));
        bytes
    }

    #[tokio::test]
    async fn instantiate_reads_manifest() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme/test"),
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
        let wasm = build_wasm(cbor, Some("noop"));
        let engine = Engine::default();
        let instance = WasmInstance::instantiate(&engine, &wasm, HostState::default())
            .await
            .expect("instantiate");
        assert_eq!(instance.manifest().id, manifest.id);
        assert_eq!(instance.manifest().tools.len(), 1);
    }

    #[test]
    fn manifest_can_be_parsed_without_instantiation() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme/test"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm(cbor, None);
        let parsed = find_manifest_section(&wasm).unwrap().unwrap();
        assert_eq!(parsed, manifest);
    }

    #[tokio::test]
    async fn bad_id_format_is_rejected() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme-echo-tool"), // missing slash
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm(cbor, None);
        let engine = Engine::default();
        let r = WasmInstance::instantiate(&engine, &wasm, HostState::default()).await;
        assert!(matches!(r, Err(WasmLoadError::BadId(_))));
    }

    #[tokio::test]
    async fn unsupported_permission_is_rejected() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme/test"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![Permission::Network], // not in v0.1
            depends_on: smallvec![],
            tools: smallvec![],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm(cbor, None);
        let engine = Engine::default();
        let r = WasmInstance::instantiate(&engine, &wasm, HostState::default()).await;
        assert!(matches!(r, Err(WasmLoadError::UnsupportedPermission(_))));
    }

    use crate::engine::kernel::module::ModuleId;
}
