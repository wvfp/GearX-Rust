# Plan 5: WASM Module Loader — Design Spec

**Date:** 2026-06-08
**Status:** Approved
**Author:** brainstorming session
**Supersedes:** none

## 1. Goal

Let `.wasm` files act as drop-in replacements for Rust `impl Module` in the GearX engine. A WASM module installs into the existing `ModuleRegistry` and, once installed, is indistinguishable from a native module: it can register Tools, log to the host's `tracing` span, append to `MemoryStore`, and invoke peer Tools. The dev and runtime paths both benefit — first-class hot-pluggable community modules, untrusted-code sandbox, and the engine itself becomes a "Linux-like" kernel where even game logic can be swapped at runtime.

## 2. Non-Goals (v0.1)

- Async tools (network calls). Tracked for v0.2.
- Cross-call host resource handles (memory cells, etc.). v0.2.
- Remote package fetch / signature verification. v0.2.
- Multiple installed versions of the same `ModuleId`. v0.1 keeps only the latest.
- Cross-language SDKs (Go / Python). v0.1 publishes the WIT; authors bindgen themselves.
- Hot-reload state migration (an upgraded module starts a fresh LLM history).

## 3. Architecture

```
┌─────────────────────────────────────────────────────────────┐
│  EngineHost / gearx-demo                                    │
│      │                                                      │
│      ├── ModuleRegistry  (existing, untouched)              │
│      │       │                                              │
│      │       └── WasmModule: Arc<dyn Module>  ←── adapter   │
│      │             │                                        │
│      │             └── WasmInstance (wasmtime)              │
│      │                    │                                 │
│      │                    └── component (wasm32-wasip2)     │
│      │                          implements gearx:module     │
│      │                          imports gearx:host          │
│      │                                                      │
│      └── WasmModuleLoader: Watch<PathBuf> → install/upgrade │
└─────────────────────────────────────────────────────────────┘
```

**Key boundaries**:

- `ModuleRegistry` does not know about WASM. It only sees `Arc<dyn Module>`. The `WasmModule` adapter implements `Module` and forwards to `WasmInstance`.
- `WasmInstance` is the wasmtime component-model binding. It owns the `Store<HostState>` and the imports the host was willing to provide.
- The host (kernel) controls which imports are *defined* on the linker before instantiation. A module whose manifest does not declare `Permission::Network` does not get a `host.network` import — instantiation fails with `import-not-satisfied`. This is deny-by-default.
- WIT defines the *interface contract*. The custom section `gearx.manifest` carries the *runtime metadata* (version, permissions, dependency list, tool specs) as CBOR.

## 4. WIT Interfaces

### 4.1 `gearx:host/api@0.1.0`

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
    import backend;     // gated by Permission::WorldWrite
    import prompt;
}
```

### 4.2 `gearx:module/api@0.1.0`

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

## 5. Custom Section Format

The wasm file embeds one custom section named `gearx.manifest`. The body is a CBOR-encoded `module-manifest` record (matching the WIT record in §4.2). The host reads it during `instantiate` *before* linking imports, so that the import set is decided before wasmtime resolves them.

Why CBOR over JSON: zero-copy decode in wasmtime-friendly byte ranges, smaller, forward-compatible (additive field evolution), and avoids `serde_json::Value` overhead in the kernel hot path.

Why a custom section and not a sibling `.json` file: single-file deployment. The `.wasm` is the artifact. A user can `cp module.wasm /srv/gearx/modules/foo/0.1.0/` and that's it.

## 6. File Layout on Disk

```
modules/
├── acme.echo-tool/
│   ├── 0.1.0/
│   │   └── module.wasm
│   └── 0.2.0/
│       └── module.wasm
└── gearx.fibonacci/
    └── 0.1.0/
        └── module.wasm
```

- `<id>` directory: `ModuleId("acme/echo-tool")` → `acme.echo-tool/` (slash is replaced by `.` because POSIX filesystems don't love directories named with slashes).
- `<version>` directory: SemVer literal (`0.1.0`).
- `module.wasm`: the only required file in a version dir.
- No sibling files are read in v0.1.

## 7. Hot-Reload Semantics

The loader watches `modules/` recursively via `notify`. The event matrix:

| Event | Action |
|---|---|
| `acme.echo-tool/0.1.0/module.wasm` created | parse → install |
| `module.wasm` replaced (same id+version) | uninstall old → install new |
| `acme.echo-tool/0.2.0/module.wasm` created | uninstall 0.1.0 → install 0.2.0 (v0.1 keeps only latest) |
| `module.wasm` deleted | uninstall |
| Whole version dir deleted | uninstall |
| Files not named `module.wasm` | ignored |

Errors during install are logged at `error` level and the file is left untouched on disk (the user sees what went wrong and can fix it without race conditions).

## 8. Permission Gating

Permissions declared in the manifest map **directly** to which `gearx:host` interfaces the host provides:

| Permission | Interface provided |
|---|---|
| (always) | `log`, `time` |
| (always) | `memory` (limited to module's own keys — see §9) |
| (always) | `tool` (limited to peers, see §9) |
| `WorldWrite` | `backend`, `prompt` |
| `Network` | (future, not in v0.1) |
| `ReadSource` / `WriteSource` / `ProcessExec` | (future, not in v0.1) |

If a manifest declares a permission whose interface is not yet implemented in v0.1, instantiation fails with `WasmLoadError::UnsupportedPermission(Permission)`.

A manifest that declares *no* permissions still gets `log`, `time`, `memory`, `tool` (read-only views).

## 9. Resource Isolation (v0.1)

- **Memory**: every `memory.append(key, value)` is tagged with the module's `ModuleId`. The host refuses to read/write a key not tagged with the calling module. Cross-module memory is not exposed in v0.1 (the `memory.list` interface only returns *own* keys).
- **Tool calls**: a module can invoke any installed tool by name. The host does not yet scope the tool list by permission; this is documented as a known risk in v0.1 and tightened in v0.2 with a `PermissionPolicy` per tool.
- **Backend / Prompt registration**: allowed only with `WorldWrite`. The host verifies uniqueness.

## 10. Rust SDK (in-tree, `agent-wasm-sdk` feature)

```rust
use gearx_wasm_sdk::prelude::*;

#[derive(Serialize, Deserialize)]
struct AddArgs { a: i64, b: i64 }
#[derive(Serialize, Deserialize)]
struct AddOut  { sum: i64 }

#[tool(name = "add", description = "add two ints", permission = WorldRead)]
fn add(args: AddArgs) -> Result<AddOut, String> {
    Ok(AddOut { sum: args.a + args.b })
}

gearx_module! {
    id: "acme/math",
    version: "0.1.0",
    permissions: [WorldRead],
    depends_on: [],
    tools: [add],
}
```

- `#[tool]` is a proc-macro that records the function's signature for spec generation (name, description, JSON Schema derived from `Args`).
- `gearx_module!` is a declarative macro that wires the tool list, manifest, and WIT bindings into the component's `exports`.
- Compile target: `wasm32-wasip2`. Crates that need a WASM build set `[lib] crate-type = ["cdylib"]` and `target = "wasm32-wasip2"`.

The SDK is in-tree for v0.1 (faster iteration, no workspace split). The plan migrates it to a separate `gearx-wasm-sdk` crate in v0.2.

## 11. Error Types

```rust
#[derive(Debug, Error)]
pub enum WasmLoadError {
    #[error("read failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest custom section missing or malformed")]
    BadManifest,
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
}
```

Tool-level errors from the guest propagate as `AgentError::Backend(BackendError::Tool(...))` so the LLM sees a normal tool error string.

## 12. Testing Strategy

Six tests, all in the lib crate, all gated by `agent-wasm`:

1. **`manifest_from_wasm_bytes`**: hand-build a wasm with `wasm-encoder` carrying a known CBOR manifest; assert round-trip.
2. **`instantiate_with_minimal_permissions`**: a wasm that only uses `log`; assert success. A wasm that imports `backend` but the manifest has no `WorldWrite`; assert `PermissionDenied`.
3. **`tool_round_trip`**: a wasm exporting one `echo` tool; install into `ModuleRegistry`; call `ErasedTool::invoke_json({"msg":"hi"})`; assert `{"echoed":"hi"}` returned.
4. **`uninstall_removes_tools`**: install, then uninstall, assert `ToolRegistry` no longer contains the tool.
5. **`missing_dependency_fails`**: manifest declares `depends_on: ["foo/nonexistent"]`; assert `MissingDependency` error.
6. **`directory_scan_loads_all`**: create a tempdir with two valid wasm modules, call `WasmModuleLoader::scan`, assert both are in `ModuleRegistry::list()`.

Wasm fixture: the tests build the wasm bytes at test time using `wasm-encoder` rather than checking in prebuilt files. This keeps the test source self-contained and version-stable.

## 13. Open Questions for v0.2

- **Async tool calls**: when `wit-async` stabilizes, allow `func(name, args) -> future<result<string, string>>`.
- **Resource handles**: pass `MemoryStore` row IDs as `u64` handles so the guest can hold them across calls.
- **Multi-version install**: `ModuleRegistry` becomes `HashMap<ModuleId, BTreeMap<SemVer, InstalledModule>>`.
- **Remote packages**: `gearx://publisher/name@version` resolver with signature verification.
- **PermissionPolicy per tool**: each tool has a list of allowed caller `ModuleId`s.
