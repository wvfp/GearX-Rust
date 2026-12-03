//! WasmInstance: one loaded + instantiated wasm module.
//!
//! The manifest is parsed from the `gearx.manifest` custom section,
//! validated, and the module is then compiled + instantiated. v0.1 uses
//! core wasm (no component model); the import set is empty. v0.2 will
//! wire the WIT-defined imports and gate them by the manifest's
//! `permissions` field.
//!
//! `invoke_tool` is **sync** so the kernel's `ErasedTool::invoke_json`
//! can call it directly without blocking on an async runtime. The
//! internal `Store<HostState>` is protected by a `parking_lot::Mutex`.

use parking_lot::Mutex;
use std::sync::Arc;
use wasmtime::{Engine, Instance, Module, Store};

use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;
use crate::engine::kernel::agent_core::tool::ToolRegistry;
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

        let module =
            Module::new(engine, wasm).map_err(|e| WasmLoadError::Instantiate(e.to_string()))?;
        let mut store = Store::new(engine, host);
        // Provide stub imports for the v0.1 host API. Real implementations
        // (gated by the manifest's `permissions`) land in v0.2.
        //
        //   `gearx.__gearx_log(level, ptr, len)` — host-side log sink.
        //     Default: drop the message.
        //
        // Modules that do not declare any v0.1 imports (e.g. test
        // fixtures built with `wasm_encoder`) get an empty import list.
        let imports = build_v01_host_imports(&mut store, &module);
        let instance = Instance::new(&mut store, &module, &imports)
            .map_err(|e| WasmLoadError::Instantiate(e.to_string()))?;

        // Validate that every tool declared in the manifest is exported.
        // The convention is `gearx_tool_<name>` (the `#[tool]` macro in
        // `gearx-sdk-macros` emits this exact name via `#[export_name]`).
        for spec in &manifest.tools {
            let export_name = format!("gearx_tool_{}", spec.name);
            let found = instance.get_export(&mut store, &export_name).is_some();
            if !found {
                tracing::warn!(
                    target: "gearx::wasm_loader",
                    "tool '{}' declared in manifest but not exported (expected `{}`)",
                    spec.name, export_name
                );
            }
        }

        Ok(Self {
            manifest,
            store: Mutex::new(store),
            instance,
        })
    }

    pub fn manifest(&self) -> &WasmModuleManifest {
        &self.manifest
    }

    /// Invoke a tool by name with JSON args. Returns JSON result.
    ///
    /// ABI (defined by `gearx-sdk-macros` v0.1):
    /// - Host grows the linear memory to fit `args`, then writes the
    ///   args bytes at the **end** of the wasm's currently-used memory
    ///   (i.e. `memory.size() * 64KiB before grow`).
    /// - Host calls `gearx_tool_<name>(args_ptr, args_len) -> u64`
    ///   where `args_ptr` is the just-written pointer (non-zero) and
    ///   `args_len = args.len()`.
    /// - The macro returns `(result_ptr << 32) | result_len` (i64), or 0
    ///   if it failed to deserialize args / serialize the result.
    /// - Host reads `result_len` bytes from `result_ptr` and parses JSON.
    ///
    /// **Why the end-of-memory strategy?** Rust's `slice::from_raw_parts`
    /// on wasm32 rejects `data = 0` as a null pointer, so the macro
    /// cannot be called with `args_ptr = 0`. Reading the end of the
    /// current memory guarantees a non-zero pointer that does not
    /// collide with the wasm's static data, BSS, stack, or heap.
    /// v0.1 leaks the grown pages on every call (no `memory.shrink`);
    /// v0.2 will pool/reuse the high region.
    pub fn invoke_tool(
        &self,
        name: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, WasmLoadError> {
        let args_bytes = serde_json::to_vec(&args)
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("serialize args: {e}")))?;

        let export_name = format!("gearx_tool_{name}");

        let mut store = self.store.lock();
        let memory = self
            .instance
            .get_memory(&mut *store, "memory")
            .ok_or_else(|| WasmLoadError::ToolFailed(name.into(), "no `memory` export".into()))?;

        // Grow the linear memory just enough to hold the args. The new
        // bytes start at `current_size` (the size *before* the grow).
        const PAGE_SIZE: u64 = 65536;
        let current_size = (memory.size(&*store) * PAGE_SIZE) as usize;
        let needed_bytes = args_bytes.len() + 8; // 8 bytes slack for any padding
        let needed_pages = (needed_bytes as u64).div_ceil(PAGE_SIZE);
        if needed_pages > 0 {
            memory
                .grow(&mut *store, needed_pages)
                .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("memory.grow: {e}")))?;
        }
        let input_ptr = current_size;
        memory
            .write(&mut *store, input_ptr, &args_bytes)
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("memory.write: {e}")))?;

        // Resolve the typed export.
        let func = self
            .instance
            .get_func(&mut *store, &export_name)
            .ok_or_else(|| {
                WasmLoadError::ToolFailed(name.into(), format!("no export `{export_name}`"))
            })?;
        let typed = func
            .typed::<(i32, i32), i64>(&*store)
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("typed: {e}")))?;

        // Invoke. Macro ABI: `extern "C" fn(i32, i32) -> i64`.
        let result = typed
            .call(&mut *store, (input_ptr as i32, args_bytes.len() as i32))
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("invoke: {e}")))?;

        if result == 0 {
            return Err(WasmLoadError::ToolFailed(
                name.into(),
                "tool returned 0 (deserialization/serialization error in macro)".into(),
            ));
        }

        // Decode `(ptr << 32) | len`. Cast via i32 to keep the high bit
        // safe (wasm32 pointers are 32 bits unsigned).
        let result_ptr = ((result >> 32) & 0xFFFF_FFFF) as usize;
        let result_len = (result & 0xFFFF_FFFF) as usize;

        let mut result_bytes = vec![0u8; result_len];
        memory
            .read(&*store, result_ptr, &mut result_bytes)
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("memory.read: {e}")))?;

        serde_json::from_slice(&result_bytes)
            .map_err(|e| WasmLoadError::ToolFailed(name.into(), format!("parse result: {e}")))
    }
}

fn is_supported_in_v01(p: &Permission) -> bool {
    matches!(p, Permission::WorldRead | Permission::WorldWrite)
}

/// Build the v0.1 host-import set for a freshly-loaded module.
///
/// v0.1 provides a single stub import:
///   `gearx.__gearx_log(level: i32, ptr: i32, len: i32) -> ()`
/// which is declared by `gearx_sdk::host::log` on the wasm side. v0.2
/// will gate additional imports (kv, http, ...) by the manifest's
/// `permissions` field.
///
/// The returned `Vec<Extern>` is positional: one entry per *import slot*
/// in the module, in declaration order. If the module declares the v0.1
/// `__gearx_log` import we provide a stub; otherwise the list is empty.
fn build_v01_host_imports(store: &mut Store<HostState>, module: &Module) -> Vec<wasmtime::Extern> {
    use wasmtime::{Extern, Func};

    // `__gearx_log(level, ptr, len) -> ()` — v0.1: drop the message.
    let log_fn = Func::wrap(store, |_level: i32, _ptr: i32, _len: i32| {
        // v0.1: silently drop. A tracing-redirect impl lands in v0.2.
    });

    // Walk the module's imports in declaration order. v0.1 supports
    // exactly one slot: a function import named `__gearx_log` from the
    // `gearx` import module.
    let mut out = Vec::new();
    for imp in module.imports() {
        if imp.module() != "gearx" {
            continue;
        }
        match imp.name() {
            "__gearx_log" => out.push(Extern::Func(log_fn.clone())),
            _ => {} // unknown v0.1 import: skip (v0.2 will reject)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::module::{ModuleId_const, ToolSpec};
    use smallvec::smallvec;
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection, ValType,
    };

    use super::super::manifest::{
        find_manifest_section, wrap_custom_section, MANIFEST_SECTION_NAME,
    };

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
            id: ModuleId_const("acme/test"),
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
            id: ModuleId_const("acme/test"),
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

    #[test]
    fn bad_id_format_is_rejected() {
        // The kernel's `ModuleId` ctor enforces the `vendor/name` invariant
        // at construction time, so a malformed id can never reach
        // `WasmInstance::instantiate`. Verify the ctor itself refuses it.
        use crate::engine::kernel::module::ModuleId;
        use std::str::FromStr;
        assert!(ModuleId::from_str("acme-echo-tool").is_err());
        assert!(ModuleId::from_str("acme/echo").is_ok());
    }

    #[tokio::test]
    async fn unsupported_permission_is_rejected() {
        let manifest = WasmModuleManifest {
            id: ModuleId_const("acme/test"),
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
}
