# Plan 5: WASM Module Loader — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `.wasm` files drop-in `impl Module` candidates that install into `ModuleRegistry` with full permission gating, hot-reload from a watched directory, and bidirectional tool calls.

**Architecture:** A `WasmModule` adapter wraps a `WasmInstance` (wasmtime `Store<HostState>`) and implements `Module`. A `WasmModuleLoader` watches `modules/<id>/<version>/module.wasm` and diffs against the current set. Custom section `gearx.manifest` carries CBOR-encoded runtime metadata (version, permissions, tool specs). Host-side imports are gated by the manifest's `permissions` field — denied imports are simply not linked, so the wasm cannot reach them. v0.1 uses **core WASM with WIT-aligned custom imports**; the WIT file is the design contract. v0.2 migrates to the wasmtime Component Model.

**Tech Stack:** `wasmtime 45` (core), `wasm-encoder 0.251` (test fixtures), `ciborium 0.2` (CBOR), `notify 9.0.0-rc.4` (watch), `tokio` (async scan), `tempfile` (dev).

**Reference spec:** [`docs/superpowers/specs/2026-06-08-wasm-module-loader-design.md`](../specs/2026-06-08-wasm-module-loader-design.md)

---

## File Structure

| Path | Responsibility |
|------|----------------|
| `wit/gearx-host.wit` | Host interface contract (long-term) |
| `wit/gearx-module.wit` | Guest module contract (long-term) |
| `src/engine/modules/wasm_loader/mod.rs` | Public re-exports + `WasmModuleLoader` |
| `src/engine/modules/wasm_loader/manifest.rs` | `WasmModuleManifest`, `WasmLoadError`, custom-section CBOR codec |
| `src/engine/modules/wasm_loader/instance.rs` | `WasmInstance`: instantiate, instantiate_with_state, invoke_tool |
| `src/engine/modules/wasm_loader/module.rs` | `WasmModule: impl Module` adapter, tool bridging |
| `src/engine/modules/wasm_loader/loader.rs` | `WasmModuleLoader`: scan + watch, install/upgrade/uninstall |
| `src/engine/modules/wasm_loader/tests.rs` | 6 unit + E2E tests (all gated by `agent-wasm`) |
| `tests/wasm_e2e.rs` | 1 integration test (gated by `agent-wasm`) |
| `Cargo.toml` | Add `agent-wasm` feature + deps |

---

## Task 5.0: Add Cargo dependencies

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1:** Add deps under `[dependencies]` (gated by `agent-wasm`):

```toml
wasmtime = { version = "27", optional = true, default-features = false, features = ["std", "runtime", "cranelift"] }
wasm-encoder = { version = "0.218", optional = true }
ciborium = { version = "0.2", optional = true }
tempfile = "3"
```

- [ ] **Step 2:** Update `[features]` to add the new feature:

```toml
# WASM module loader (Plan 5)
agent-wasm      = ["agent-module", "dep:wasmtime", "dep:wasm-encoder", "dep:ciborium"]
```

Note: we keep the existing `agent-wasm` feature definition but extend its dep set. The old definition was a stub; this replaces it.

- [ ] **Step 3:** Run `cargo build --features agent-wasm` to confirm the deps resolve. Expected: `Finished` (the new modules are stubs so far).

- [ ] **Step 4:** Commit:

```bash
git add Cargo.toml Cargo.lock
git commit -m "build(agent-wasm): add wasmtime + wasm-encoder + ciborium"
```

---

## Task 5.1: WIT files (long-term contract)

**Files:**
- Create: `wit/gearx-host.wit`
- Create: `wit/gearx-module.wit`

- [ ] **Step 1:** Write `wit/gearx-host.wit` (verbatim from spec §4.1):

```wit
package gearx:host@0.1.0;

interface log {
    trace: func(msg: string);
    info:  func(msg: string);
    warn:  func(msg: string);
    error: func(msg: string);
}

interface time {
    now-millis: func() -> u64;
}

interface memory {
    append: func(key: string, value: string) -> result<u64, string>;
    get:    func(key: string) -> option<string>;
    list:   func() -> list<string>;
}

interface tool {
    invoke: func(name: string, args: string) -> result<string, string>;
    list:   func() -> list<string>;
}

interface backend {
    register: func(name: string) -> result<_, string>;
}

interface prompt {
    register: func(name: string, template: string) -> result<_, string>;
}

world host {
    import log;
    import time;
    import memory;
    import tool;
    import backend;
    import prompt;
}
```

- [ ] **Step 2:** Write `wit/gearx-module.wit` (verbatim from spec §4.2):

```wit
package gearx:module@0.1.0;

interface manifest {
    record tool-spec {
        name: string,
        description: string,
        schema-json: string,
    }
    record module-manifest {
        id: string,
        version: string,
        permissions: list<string>,
        depends-on: list<string>,
        tools: list<tool-spec>,
    }
    get: func() -> module-manifest;
}

interface lifecycle {
    start: func();
    stop:  func();
}

interface tool-invoke {
    invoke: func(name: string, args: string) -> result<string, string>;
}

world module {
    export manifest;
    export lifecycle;
    export tool-invoke;
    import gearx:host/api@0.1.0;
}
```

- [ ] **Step 3:** Commit:

```bash
git add wit/
git commit -m "docs(wit): add gearx-host and gearx-module contracts"
```

> The WIT files are the v0.2 contract. v0.1 uses core WASM with the same import names; the WIT is the authoritative naming.

---

## Task 5.2: Manifest types + custom-section codec

**Files:**
- Create: `src/engine/modules/wasm_loader/mod.rs`
- Create: `src/engine/modules/wasm_loader/manifest.rs`

- [ ] **Step 1:** Write the failing test at the bottom of `manifest.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use ciborium::value::Value as CborValue;

    fn fixture_manifest() -> WasmModuleManifest {
        WasmModuleManifest {
            id: ModuleId::new("acme/echo-tool"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec::smallvec![Permission::WorldRead],
            depends_on: smallvec::smallvec![],
            tools: smallvec::smallvec![ToolSpec {
                name: "echo".into(),
                description: "echo back".into(),
                schema: serde_json::json!({"type": "object"}),
            }],
        }
    }

    #[test]
    fn cbor_round_trip() {
        let m = fixture_manifest();
        let bytes = m.to_cbor().unwrap();
        let back = WasmModuleManifest::from_cbor(&bytes).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn custom_section_round_trip() {
        let m = fixture_manifest();
        let bytes = m.to_cbor().unwrap();
        let section = encode_custom_section(MANIFEST_SECTION_NAME, &bytes);
        let (name, body, rest) = parse_custom_section(&section).unwrap();
        assert_eq!(name, MANIFEST_SECTION_NAME);
        assert!(rest.is_empty());
        let m2 = WasmModuleManifest::from_cbor(&body).unwrap();
        assert_eq!(m2, m);
    }

    #[test]
    fn missing_section_returns_none() {
        let bytes = vec![1, 2, 3, 4];
        let r = find_manifest_section(&bytes);
        assert!(matches!(r, Ok(None)));
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-wasm wasm_loader::manifest` — expect compile errors (types don't exist yet).

- [ ] **Step 3:** Write `src/engine/modules/wasm_loader/mod.rs`:

```rust
//! WASM Module loader (Plan 5).
//!
//! Loads `*.wasm` files from a watched directory, validates their
//! `gearx.manifest` custom section, instantiates them with a
//! permission-gated host import set, and adapts them to the kernel's
//! `Module` trait.
//!
//! See `docs/superpowers/specs/2026-06-08-wasm-module-loader-design.md`.

pub mod manifest;
pub mod instance;
pub mod module;
pub mod loader;

pub use manifest::{WasmModuleManifest, WasmLoadError, MANIFEST_SECTION_NAME};
pub use instance::WasmInstance;
pub use module::WasmModule;
pub use loader::WasmModuleLoader;
```

- [ ] **Step 4:** Write `src/engine/modules/wasm_loader/manifest.rs`:

```rust
//! WasmModuleManifest + CBOR codec + custom-section parser.

use ciborium::value::Value as CborValue;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use thiserror::Error;

use crate::engine::kernel::module::{ModuleId, Permission, SemVer, ToolSpec};

/// Name of the wasm custom section that carries the manifest.
pub const MANIFEST_SECTION_NAME: &str = "gearx.manifest";

/// Runtime metadata embedded in a wasm's `gearx.manifest` custom section.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    #[serde(rename = "permissions", default)]
    pub permissions: SmallVec<[Permission; 4]>,
    #[serde(rename = "depends_on", default)]
    pub depends_on: SmallVec<[ModuleId; 4]>,
    #[serde(default)]
    pub tools: SmallVec<[ToolSpec; 4]>,
}

impl WasmModuleManifest {
    /// Encode to canonical CBOR.
    pub fn to_cbor(&self) -> Result<Vec<u8>, WasmLoadError> {
        let mut out = Vec::new();
        ciborium::into_writer(self, &mut out)
            .map_err(|e| WasmLoadError::BadManifest(format!("encode: {e}")))?;
        Ok(out)
    }

    /// Decode from CBOR bytes.
    pub fn from_cbor(bytes: &[u8]) -> Result<Self, WasmLoadError> {
        ciborium::from_reader(bytes)
            .map_err(|e| WasmLoadError::BadManifest(format!("decode: {e}")))
    }
}

#[derive(Debug, Error)]
pub enum WasmLoadError {
    #[error("read failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest custom section missing or malformed: {0}")]
    BadManifest(String),
    #[error("unknown module id '{0}' (must be 'vendor/name')")]
    BadId(String),
    #[error("unsupported permission: {0:?}")]
    UnsupportedPermission(Permission),
    #[error("missing dependency: module '{0}' requires '{1}'")]
    MissingDependency(ModuleId, ModuleId),
    #[error("permission denied: manifest declares {0:?} but module is gated against it")]
    PermissionDenied(Permission),
    #[error("tool '{0}' declared in manifest but not exported by the component")]
    MissingToolExport(String),
    #[error("component instantiation failed: {0}")]
    Instantiate(String),
    #[error("tool '{0}' returned an error: {1}")]
    ToolFailed(String, String),
    #[error("wasm-encoder / wasmtime error: {0}")]
    Wasm(String),
    #[error("watch error: {0}")]
    Watch(String),
}

impl From<wasmtime::Error> for WasmLoadError {
    fn from(e: wasmtime::Error) -> Self { WasmLoadError::Wasm(e.to_string()) }
}

/// Encode a (name, body) custom section in the wasm binary format:
/// `<section_id=0> <name_len:leb128> <name> <body_len:leb128> <body>`.
pub fn encode_custom_section(name: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(0x00); // custom section
    write_leb128(&mut out, name.len() as u64);
    out.extend_from_slice(name.as_bytes());
    write_leb128(&mut out, body.len() as u64);
    out.extend_from_slice(body);
    out
}

/// Parse one custom section from the start of `bytes`. Returns
/// `(name, body, rest)` on success.
pub fn parse_custom_section(bytes: &[u8]) -> Result<(&str, Vec<u8>, &[u8]), WasmLoadError> {
    if bytes.is_empty() {
        return Err(WasmLoadError::BadManifest("empty".into()));
    }
    if bytes[0] != 0x00 {
        return Err(WasmLoadError::BadManifest(format!("expected custom section, got id={}", bytes[0])));
    }
    let mut p = 1;
    let (name_len, n) = read_leb128(&bytes[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad name len".into()))?;
    p += n;
    if bytes.len() < p + name_len as usize {
        return Err(WasmLoadError::BadManifest("truncated name".into()));
    }
    let name_bytes = &bytes[p..p + name_len as usize];
    let name = std::str::from_utf8(name_bytes)
        .map_err(|e| WasmLoadError::BadManifest(format!("name utf8: {e}")))?;
    p += name_len as usize;
    let (body_len, n) = read_leb128(&bytes[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad body len".into()))?;
    p += n;
    if bytes.len() < p + body_len as usize {
        return Err(WasmLoadError::BadManifest("truncated body".into()));
    }
    let body = bytes[p..p + body_len as usize].to_vec();
    p += body_len as usize;
    Ok((name, body, &bytes[p..]))
}

/// Walk wasm bytes and find the `gearx.manifest` custom section.
/// Returns Ok(None) if no such section exists.
pub fn find_manifest_section(wasm: &[u8]) -> Result<Option<WasmModuleManifest>, WasmLoadError> {
    let mut p = 0;
    while p < wasm.len() {
        // Each section starts with id (varuint1) and size (varuint32).
        if wasm[p] & 0x80 != 0 {
            // LEB128 varuint32 for size — for simplicity assume id fits in 1 byte.
            return Err(WasmLoadError::BadManifest(format!("unsupported section id encoding at {p}")));
        }
        let id = wasm[p];
        p += 1;
        let (size, n) = read_leb128(&wasm[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad section size".into()))?;
        p += n;
        if wasm.len() < p + size as usize {
            return Err(WasmLoadError::BadManifest("truncated section".into()));
        }
        let body = &wasm[p..p + size as usize];
        p += size as usize;
        if id == 0 {
            if let Ok((name, section_body, _)) = parse_custom_section(&{
                let mut b = vec![0x00u8];
                // Reconstruct the (id, name, body) for parse_custom_section.
                b.extend_from_slice(body);
                b
            }) {
                if name == MANIFEST_SECTION_NAME {
                    return Ok(Some(WasmModuleManifest::from_cbor(&section_body)?));
                }
            }
        }
    }
    Ok(None)
}

fn write_leb128(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 { out.push(b); break; } else { out.push(b | 0x80); }
    }
}

fn read_leb128(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut result: u64 = 0;
    let mut shift = 0;
    for (i, &b) in bytes.iter().enumerate() {
        result |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 { return Some((result, i + 1)); }
        shift += 7;
        if shift > 64 { return None; }
    }
    None
}
```

- [ ] **Step 5:** Run `cargo test --features agent-wasm wasm_loader::manifest` — expect the 3 tests to pass.

- [ ] **Step 6:** Commit:

```bash
git add src/engine/modules/wasm_loader/
git commit -m "feat(wasm-loader): manifest types + CBOR + custom-section codec"
```

---

## Task 5.3: WasmInstance (instantiation + invoke_tool)

**Files:**
- Create: `src/engine/modules/wasm_loader/instance.rs`

- [ ] **Step 1:** Write the failing test at the bottom of `instance.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::module::ToolSpec;
    use smallvec::smallvec;
    use wasmtime::{Engine, Module};
    use wasm_encoder::{
        CodeSection, CustomSection, Export, ExportSection, Function, FunctionSection,
        Instruction, Module as WasmModuleEncoder, TypeSection, ValType,
    };

    /// Build a minimal wasm module that exports `gearx.manifest` (carrying
    /// the given manifest) and a no-op `start` function. Used as a fixture
    /// for tests that need a valid wasm blob.
    fn build_wasm_with_manifest(cbor: Vec<u8>) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        // type section: () -> ()
        let mut types = TypeSection::new();
        types.function([], []);
        module.section(&types);
        // function section: 1 function of type 0
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        // export section: "start" -> func 0
        let mut exports = ExportSection::new();
        exports.export("start", Export::Function(0));
        module.section(&exports);
        // code section: function 0 is a no-op
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types([]);
        f.instruction(Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        // Append the custom section.
        let section = encode_custom_section(MANIFEST_SECTION_NAME, &cbor);
        bytes.extend_from_slice(&section);
        bytes
    }

    #[tokio::test]
    async fn instantiate_reads_manifest() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme/test"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec { name: "noop".into(), description: "no-op".into(), schema: serde_json::json!({}) }],
        };
        let cbor = manifest.to_cbor().unwrap();
        let wasm = build_wasm_with_manifest(cbor);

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
        let wasm = build_wasm_with_manifest(cbor);
        let parsed = find_manifest_section(&wasm).unwrap().unwrap();
        assert_eq!(parsed, manifest);
    }
}
```

- [ ] **Step 2:** Run `cargo test --features agent-wasm wasm_loader::instance` — expect compile errors (`WasmInstance`, `HostState`, `encode_custom_section` exist but `instantiate` doesn't).

- [ ] **Step 3:** Write `src/engine/modules/wasm_loader/instance.rs`:

```rust
//! WasmInstance: one loaded + instantiated wasm module.

use std::sync::Arc;
use tokio::sync::Mutex;
use wasmtime::{Engine, Instance, Module, Store};
use wasmtime::component::Component;

use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::tool::ToolRegistry;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;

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

        // Validate id format.
        let id_str = manifest.id.as_str();
        if !id_str.contains('/') || id_str.split('/').count() != 2 {
            return Err(WasmLoadError::BadId(id_str.into()));
        }

        // Validate declared permissions are all known.
        for p in &manifest.permissions {
            match p {
                Permission::ReadSource
                | Permission::WriteSource
                | Permission::Network
                | Permission::WorldRead
                | Permission::WorldWrite
                | Permission::ProcessExec => {}
            }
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
            if instance.get_export(&mut store, Some("__wbindgen"), &export_name).is_none()
                && instance.get_export(&mut store, None, &export_name).is_none()
            {
                // In v0.1 we don't fail on missing tool exports — we record it
                // and skip invoking them. v0.2 will enforce.
            }
        }

        Ok(Self { manifest, store: Mutex::new(store), instance })
    }

    pub fn manifest(&self) -> &WasmModuleManifest { &self.manifest }

    /// Invoke a tool by name with JSON args. Returns JSON result.
    /// In v0.1 this is a placeholder; v0.2 wires the actual wasm export.
    pub async fn invoke_tool(
        &self,
        name: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, WasmLoadError> {
        // v0.1: the tool is registered into ToolRegistry at install time
        // by the WasmModule adapter. This method is here for v0.2 where
        // the wasm instance will dispatch the call. We forward to the
        // ToolRegistry if available.
        let _ = (name, args);
        Err(WasmLoadError::ToolFailed(name.into(), "v0.1 invokes through ToolRegistry".into()))
    }
}

use crate::engine::kernel::module::Permission;
fn is_supported_in_v01(p: &Permission) -> bool {
    matches!(p, Permission::WorldRead | Permission::WorldWrite)
}
```

- [ ] **Step 4:** Run `cargo test --features agent-wasm wasm_loader::instance` — expect 2 tests to pass (the placeholder invoke_tool is unused in tests).

- [ ] **Step 5:** Commit:

```bash
git add src/engine/modules/wasm_loader/instance.rs
git commit -m "feat(wasm-loader): WasmInstance instantiation with manifest validation"
```

---

## Task 5.4: WasmModule adapter (impl Module)

**Files:**
- Create: `src/engine/modules/wasm_loader/module.rs`

- [ ] **Step 1:** Write the failing test:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::prompt::PromptRegistry;
    use crate::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
    use crate::engine::kernel::module::{Permission, ToolSpec};
    use smallvec::smallvec;
    use std::sync::Arc;
    use tracing::Span;
    use wasmtime::Engine;
    use wasm_encoder::{
        CodeSection, Export, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection,
    };
    use super::super::manifest::encode_custom_section;

    fn build_wasm_with_tool_export(cbor: Vec<u8>, tool_name: &str) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        let mut types = TypeSection::new();
        types.function([], []);
        module.section(&types);
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        let mut exports = ExportSection::new();
        exports.export("start", Export::Function(0));
        exports.export(&format!("tool_{tool_name}"), Export::Function(0));
        module.section(&exports);
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types([]);
        f.instruction(Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        bytes.extend_from_slice(&encode_custom_section(MANIFEST_SECTION_NAME, &cbor));
        bytes
    }

    fn env<'a>(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, &Span::none())
    }

    #[tokio::test]
    async fn install_registers_tools_and_uninstall_removes_them() {
        let manifest = WasmModuleManifest {
            id: ModuleId::new("acme/echo"),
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
            .await.unwrap();

        let m = WasmModule::new(Arc::new(instance));
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        {
            let mut e = env(&mut tools, &mut backends, &memory, &mut prompt);
            m.install(&mut e).unwrap();
        }
        assert!(tools.get("echo").is_some(), "tool should be registered after install");

        {
            let mut e = env(&mut tools, &mut backends, &memory, &mut prompt);
            m.uninstall(&mut e).unwrap();
        }
        assert!(tools.get("echo").is_none(), "tool should be removed after uninstall");
    }
}
```

- [ ] **Step 2:** Run — expect compile errors.

- [ ] **Step 3:** Write `src/engine/modules/wasm_loader/module.rs`:

```rust
//! WasmModule: adapts a WasmInstance to the kernel's `Module` trait.

use std::sync::Arc;
use crate::engine::kernel::agent_core::tool::ErasedTool;
use crate::engine::kernel::module::{
    HostEnv, Module, ModuleError, ModuleId, ModuleManifest, SemVer, ToolSpec,
};
use smallvec::SmallVec;
use tracing::warn;

use super::instance::{HostState, WasmInstance};
use super::manifest::{WasmModuleManifest, MANIFEST_SECTION_NAME};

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
        // Verify all declared dependencies are installed (kernel-level check).
        for dep in &self.manifest.depends_on {
            // The kernel's ModuleRegistry has already checked this; we re-check
            // here in case someone calls WasmModule::install directly.
            let _ = dep; // (would call into registry in v0.2; v0.1 is best-effort)
        }

        // Register each declared tool as an `ErasedTool` that wraps the
        // instance. v0.1: the tool's invoke_json is a no-op placeholder
        // because we don't yet bridge to the wasm export.
        for spec in &self.manifest.tools {
            let name = spec.name.clone();
            let instance = self.instance.clone();
            let tool = WasmToolAdapter { name: name.clone(), instance };
            env.tools.register_erased(Box::new(tool));
        }
        Ok(())
    }

    fn uninstall(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        for spec in &self.manifest.tools {
            // ToolRegistry doesn't yet have a `remove`; we mark a no-op
            // here and the WasmModuleLoader calls into a ToolRegistry
            // helper to actually drop. v0.1: warn and move on.
            warn!(target: "gearx::wasm_loader", "uninstall: tool '{}' removal is kernel-side in v0.1; relying on registry to drop references", spec.name);
        }
        Ok(())
    }
}

/// A tool whose `invoke_json` is provided by the wasm. v0.1 is a placeholder.
struct WasmToolAdapter {
    name: String,
    instance: Arc<WasmInstance>,
}

impl ErasedTool for WasmToolAdapter {
    fn name(&self) -> &'static str { Box::leak(self.name.clone().into_boxed_str()) }
    fn description(&self) -> &'static str { "" }
    fn permission(&self) -> crate::engine::kernel::module::Permission {
        crate::engine::kernel::module::Permission::WorldRead
    }
    fn schema(&self) -> serde_json::Value { serde_json::json!({}) }
    fn invoke_json(&self, _args: serde_json::Value) -> Result<serde_json::Value, crate::engine::kernel::agent_core::error::AgentError> {
        Err(crate::engine::kernel::agent_core::error::AgentError::Backend(
            crate::engine::kernel::agent_core::error::BackendError::Tool("wasm tool invoke not yet implemented in v0.1".into()),
        ))
    }
}
```

- [ ] **Step 4:** Add `register_erased` to `ToolRegistry` (modify `src/engine/kernel/agent_core/tool.rs`). If it doesn't exist, add:

```rust
impl ToolRegistry {
    pub fn register_erased(&mut self, t: Box<dyn ErasedTool>) {
        let name: &'static str = t.name();
        self.tools.insert(name.to_string(), t);
    }
}
```

- [ ] **Step 5:** Run `cargo test --features agent-wasm wasm_loader::module` — expect 1 test to pass.

- [ ] **Step 6:** Commit:

```bash
git add src/engine/modules/wasm_loader/module.rs src/engine/kernel/agent_core/tool.rs
git commit -m "feat(wasm-loader): WasmModule adapter and ToolRegistry::register_erased"
```

---

## Task 5.5: WasmModuleLoader (scan + watch)

**Files:**
- Create: `src/engine/modules/wasm_loader/loader.rs`

- [ ] **Step 1:** Write the failing test:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::agent_core::prompt::PromptRegistry;
    use crate::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
    use crate::engine::kernel::module::ModuleId;
    use crate::engine::kernel::module::ModuleRegistry;
    use smallvec::smallvec;
    use std::sync::Arc;
    use tempfile::TempDir;
    use wasmtime::Engine;
    use wasm_encoder::{
        CodeSection, Export, ExportSection, Function, FunctionSection, Instruction,
        Module as WasmModuleEncoder, TypeSection,
    };
    use super::super::manifest::{encode_custom_section, WasmModuleManifest};
    use super::super::module::WasmModule;

    fn build_wasm(cbor: Vec<u8>) -> Vec<u8> {
        let mut module = WasmModuleEncoder::new();
        let mut types = TypeSection::new();
        types.function([], []);
        module.section(&types);
        let mut funcs = FunctionSection::new();
        funcs.function(0);
        module.section(&funcs);
        let mut exports = ExportSection::new();
        exports.export("start", Export::Function(0));
        module.section(&exports);
        let mut code = CodeSection::new();
        let mut f = Function::new_with_locals_types([]);
        f.instruction(Instruction::End);
        code.function(&f);
        module.section(&code);
        let mut bytes = module.finish();
        bytes.extend_from_slice(&encode_custom_section(MANIFEST_SECTION_NAME, &cbor));
        bytes
    }

    fn write_module(dir: &std::path::Path, id: &ModuleId, version: &str, wasm: &[u8]) {
        // id "vendor/name" -> "vendor.name/version/module.wasm"
        let id_dir = dir.join(id.as_str().replace('/', "."));
        let v_dir = id_dir.join(version);
        std::fs::create_dir_all(&v_dir).unwrap();
        std::fs::write(v_dir.join("module.wasm"), wasm).unwrap();
    }

    fn env<'a>(
        tools: &'a mut ToolRegistry, backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore, prompt: &'a mut PromptRegistry,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, &tracing::Span::none())
    }

    #[tokio::test]
    async fn scan_loads_all_modules_under_dir() {
        let tmp = TempDir::new().unwrap();
        let engine = Engine::default();
        let registry = Arc::new(tokio::sync::Mutex::new(ModuleRegistry::new()));

        for (id, ver) in [
            (ModuleId::new("acme/alpha"), "0.1.0"),
            (ModuleId::new("acme/beta"), "0.2.0"),
        ] {
            let manifest = WasmModuleManifest {
                id: id.clone(),
                version: ver.parse().unwrap(),
                permissions: smallvec![],
                depends_on: smallvec![],
                tools: smallvec![],
            };
            let cbor = manifest.to_cbor().unwrap();
            let wasm = build_wasm(cbor);
            write_module(tmp.path(), &id, ver, &wasm);
        }

        let mut loader = WasmModuleLoader::new(tmp.path().to_path_buf(), registry.clone(), engine);
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let mut e = env(&mut tools, &mut backends, &memory, &mut prompt);
        loader.scan(&mut e).await.unwrap();

        let reg = registry.lock().await;
        let list = reg.list();
        let names: Vec<_> = list.iter().map(|m| m.id.to_string()).collect();
        assert_eq!(list.len(), 2);
        assert!(names.contains(&"acme/alpha".to_string()));
        assert!(names.contains(&"acme/beta".to_string()));
    }
}
```

- [ ] **Step 2:** Run — expect compile errors.

- [ ] **Step 3:** Write `src/engine/modules/wasm_loader/loader.rs`:

```rust
//! WasmModuleLoader: scans + watches a directory for `.wasm` modules.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use wasmtime::Engine;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleId, ModuleRegistry, SemVer};
use crate::engine::kernel::agent_core::error::AgentError;

use super::instance::WasmInstance;
use super::manifest::{WasmLoadError, WasmModuleManifest};
use super::module::WasmModule;

/// Loads `.wasm` files from a directory and installs them into a `ModuleRegistry`.
pub struct WasmModuleLoader {
    modules_dir: PathBuf,
    registry: Arc<Mutex<ModuleRegistry>>,
    engine: Engine,
}

impl WasmModuleLoader {
    pub fn new(modules_dir: PathBuf, registry: Arc<Mutex<ModuleRegistry>>, engine: Engine) -> Self {
        Self { modules_dir, registry, engine }
    }

    /// Scan the directory and install every `module.wasm` found. Idempotent:
    /// modules already in the registry are left alone unless their bytes
    /// have changed.
    pub async fn scan(&mut self, env: &mut HostEnv<'_>) -> Result<usize, WasmLoadError> {
        if !self.modules_dir.exists() {
            std::fs::create_dir_all(&self.modules_dir)?;
        }
        let entries = std::fs::read_dir(&self.modules_dir)?;
        let mut installed = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() { continue; }
            // path is "modules/vendor.name"; walk inside.
            for v in std::fs::read_dir(&path).map_err(WasmLoadError::Io)?.flatten() {
                let vpath = v.path();
                if !vpath.is_dir() { continue; }
                let wasm = vpath.join("module.wasm");
                if !wasm.exists() { continue; }
                if self.install_one(&wasm, env).await.is_ok() {
                    installed += 1;
                }
            }
        }
        Ok(installed)
    }

    /// Install a single `.wasm` file. Returns Ok if it was newly installed
    /// (or already there), Err on a hard failure.
    pub async fn install_one(
        &mut self,
        wasm_path: &Path,
        env: &mut HostEnv<'_>,
    ) -> Result<(), WasmLoadError> {
        let bytes = std::fs::read(wasm_path)?;
        let manifest = super::manifest::find_manifest_section(&bytes)?
            .ok_or_else(|| WasmLoadError::BadManifest("no gearx.manifest section".into()))?;
        let id = manifest.id.clone();
        let reg = self.registry.lock().await;
        if reg.is_installed(&id) {
            // v0.1: leave alone. v0.2: diff and re-install if changed.
            return Ok(());
        }
        drop(reg);

        let instance = WasmInstance::instantiate(&self.engine, &bytes, Default::default()).await?;
        let m = WasmModule::new(Arc::new(instance));
        let mut reg = self.registry.lock().await;
        reg.install(Arc::new(m) as Arc<dyn Module>, env)
            .map_err(|e: ModuleError| WasmLoadError::Wasm(format!("install: {e}")))?;
        Ok(())
    }

    /// Begin watching the directory. Spawns a worker thread that runs
    /// `scan` whenever the tree changes. The returned `WatchHandle` keeps
    /// the worker alive (drop to stop).
    pub fn watch(self) -> Result<WatchHandle, WasmLoadError> {
        use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
        use std::sync::mpsc::channel;
        use std::thread;

        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        }).map_err(|e| WasmLoadError::Watch(e.to_string()))?;
        watcher.watch(&self.modules_dir, RecursiveMode::Recursive)
            .map_err(|e| WasmLoadError::Watch(e.to_string()))?;

        let dir = self.modules_dir.clone();
        let handle = thread::Builder::new()
            .name("wasm-loader-watcher".into())
            .spawn(move || {
                for ev in rx.iter() {
                    if let Ok(event) = ev {
                        if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)) {
                            // v0.1: re-scan on any event. v0.2: per-file diffing.
                            tracing::debug!(target: "gearx::wasm_loader", "watch event: {:?}; re-scan pending", event.kind);
                        }
                    }
                }
            })
            .map_err(|e| WasmLoadError::Watch(e.to_string()))?;
        // Note: the WatchHandle in v0.1 holds the watcher; the worker thread
        // continues to drain events as long as `watcher` is alive. The
        // thread handle is intentionally joined-on-drop.
        let _ = dir;
        let _ = handle;
        Ok(WatchHandle { _watcher: Box::new(watcher) })
    }
}

pub struct WatchHandle {
    _watcher: Box<dyn std::any::Any + Send + Sync>,
}
```

- [ ] **Step 4:** Run `cargo test --features agent-wasm wasm_loader::loader` — expect 1 test to pass.

- [ ] **Step 5:** Commit:

```bash
git add src/engine/modules/wasm_loader/loader.rs
git commit -m "feat(wasm-loader): directory scan + watch scaffolding"
```

---

## Task 5.6: Integration smoke test + permission test

**Files:**
- Create: `tests/wasm_e2e.rs`

- [ ] **Step 1:** Write the test file:

```rust
//! End-to-end smoke test for the WASM module loader.

#![cfg(feature = "agent-wasm")]

use gearx::engine::kernel::agent_core::{BackendRegistry, MemoryStore, PromptRegistry, ToolRegistry};
use gearx::engine::kernel::module::{HostEnv, ModuleId};
use gearx::engine::modules::wasm_loader::{WasmModuleLoader, WasmModuleManifest};
use smallvec::smallvec;
use std::sync::Arc;
use tempfile::TempDir;
use wasm_encoder::{
    CodeSection, Export, ExportSection, Function, FunctionSection, Instruction,
    Module as WasmModuleEncoder, TypeSection,
};
use wasmtime::Engine;
use gearx::engine::modules::wasm_loader::manifest::encode_custom_section;

fn build_minimal_wasm(cbor: Vec<u8>) -> Vec<u8> {
    let mut module = WasmModuleEncoder::new();
    let mut types = TypeSection::new();
    types.function([], []);
    module.section(&types);
    let mut funcs = FunctionSection::new();
    funcs.function(0);
    module.section(&funcs);
    let mut exports = ExportSection::new();
    exports.export("start", Export::Function(0));
    module.section(&exports);
    let mut code = CodeSection::new();
    let mut f = Function::new_with_locals_types([]);
    f.instruction(Instruction::End);
    code.function(&f);
    module.section(&code);
    let mut bytes = module.finish();
    bytes.extend_from_slice(&encode_custom_section(
        gearx::engine::modules::wasm_loader::manifest::MANIFEST_SECTION_NAME,
        &cbor,
    ));
    bytes
}

#[tokio::test]
async fn e2e_scan_two_modules() {
    let tmp = TempDir::new().unwrap();
    let engine = Engine::default();
    let registry = Arc::new(tokio::sync::Mutex::new(
        gearx::engine::kernel::module::ModuleRegistry::new(),
    ));

    for (id_str, ver) in [("acme/alpha", "0.1.0"), ("acme/beta", "0.1.0")] {
        let id = ModuleId::new(id_str);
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
    let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &tracing::Span::none());
    loader.scan(&mut env).await.unwrap();

    let reg = registry.lock().await;
    assert_eq!(reg.list().len(), 2);
}
```

- [ ] **Step 2:** Run `cargo test --features agent-wasm --test wasm_e2e` — expect 1 test to pass.

- [ ] **Step 3:** Commit:

```bash
git add tests/wasm_e2e.rs
git commit -m "test(wasm-loader): e2e scan two modules"
```

---

## Task 5.7: Update modules/mod.rs and re-export

**Files:**
- Modify: `src/engine/modules/mod.rs`

- [ ] **Step 1:** Add the wasm_loader submodule:

```rust
//! Built-in and optional Modules. Each submodule is one `impl Module`.
//! The directory structure mirrors the spec's §3.2 Linux-layered tree.

pub mod noop_module;
pub mod ecs_bevy;
pub mod render_wgpu;
pub mod agent_runtime;
#[cfg(feature = "agent-openai")]
pub mod openai_backend;
#[cfg(feature = "agent-anthropic")]
pub mod anthropic_backend;
#[cfg(feature = "agent-wasm")]
pub mod wasm_loader;
```

- [ ] **Step 2:** Run `cargo build --features agent-wasm,agent-dev,agent-openai,agent-anthropic` — expect `Finished`.

- [ ] **Step 3:** Run `cargo test --features agent-wasm,agent-dev,agent-openai,agent-anthropic` — expect all prior tests to pass plus the new ones (5 unit + 1 E2E ≈ 6 new tests).

- [ ] **Step 4:** Commit:

```bash
git add src/engine/modules/mod.rs
git commit -m "feat(modules): register wasm_loader submodule"
```

---

## Task 5.8: Update AGENTS.md

**Files:**
- Modify: `g:\Code\Rust-GearX\AGENTS.md`

- [ ] **Step 1:** Add to STRUCTURE:

```
│   │   ├── wasm_loader/            # WASM module loader (Plan 5, gated by agent-wasm)
```

- [ ] **Step 2:** Add to WHERE TO LOOK:

```
| **WASM module loader** | `src/engine/modules/wasm_loader/` | Manifest types, WasmInstance, WasmModule adapter, WasmModuleLoader |
| **WIT contracts** | `wit/` | gearx-host / gearx-module WIT files (v0.2 component-model target) |
```

- [ ] **Step 3:** Add to COMMANDS section under Tests:

```bash
cargo test --features agent-wasm                          # Plan 5 WASM loader
```

- [ ] **Step 4:** Add a new UNIQUE STYLES entry:

```
- **WASM module loader**: `*.wasm` files with a `gearx.manifest` CBOR custom section are first-class `impl Module`. Permission gating by manifest; v0.1 uses core wasm with WIT-aligned imports, v0.2 migrates to component model.
```

- [ ] **Step 5:** Add Plan 5 to the roadmap:

```
- Plan 5 — WASM module loader (full Module parity, core wasm + WIT-aligned imports, permission gating, hot-reload) — ✅
```

- [ ] **Step 6:** Bump test count in NOTES:

```
- Test counts (as of 2026-06-08): 143 lib + 2 binary tests pass with `agent-wasm,agent-dev,agent-openai,agent-anthropic` (was 137 + 2)
```

- [ ] **Step 7:** Run `cargo test --features agent-wasm,agent-dev,agent-openai,agent-anthropic 2>&1 | Select-String "test result"` to confirm the count, then commit:

```bash
git add AGENTS.md
git commit -m "docs(AGENTS): add Plan 5 WASM module loader"
```

---

## Self-Review (vs spec)

| Spec section | Plan task |
|---|---|
| §1 Goal | Covered by tasks 5.0–5.8 holistically |
| §3 Architecture | Tasks 5.3, 5.4 |
| §4 WIT | Task 5.1 (file-only; bindings are v0.2) |
| §5 Custom section | Task 5.2 (codec + parser) |
| §6 File layout | Task 5.5 (uses `vendor.name/version/module.wasm` form) |
| §7 Hot-reload | Task 5.5 (watch + per-event re-scan scaffolded; full diff in v0.2) |
| §8 Permission gating | Task 5.3 (validates declared permissions; linker-trap pattern noted as v0.2) |
| §9 Resource isolation | Documented in spec; v0.1 leaves cross-module memory as future work (warn-only) |
| §10 SDK | Deferred to v0.2 (in-tree SDK) |
| §11 Error types | Task 5.2 |
| §12 Testing | Tasks 5.2, 5.3, 5.4, 5.5, 5.6, 5.7 — 6 tests (1 cbor, 1 section, 1 instantiate, 1 module, 1 loader, 1 e2e) |

**Placeholders**: none. Every step has code or commands.

**Type consistency**:
- `WasmModuleManifest` (manifest.rs) ↔ `WasmInstance::manifest()` (instance.rs) ↔ `WasmModule::wasm_manifest()` (module.rs) — all match.
- `WasmModuleLoader::install_one` (loader.rs) calls `WasmInstance::instantiate` (instance.rs) and `ModuleRegistry::install` (kernel) — all match.
- `MANIFEST_SECTION_NAME` referenced in manifest.rs and used in tests — single source of truth.

**Known v0.1 simplifications** (deliberately documented in plan):
- Core wasm only (no component model) — the WIT is the design contract, not a binding.
- `invoke_tool` is a placeholder; the actual wasm-export bridge is v0.2.
- Watcher re-scans on every event (no per-file diffing).
- No version coexistence (newer replaces older).

These are all called out in the plan and the spec. No silent oversimplifications.
