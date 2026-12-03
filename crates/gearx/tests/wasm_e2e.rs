//! End-to-end smoke test for the WASM module loader.
//!
//! Drops two `*.wasm` files into a temp directory, runs the
//! `WasmModuleLoader::scan` once, and verifies that both modules
//! land in the host `ModuleRegistry`.

#![cfg(feature = "agent-wasm")]

use gearx::engine::kernel::agent_core::prompt::PromptRegistry;
use gearx::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
use gearx::engine::kernel::module::{HostEnv, ModuleId_const, ModuleRegistry};
use gearx::engine::modules::wasm_loader::manifest::{
    wrap_custom_section, WasmModuleManifest, MANIFEST_SECTION_NAME,
};
use gearx::engine::modules::wasm_loader::WasmModuleLoader;
use smallvec::smallvec;
use std::sync::Arc;
use tempfile::TempDir;
use wasm_encoder::{
    CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction,
    Module as WasmModuleEncoder, TypeSection, ValType,
};
use wasmtime::Engine;

fn build_minimal_wasm(cbor: Vec<u8>) -> Vec<u8> {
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

#[tokio::test]
async fn e2e_scan_two_modules() {
    let tmp = TempDir::new().unwrap();
    let engine = Engine::default();
    let registry = Arc::new(tokio::sync::Mutex::new(ModuleRegistry::new()));

    for (id, ver) in [
        (ModuleId_const("acme/alpha"), "0.1.0"),
        (ModuleId_const("acme/beta"), "0.1.0"),
    ] {
        let manifest = WasmModuleManifest {
            id: id.clone(),
            version: ver.parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_minimal_wasm(cbor);
        let id_dir = tmp.path().join(id.as_str().replace('/', "."));
        let v_dir = id_dir.join(ver);
        std::fs::create_dir_all(&v_dir).unwrap();
        std::fs::write(v_dir.join("module.wasm"), wasm).unwrap();
    }

    let mut loader = WasmModuleLoader::new(tmp.path().to_path_buf(), registry.clone(), engine);
    let mut tools = ToolRegistry::default();
    let mut backends = BackendRegistry::default();
    let memory = MemoryStore::default();
    let mut prompt = PromptRegistry::default();
    let span = tracing::Span::none();
    let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &span);
    loader.scan(&mut env).await.unwrap();

    let reg = registry.lock().await;
    let list = reg.list();
    let names: Vec<String> = list.iter().map(|m| m.id.to_string()).collect();
    assert_eq!(list.len(), 2);
    assert!(names.contains(&"acme/alpha".to_string()));
    assert!(names.contains(&"acme/beta".to_string()));
}
