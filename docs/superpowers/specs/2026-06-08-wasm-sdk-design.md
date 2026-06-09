# Plan 7: WASM SDK + Third-Party Module Ecosystem — Design Spec

**Date:** 2026-06-09
**Status:** Draft (pre-implementation)
**Author:** brainstorming session
**Depends on:** Plan 5 (WASM module loader) — already shipped; Plan 6 (gRPC adapter) — already shipped

## 1. Goal

Turn the Plan 5 WASM loader into a viable authoring and distribution platform. Three things land in v0.1:

1. **`gearx-sdk` library crate** — a Rust SDK that third-party module authors `cargo add` to their own projects, exposing `ManifestBuilder`, a `tool!` procedural macro, host import declarations, and a build-time helper to inject the manifest.
2. **`gearx-sdk-cli` binary** — four subcommands (`init`, `build`, `validate`, `install`) that scaffold a new module, build it, validate the produced `.wasm`, and copy it into the engine's module registry.
3. **Pubgrub-based dependency resolution** — modules declare `depends_on: [{id, semver_req}]` in their manifest; the engine's `WasmModuleLoader::scan_with_deps` solves a constraint system and produces a topologically-ordered `InstallPlan`.

The deliverable is a complete local-authoring loop: a developer runs `gearx-sdk init my-mod` → edits one file → `gearx-sdk build` → `gearx-sdk install` → the engine has the module loaded.

## 2. Non-Goals (v0.1)

- **Remote fetching.** No `gearx-sdk install <git-url>`. v0.2.
- **Registry / OCI publishing.** No `gearx-sdk publish`. v0.2.
- **Multi-version coexistence.** The loader still keeps only the latest installed version per `ModuleId` (Plan 5 behavior unchanged).
- **Async tools, cross-call handles, file system access.** Limited to `log` / `kv` / `http` host imports for v0.1.
- **Cross-language SDKs (Go / Python).** v0.1 ships Rust only; the WIT remains the source of truth for future bindings.
- **Module signing / verification.** Deferred to v0.2 alongside remote fetching.

## 3. Architecture

### 3.1 Cargo Workspace Layout

```
gearx-workspace/                            # becomes the repo root
├── Cargo.toml                              # [workspace] members = [...]
├── crates/
│   ├── gearx-kernel-types/                 # ★ NEW: pure-data schema
│   │   ├── src/
│   │   │   ├── lib.rs
│   │   │   ├── module_id.rs                # ModuleId
│   │   │   ├── semver.rs                   # SemVer, SemVerReq
│   │   │   ├── permission.rs               # Permission
│   │   │   └── wasm_manifest.rs            # WasmModuleManifest, ToolSpec, Dep
│   │   └── Cargo.toml                      # no_std-friendly, zero deps
│   ├── gearx/                              # MOVED from src/: the engine
│   │   ├── src/  proto/  wit/  tests/  Cargo.toml  build.rs
│   │   └── ... (Plan 5 wasm_loader + everything else)
│   ├── gearx-sdk/                          # ★ NEW: third-party module SDK
│   │   ├── src/
│   │   │   ├── lib.rs                      # re-exports
│   │   │   ├── manifest.rs                 # ManifestBuilder
│   │   │   ├── tool.rs                     # (re-export) tool! macro
│   │   │   ├── host.rs                     # extern "C" host imports
│   │   │   └── builder.rs                  # inject_via_build_script
│   │   ├── wit/                            # mirror of gearx/wit/
│   │   └── Cargo.toml
│   ├── gearx-sdk-macros/                   # ★ NEW: procedural macro crate
│   │   ├── src/lib.rs                      # #[tool] proc macro
│   │   └── Cargo.toml
│   └── gearx-sdk-cli/                      # ★ NEW: CLI binary
│       ├── src/
│       │   ├── main.rs                     # clap dispatch
│       │   ├── init.rs / build.rs / validate.rs / install.rs
│       │   └── error.rs
│       └── Cargo.toml
├── examples/
│   └── greeter_wasm/                       # ★ NEW: real sample module
│       ├── Cargo.toml                      # crate-type = ["cdylib"]
│       ├── build.rs                        # calls gearx_sdk::builder::default
│       └── src/lib.rs                      # tool!(name="greet", ...)
├── modules/                                # default registry install dir
└── tests/                                  # integration tests
    └── wasm_workspace_e2e.rs               # ★ NEW: cross-crate E2E
```

### 3.2 Crate Dependency Graph

```
                        ┌────────────────────┐
                        │  gearx-kernel-types│  (zero deps; pure data)
                        └─────────┬──────────┘
                                  │
        ┌─────────────────────────┼─────────────────────────┐
        │                         │                         │
        ▼                         ▼                         ▼
   ┌────────┐              ┌──────────┐              ┌──────────┐
        │ gearx  │              │ gearx-sdk│              │ gearx-sdk│
        │ (eng.) │              │  (lib)   │              │  -macros │
        └────────┘              └─────┬────┘              └────┬─────┘
                                      │                       │
                                      └─────────┐             │
                                                ▼             │
                                      ┌────────────────┐      │
                                      │ gearx-sdk-cli  │      │
                                      │    (bin)       │ ◄────┘
                                      └────────────────┘
                                       (cli pulls macros via sdk re-export)
```

The `gearx` engine and `gearx-sdk-cli` are **not** in a workspace-internal dependency relationship: they only meet through the `.wasm` file on disk.

- `gearx-kernel-types` has no internal deps; only `serde`, `serde_json` (for `Eq`-friendly hashing of manifest), `ciborium`, `thiserror`.
- `gearx-sdk` depends on `gearx-kernel-types` + `wasm-encoder` + `ciborium` + `serde` + `serde_json`.
- `gearx-sdk-macros` depends on `proc-macro2`, `quote`, `syn`.
- `gearx-sdk-cli` depends on `gearx-sdk` + `gearx-kernel-types` + `clap`. It does **not** depend on `gearx`: the `install` subcommand is purely a file copy (see §5.4); the engine's `WasmModuleLoader` does the actual `ModuleRegistry::install` on its next `scan_with_deps()`.
- `gearx` (engine) depends on `gearx-kernel-types` (replaces inline `ModuleId` / `SemVer` / `WasmModuleManifest`).
- `examples/greeter_wasm` is a normal cargo workspace member, deps = `gearx-sdk`.

### 3.3 Component Boundaries

| Component | Lives in | Knows about | Does NOT know about |
|-----------|----------|-------------|---------------------|
| `gearx-kernel-types` | workspace | `serde`, `ciborium` | `wasmtime`, `tokio`, `clap`, anything async |
| `gearx-sdk` lib | workspace | `gearx-kernel-types`, `wasm-encoder` | engine internals, `ModuleRegistry`, `WasmInstance` |
| `gearx-sdk-macros` | workspace | `proc-macro2`, `quote`, `syn`, `gearx-sdk` | engine, build process |
| `gearx-sdk-cli` | workspace | `clap`, `gearx-sdk`, `gearx-kernel-types`, `gearx` (for install only) | wasmtime |
| `gearx` engine | workspace | `gearx-kernel-types`, `wasmtime` | `gearx-sdk` (modules are loaded as .wasm, not as cargo deps) |

The decoupling point is the **`.wasm` binary + CBOR manifest** in the custom section. The engine never imports the SDK; the SDK never imports the engine. The CLI is the only component that touches both.

### 3.4 Module Authoring Loop

```
$ cargo install gearx-sdk-cli                # (or: cargo run -p gearx-sdk-cli -- init ...)
$ gearx-sdk init greeter
$ cd greeter
$ # edit src/lib.rs: tool!(name = "greet", fn handle(args: GreetArgs) -> GreetOut { ... })
$ gearx-sdk build
   ↳ cargo build --target wasm32-unknown-unknown --release
   ↳ build.rs (gearx-sdk::builder::default) injects gearx.manifest from CARGO_PKG_NAME/VERSION
$ gearx-sdk validate target/wasm32-.../greeter.wasm
$ gearx-sdk install target/wasm32-.../greeter.wasm --registry ../modules
$ cd .. && cargo run --bin gearx-demo       # engine scans ./modules, registers greeter
```

## 4. SDK Library API

### 4.1 `gearx-sdk` lib (re-exports)

```rust
// crates/gearx-sdk/src/lib.rs
pub use gearx_kernel_types::{
    ModuleId, SemVer, SemVerReq, Permission, ToolSpec, Dep, WasmModuleManifest,
};
pub use gearx_sdk_macros::tool;
pub use crate::manifest::ManifestBuilder;
pub use crate::host;            // log / kv / http namespaces
pub use crate::builder;         // inject_via_build_script, default_build
```

### 4.2 `ManifestBuilder`

```rust
let manifest = ManifestBuilder::new("acme/echo", semver!(0, 1, 0))
    .description("echoes back user input")
    .permission(Permission::WorldRead)
    .permission(Permission::Network)
    .tool(ToolSpec { name: "echo".into(), description: "echoes text".into() })
    .tool(ToolSpec { name: "shout".into(), description: "echoes in upper case".into() })
    .depends_on(Dep::range("vendor/log", ">=0.1, <0.3"))
    .build()?;     // -> WasmModuleManifest, validated

manifest.to_cbor()?; // → Vec<u8> for custom-section injection
```

Validation in `build()`:
- id matches `vendor/name` regex
- ≥ 1 tool declared
- permission list non-empty (must declare at least one)
- tool names are unique
- version is non-zero major (0.x semver is allowed but warns on `build()` if `x` is even)

### 4.3 `#[tool]` Procedural Macro

```rust
use gearx_sdk::tool;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct GreetArgs { name: String }

#[derive(Serialize)]
struct GreetOut  { message: String }

#[tool]
fn greet(args: GreetArgs) -> GreetOut {
    GreetOut { message: format!("hello, {}", args.name) }
}
```

Macro expansion (one per `#[tool]` function):

```rust
#[no_mangle]
pub extern "C" fn gearx_tool_greet(args_ptr: *mut u8, args_len: usize) -> i64 {
    use gearx_sdk::host;
    // SAFETY: ABI contract — caller passes (ptr, len) for serialized args.
    let args_bytes = unsafe { std::slice::from_raw_parts(args_ptr, args_len) };
    let args: GreetArgs = match serde_json::from_slice(args_bytes) {
        Ok(a) => a,
        Err(e) => return encode_error(&e.to_string()),
    };
    let out = greet(args);
    let out_bytes = match serde_json::to_vec(&out) {
        Ok(b) => b,
        Err(e) => return encode_error(&e.to_string()),
    };
    // Pack (ptr<<32 | len) into i64 return.
    let len = out_bytes.len() as i64;
    let buf = out_bytes.as_ptr() as i64;
    (buf << 32) | len
}
```

The macro also emits a hidden `#[link_section = "gearx_tools"]` static so the loader can discover tool names without parsing the function name suffix.

### 4.4 Host Imports

```rust
// crates/gearx-sdk/src/host.rs
#[link(wasm_import_module = "gearx")]
extern "C" {
    fn __gearx_log(level: u32, ptr: *const u8, len: usize);
    fn __gearx_kv_get(key_ptr: *const u8, key_len: usize) -> i64;     // packed (ptr<<32 | len)
    fn __gearx_kv_set(key_ptr: *const u8, key_len: usize, val_ptr: *const u8, val_len: usize) -> i32;
    fn __gearx_http_request(method: u32, url_ptr: *const u8, url_len: usize,
                            body_ptr: *const u8, body_len: usize) -> i64;
}

pub mod log {
    pub fn trace(msg: &str) { unsafe { super::__gearx_log(0, msg.as_ptr(), msg.len()) } }
    pub fn info(msg: &str)  { unsafe { super::__gearx_log(1, msg.as_ptr(), msg.len()) } }
    pub fn warn(msg: &str)  { unsafe { super::__gearx_log(2, msg.as_ptr(), msg.len()) } }
    pub fn error(msg: &str) { unsafe { super::__gearx_log(3, msg.as_ptr(), msg.len()) } }
}

pub mod kv {
    pub fn get(key: &str) -> Option<String> { /* unpack, read, repack */ }
    pub fn set(key: &str, val: &str) -> Result<(), KvError> { /* ... */ }
}

pub mod http {
    pub fn get(url: &str) -> Result<String, HttpError> { /* ... */ }
    pub fn post(url: &str, body: &str) -> Result<String, HttpError> { /* ... */ }
}
```

v0.1 surface: `log` + `kv` + `http` (GET / POST). No filesystem, no world writes — those need stronger permission mediation in v0.2.

### 4.5 `builder::inject_via_build_script`

```rust
// crates/gearx-sdk/src/builder.rs
pub fn inject_via_build_script() {
    // Called from the module's build.rs.
    // Reads CARGO_PKG_NAME, CARGO_PKG_VERSION from env.
    // Locates the .wasm under OUT_DIR/<crate_name>.wasm (or, if missing,
    // target/wasm32-unknown-unknown/<profile>/<crate_name>.wasm).
    // Reads a sibling manifest.toml (created by the user) for full metadata.
    // Encodes the manifest, appends it as a custom section, writes to
    // OUT_DIR/<crate_name>.injected.wasm.
}
```

`manifest.toml` format (in module repo root):
```toml
[package]
id = "acme/echo"
description = "echoes back user input"

[[permissions]]
kind = "WorldRead"

[[permissions]]
kind = "Network"

[[tools]]
name = "echo"
description = "echoes text"

[[tools]]
name = "shout"
description = "echoes in upper case"

[[depends_on]]
id = "vendor/log"
range = ">=0.1, <0.3"
```

`inject_via_build_script` parses this, builds the manifest, injects it. The CLI `build` subcommand then just shells out to `cargo build`.

## 5. CLI Commands

### 5.1 `gearx-sdk init <name>`

Creates `./<name>/` with:
- `Cargo.toml` (crate-type = `["cdylib"]`, deps = `gearx-sdk`)
- `build.rs` calling `gearx_sdk::builder::inject_via_build_script`
- `src/lib.rs` (one `#[tool] fn handle(_: Empty) -> Empty { Empty }` example)
- `manifest.toml` (placeholder id `acme/<name>`, version `0.1.0`, one tool)
- `.gitignore` (target/)
- `README.md` (3-line quickstart)

### 5.2 `gearx-sdk build`

```rust
fn build(release: bool) -> Result<(), BuildError> {
    let status = Command::new("cargo")
        .arg("build")
        .arg("--target").arg("wasm32-unknown-unknown")
        .arg(if release { "--release" } else { "" })
        .status()?;
    if !status.success() { return Err(BuildError::CargoFailed(status.code())); }
    // Verify .wasm exists; build.rs already injected the manifest.
    let wasm_path = find_wasm_artifact()?;
    if !wasm_path.exists() { return Err(BuildError::WasmNotFound(wasm_path)); }
    println!("Built: {}", wasm_path.display());
    Ok(())
}
```

### 5.3 `gearx-sdk validate <wasm-path>`

```rust
fn validate(path: &Path) -> Result<(), ValidateError> {
    let bytes = std::fs::read(path)?;
    let manifest = gearx_sdk::builder::read_manifest(&bytes)?;  // parses custom section
    println!("id:           {}", manifest.id);
    println!("version:      {}", manifest.version);
    println!("description:  {}", manifest.description);
    println!("permissions:  {:?}", manifest.permissions);
    println!("tools:        {}", manifest.tools.len());
    for t in &manifest.tools { println!("  - {}: {}", t.name, t.description); }
    println!("depends_on:   {}", manifest.depends_on.len());
    for d in &manifest.depends_on { println!("  - {} {}", d.id, d.range); }

    // Check tool names exist as exports.
    let exports = gearx_sdk::builder::list_exports(&bytes)?;
    for t in &manifest.tools {
        let export_name = format!("gearx_tool_{}", t.name);
        if !exports.contains(&export_name) {
            return Err(ValidateError::MissingToolExport(t.name.clone(), export_name));
        }
    }
    Ok(())
}
```

### 5.4 `gearx-sdk install <wasm-path> --registry <dir>`

```rust
fn install(wasm: &Path, registry: &Path) -> Result<(), InstallError> {
    let bytes = std::fs::read(wasm)?;
    let manifest = gearx_sdk::builder::read_manifest(&bytes)?;
    let dest_dir = registry.join(manifest.id.as_str()).join(manifest.version.to_string());
    std::fs::create_dir_all(&dest_dir)?;
    let dest = dest_dir.join("module.wasm");
    std::fs::copy(wasm, &dest)?;
    println!("Installed: {}", dest.display());
    Ok(())
}
```

The CLI does **not** call `ModuleRegistry::install` directly — it just lays out files in the registry directory. The engine's `WasmModuleLoader` picks them up on next `scan()` (or `scan_with_deps()` for the dep-resolved path).

## 6. Dependency Resolution

### 6.1 Public API

```rust
// crates/gearx/src/engine/modules/wasm_loader/loader.rs
impl WasmModuleLoader {
    pub fn scan_with_deps(
        &self,
        dir: &Path,
    ) -> Result<InstallPlan, DepError> { ... }
}

pub struct InstallPlan {
    /// Topologically ordered wasm paths (deps first).
    pub order: Vec<PathBuf>,
}

pub enum DepError {
    Missing { id: ModuleId, requested_by: ModuleId },
    VersionConflict { id: ModuleId, want: SemVerReq, found: SemVer },
    Cycle(Vec<ModuleId>),
    Unsolvable(String),  // pubgrub::error::PubGrubError::report()
}

impl ModuleRegistry {
    pub fn apply_install_plan(&mut self, plan: InstallPlan) -> Result<(), InstallError> {
        for wasm in &plan.order {
            let instance = WasmInstance::instantiate(/* ... */)?;
            self.install(instance)?;  // existing Plan 5 path
        }
        Ok(())
    }
}
```

### 6.2 Resolution Algorithm

Use `pubgrub` 0.3:

1. **Inventory scan**: walk `dir`, parse each `.wasm`'s manifest → `Vec<(ModuleId, SemVer, PathBuf)>`.
2. **Build constraint set**:
   - **Root constraints** (one per available module): `id = x.y.z` (pinned to its own version, so the solver must pick exactly this one if it ends up needed).
   - **Dep constraints**: for each module `M` with `depends_on: [D]`, add `D.id = D.range` to `M`'s sub-tree.
3. **Solve** with `pubgrub::solver::resolve(...)` → `Vec<(ModuleId, SemVer)>`.
4. **Topological sort** on the selected subset using `depends_on` edges.
5. Return `InstallPlan { order: Vec<PathBuf> }`.

If any inventory module is **not selected** (no other module depends on it), it is silently dropped (matches Plan 5 behavior of "scan → install what's there").

### 6.3 Failure Modes

| Failure | Detection | Returned |
|---------|-----------|----------|
| A depends on `vendor/x` but no such module in dir | pubgrub reports no solution | `DepError::Missing { id, requested_by }` |
| `vendor/x@1.0` and `vendor/x@2.0` both in dir, A wants `^1`, B wants `^2` | pubgrub cannot pick one | `DepError::Unsolvable(report)` |
| A → B → A | cycle in `depends_on` graph | `DepError::Cycle([A, B])` (detected before solve) |
| A wants `vendor/x = 1.5`, dir has `1.4` and `1.6` | pubgrub reports no compatible version | `DepError::VersionConflict { id, want, found }` |

### 6.4 Error Reporting

`DepError::Unsolvable` carries the `pubgrub` `Report` serialized as a string. Engine logs it via `tracing::error!` with the full report. CLI prints it to stderr. Both produce identical output.

## 7. Test Strategy

### 7.1 Unit Tests

| Crate | Test | Verifies |
|-------|------|----------|
| `gearx-kernel-types` | `ModuleId::from_str` accept/reject | id regex |
| `gearx-kernel-types` | `SemVer::parse` + `SemVerReq::matches` | semver correctness |
| `gearx-kernel-types` | `WasmModuleManifest` CBOR roundtrip | codec stability |
| `gearx-sdk` | `ManifestBuilder::build()` happy path | builder API |
| `gearx-sdk` | `ManifestBuilder::build()` rejects missing id vendor | validation |
| `gearx-sdk` | `host::log::info` calls extern with right args | mock extern via `#[test]` with custom linker |
| `gearx-sdk-macros` | `#[tool] fn f(...) -> ...` expands to `gearx_tool_f` | trybuild |
| `gearx-sdk-macros` | `#[tool] fn f` rejects non-`pub` inputs | trybuild |

### 7.2 Integration Tests

| Test | Crate | Verifies |
|------|-------|----------|
| `inject_manifest_roundtrip` | `gearx-sdk` | inject, read back, assert byte-equality |
| `init_scaffolds_files` | `gearx-sdk-cli` | `gearx-sdk init foo` creates expected files |
| `validate_reports_tools` | `gearx-sdk-cli` | synthetic .wasm + manifest → validator lists tools |
| `install_copies_to_registry` | `gearx-sdk-cli` | `install` puts file at `registry/<id>/<version>/module.wasm` |
| `wasm_workspace_e2e` | `gearx` (in `tests/`) | build 2 .wasm fixtures (A depends on B), call `scan_with_deps`, assert order `[B, A]`, `apply_install_plan`, run a tool from A, assert B's side effect happened |

### 7.3 Out of Scope for v0.1 Tests

- WASI Preview 2 component-model testing (v0.2).
- `cargo install gearx-sdk-cli` smoke (CI only).
- Trybuild coverage of all error messages (basic happy/sad path only).
- End-to-end with a real LLM (out of scope; would require `agent-openai` + `OPENAI_API_KEY`).

## 8. Migration Plan

The repo currently has a single-crate layout. v0.1 converts it to a workspace:

| Step | Change | Risk |
|------|--------|------|
| 1 | Move `src/`, `proto/`, `wit/`, `tests/`, `Cargo.toml`, `build.rs` into `crates/gearx/` | low (mechanical) |
| 2 | Create root `Cargo.toml` with `[workspace]` and `members = ["crates/*"]` | low |
| 3 | Create `crates/gearx-kernel-types/` with the 4 types | low (extraction) |
| 4 | Update `gearx` to use `gearx-kernel-types` (replace local copies) | medium (compile errors at use sites) |
| 5 | `cargo build --workspace` must pass | gate |
| 6 | `cargo test --workspace` (no new features) must pass | gate |
| 7 | Add `gearx-sdk`, `gearx-sdk-macros`, `gearx-sdk-cli`, `examples/greeter_wasm` | additive |
| 8 | `cargo build --workspace --features agent-wasm` | gate |
| 9 | `cargo test --workspace --features agent-wasm` | gate |
| 10 | Re-run the feature-merge matrix: `agent-dev`, `agent-openai`, `agent-anthropic` | gate |
| 11 | Update `AGENTS.md` (commands + structure section) | low |

`cargo build` and `cargo test` (default features) must pass after every step 1-6. Steps 7+ are additive.

## 9. Out-of-Scope Reminders (for v0.2 spec)

- Remote `gearx-sdk install <git-url>`, OCI registry, signature verification.
- Component Model migration (Plan 5 v0.2 marker).
- Async tools and cross-call handles (Plan 5 v0.2 marker).
- File system / world-write host imports.
- Go / Python / TypeScript SDKs generated from WIT.

## 10. Decision Log

| Decision | Choice | Rationale |
|----------|--------|-----------|
| SDK distribution | `gearx-sdk` published to crates.io | Standard Rust ecosystem idiom; authors `cargo add` |
| Manifest location in build | `manifest.toml` next to `Cargo.toml`, parsed by `build.rs` | One file per module; easy to edit; not buried in build.rs logic |
| Dep resolver | `pubgrub` 0.3 | Same library the cargo team uses; full constraint solving |
| CLI parser | `clap` 4 (derive) | Already in dependency closure (`tonic` pulls it transitively); standard |
| `#[tool]` form | attribute macro on a function | Cleaner than a `tool! { ... }` declarative macro; same expansion power |
| `gearx-kernel-types` deps | `serde` + `serde_json` + `ciborium` + `thiserror` only | Stays small; publishable on crates.io without dragging wasmtime |
| `init` template format | Plain files in `templates/` dir, copied verbatim | Avoids `handlebars` / `tera`; module scaffolds are static |
| Host import ABI | `extern "C"` with packed `(ptr<<32 | len)` return for kv/http | Matches Plan 5 `Tool::invoke` ABI; round-trips through the engine's tool call boundary |
