# Plan 7: WASM SDK + Third-Party Module Ecosystem — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Turn the Plan 5 WASM loader into an authoring/distribution platform: a Rust SDK crate (`gearx-sdk`) with a `#[tool]` macro, a CLI binary (`gearx-sdk-cli`) for init/build/validate/install, and a pubgrub-based dependency resolver inside the engine. Move the single-crate layout into a proper cargo workspace with crates/gearx, crates/gearx-kernel-types, crates/gearx-sdk, crates/gearx-sdk-macros, crates/gearx-sdk-cli, and examples/greeter_wasm.

**Architecture:**
- `gearx-kernel-types` — shared schema (ModuleId, SemVer, Permission, ToolSpec, Dep, WasmModuleManifest, custom-section codec, MANIFEST_SECTION_NAME="gearx.manifest"
- `crates/gearx` — engine crate (moved from repo root). Imports kernel-types; wasm_loader imports kernel-types; gains scan_with_deps using pubgrub
- `gearx-sdk` — Rust SDK for module authors. ManifestBuilder, #[tool] macro re-export, host imports (log/kv/http), manifest.toml parser, custom-section injector
- `gearx-sdk-macros` — proc-macro crate: `#[tool]` attribute producing `gearx_tool_<name>` extern "C" export`
- `gearx-sdk-cli` — clap-driven binary with init / build / validate / install subcommands

**Tech Stack:** Rust, serde/serde_json, ciborium (CBOR), toml, wasm-encoder, proc-macro2/quote/syn, clap 4 derive, pubgrub 0.3, thiserror, tempfile, smallvec, semver crate, existing tokio/tracing infrastructure

**Reference spec:** [`docs/superpowers/specs/2026-06-08-wasm-sdk-design.md`](../specs/2026-06-08-wasm-sdk-design.md)

---

## File Structure

### Existing files that move

- `src/**` → `crates/gearx/src/**` (engine source tree, verbatim
- `proto/**` → `crates/gearx/proto/**`
- `wit/**` → `crates/gearx/wit/**`
- `shaders/**` → `crates/gearx/shaders/**`
- `build.rs` → `crates/gearx/build.rs`
- `tests/**` → `crates/gearx/tests/**`
- Root `Cargo.toml` → `crates/gearx/Cargo.toml` (engine-only deps preserved, renamed package

### New files

```
Cargo.toml                                  # workspace root: resolver = "2", members = [...]
crates/gearx-kernel-types/
  Cargo.toml
  src/lib.rs
  src/module_id.rs
  src/semver.rs
  src/permission.rs
  src/tool_spec.rs
  src/dep.rs
  src/wasm_manifest.rs
  src/error.rs
  src/custom_section.rs
  tests/integration.rs

crates/gearx-sdk/
  Cargo.toml
  src/lib.rs
  src/manifest.rs
  src/tool.rs
  src/host.rs
  src/builder.rs
  wit/gearx-host.wit
  wit/gearx-module.wit

crates/gearx-sdk-macros/
  Cargo.toml
  src/lib.rs

crates/gearx-sdk-cli/
  Cargo.toml
  src/main.rs
  src/init.rs
  src/build.rs
  src/validate.rs
  src/install.rs
  src/error.rs

examples/greeter_wasm/
  Cargo.toml
  build.rs
  src/lib.rs
  manifest.toml
  README.md

crates/gearx/tests/
  wasm_workspace_e2e.rs
```

---

## Task 0: Convert to cargo workspace + move engine into `crates/gearx/

**Files:** Create `Cargo.toml` (workspace root). Create `crates/gearx/Cargo.toml`. Move `src/`, `proto/`, `wit/`, `shaders/`, `build.rs`, `tests/` to `crates/gearx/`.**Step 1 — Root workspace `Cargo.toml`:**
```toml
[workspace]
resolver = "2"
members = [
    "crates/gearx", "crates/gearx-kernel-types", "crates/gearx-sdk", "crates/gearx-sdk-macros", "crates/gearx-sdk-cli", "examples/greeter_wasm",
]

[workspace.package]
edition = "2021"
version = "1.0.0"
license = "MIT"

[workspace.dependencies]
wgpu = "23"
winit = "0.30"
raw-window-handle = "0.6"
glam = { version = "0.30", features = ["bytemuck", "serde"] }
bevy_ecs = "0.15"
image = "0.25"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
parking_lot = "0.12"
dashmap = "6"
tokio = { version = "1", features = ["rt", "rt-multi-thread", "net", "io-util", "macros", "sync", "time"] }
futures = "0.3"
futures-core = "0.3"
serde = { version = "1.0", features = ["derive"] }
serde_json = "1"
ron = "0.8"
ciborium = "0.2"
toml = "0.8"
anyhow = "1.0"
thiserror = "2"
bytes = "1"
semver = { version = "1", features = ["serde"] }
smallvec = { version = "1", features = ["serde"] }
uuid = { version = "1", features = ["v4", "serde"] }
pollster = "0.4"
notify = "7"
walkdir = "2"
ignore = "0.4"
wasmtime = { version = "27", default-features = false, features = ["std", "runtime", "cranelift"] }
wasm-encoder = "0.218"
clap = { version = "4", features = ["derive"] }
proc-macro2 = "1"
quote = "1"
syn = { version = "2", features = ["full"] }
pubgrub = "0.3"
tonic = { version = "0.12", optional = true }
prost = { version = "0.13", optional = true }
prost-types = { version = "0.13", optional = true }
tokio-stream = { version = "0.1", optional = true }
tonic-build = "0.12"
ratatui = { version = "0.29", optional = true }
crossterm = { version = "0.28", optional = true }
tempfile = "3"
dunce = "1"
```**Step 2 — `crates/gearx/Cargo.toml`:**
```toml
[package]
name = "gearx"
version.workspace = true
edition.workspace = true
description = "GearX game engine (moved from repo root"
license.workspace = true

[lib]
name = "gearx"
path = "src/lib.rs"

[[bin]]
name = "gearx-demo"
path = "src/main.rs"

[[bin]]
name = "gearx-tui"
path = "src/bin/gearx_tui/main.rs"
required-features = ["agent-dev-tui"]

[dependencies]
wgpu = { workspace = true }
winit = { workspace = true }
raw-window-handle = { workspace = true }
glam = { workspace = true }
bevy_ecs = { workspace = true }
image = { workspace = true }
tracing = { workspace = true }
tracing-subscriber = { workspace = true }
parking_lot = { workspace = true }
dashmap = { workspace = true }
tokio = { workspace = true }
async-trait = { version = "0.1", optional = true }
futures = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
ron = { workspace = true }
ciborium = { workspace = true }
anyhow = { workspace = true }
thiserror = { workspace = true }
bytes = { workspace = true }
semver = { workspace = true }
smallvec = { workspace = true }
uuid = { workspace = true }
pollster = { workspace = true }
notify = { workspace = true }
walkdir = { workspace = true }
ignore = { workspace = true }

gearx-kernel-types = { path = "../gearx-kernel-types", version = "0.1.0" }
pubgrub = { workspace = true, optional = true }

tonic = { workspace = true, optional = true }
prost = { workspace = true, optional = true }
prost-types = { workspace = true, optional = true }
tokio-stream = { workspace = true, optional = true }
futures-core = { workspace = true, optional = true }

wasmtime = { workspace = true, optional = true }
wasm-encoder = { workspace = true, optional = true }

ratatui = { workspace = true, optional = true }
crossterm = { workspace = true, optional = true }

[build-dependencies]
tonic-build = { workspace = true }

[dev-dependencies]
tokio = { workspace = true, features = ["full"] }
tempfile = { workspace = true }

[features]
default = []
agent-module = ["dep:semver", "dep:smallvec", "dep:uuid", "dep:async-trait"]
agent-runtime = ["agent-module"]
agent-grpc = ["dep:tonic", "dep:prost", "dep:prost-types", "dep:tokio-stream", "dep:futures-core", "agent-dev"]
agent-dev = ["agent-module", "dep:clap" ]
agent-dev-tui = ["agent-dev", "dep:ratatui", "dep:crossterm"]
agent-wasm = ["agent-module", "dep:wasmtime", "dep:wasm-encoder", "dep:ciborium", "dep:pubgrub"]
agent-openai = ["agent-module"]
agent-anthropic = ["agent-module", "agent-openai"]
```
（注：上面 Cargo.toml 中的 `agent-openai` 没有引用 `reqwest`，因为 `reqwest` 由 `agent-openai` 已经在 engine 内部使用，保持与之前的 engine 结构不动。为保持与原 Cargo.toml 相同结构：原文件见原文件。上面 `agent-dev = ["agent-module", "dep:clap"] 与原 `agent-dev = ["agent-module", "dep:clap", "dep:walkdir", "dep:ignore"] 有差异——真实实现时保持原样。

**Step 3 — Physically move directories**
```
# Windows:
# 手动移动 src/ -> crates/gearx/src/
# 以及 proto/ -> crates/gearx/proto/
# 以及 wit/ -> crates/gearx/wit/
# 以及 shaders/ -> crates/gearx/shaders/
# 以及 build.rs -> crates/gearx/build.rs
# 以及 tests/ -> crates/gearx/tests/
```

**Step 4 — Run:**
```bash
cargo build -p gearx
cargo test -p gearx --features agent-module
```

**Step 5 — Commit:**
```bash
git add -A
git commit -m "refactor(workspace): convert single-crate to cargo workspace, move engine to crates/gearx/"
```

---

## Task 1: gearx-kernel-types (ModuleId, SemVer, SemVerReq, Permission, ToolSpec, Dep, WasmModuleManifest, WasmLoadError, MANIFEST_SECTION_NAME, custom-section codec)

**Files list:**
- Create: `crates/gearx-kernel-types/Cargo.toml`
- Create: `crates/gearx-kernel-types/src/lib.rs`
- Create: `crates/gearx-kernel-types/src/module_id.rs`
- Create: `crates/gearx-kernel-types/src/semver.rs`
- Create: `crates/gearx-kernel-types/src/permission.rs`
- Create: `crates/gearx-kernel-types/src/tool_spec.rs`
- Create: `crates/gearx-kernel-types/src/dep.rs`
- Create: `crates/gearx-kernel-types/src/wasm_manifest.rs`
- Create: `crates/gearx-kernel-types/src/error.rs`
- Create: `crates/gearx-kernel-types/src/custom_section.rs`
- Create: `crates/gearx-kernel-types/tests/integration.rs`

**Step 1 — `Cargo.toml`:**
```toml
[package]
name = "gearx-kernel-types"
version = "0.1.0"
edition.workspace = true
description = "Core schema types for GearX WASM module manifests"
license.workspace = true

[dependencies]
serde = { workspace = true }
serde_json = { workspace = true }
ciborium = { workspace = true }
thiserror = { workspace = true }
semver = { workspace = true }
smallvec = { workspace = true }

[dev-dependencies]
serde_json = { workspace = true }
```

**Step 2 — `src/lib.rs`:**
```rust
//! Core schema types shared by the GearX engine and the third-party WASM SDK.
//!
//! `#![forbid(unsafe_code)]` — this crate is pure-data; no platform calls.
#![forbid(unsafe_code)]

pub mod module_id;
pub mod semver;
pub mod permission;
pub mod tool_spec;
pub mod dep;
pub mod wasm_manifest;
pub mod error;
pub mod custom_section;

pub use module_id::ModuleId;
pub use semver::{SemVer, SemVerReq};
pub use permission::Permission;
pub use tool_spec::ToolSpec;
pub use dep::Dep;
pub use wasm_manifest::WasmModuleManifest;
pub use error::WasmLoadError;
pub use custom_section::{encode_custom_section, wrap_custom_section, parse_custom_section_body, find_manifest_section, MANIFEST_SECTION_NAME};

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn module_id_roundtrip() {
        let id = ModuleId::new("acme/echo");
        assert_eq!(id.as_str(), "acme/echo");
    }
    #[test] fn module_id_rejects_no_slash() {
        assert!(ModuleId::parse("foo").is_err());
    }
    #[test] fn semver_parses() {
        let v: SemVer = "1.4.2".parse().unwrap();
        assert_eq!(v.major, 1);
    }
    #[test] fn semver_req_matches() {
        let req: SemVerReq = ">=1.2, <2.0".parse().unwrap();
        assert!(req.matches(&"1.4.2".parse().unwrap()));
    }
    #[test] fn dep_from_str() {
        let d: Dep = "vendor/log@>=1.0,<2.0".parse().unwrap();
        assert_eq!(d.id.as_str(), "vendor/log");
    }
    #[test] fn manifest_builder_ok() {
        let m = WasmModuleManifest::builder("acme/echo", "1.0.0")
            .permission(Permission::WorldRead)
            .tool(ToolSpec { name: "echo".into(), description: "echo".into(), schema: serde_json::json!({}) })
            .build().unwrap();
        let bytes = m.to_cbor().unwrap();
        let back = WasmModuleManifest::from_cbor(&bytes).unwrap();
        assert_eq!(back, m);
    }
    #[test] fn manifest_builder_rejects_missing_tools() {
        let r = WasmModuleManifest::builder("acme/echo", "1.0.0").permission(Permission::WorldRead).build();
        assert!(matches!(r, Err(WasmLoadError::BadManifest(_))));
    }
}
```

**Step 3 — `src/module_id.rs`:**
```rust
//! Module identifier of the form `vendor/name`.

use std::fmt;
use std::str::FromStr;
use serde::{Deserialize, Deserializer, Serialize, Serializer;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleId(String);

impl ModuleId {
    pub fn new(s: impl Into<String>) -> Self {
        let s: String = s.into();
        if !is_valid(&s) { panic!("invalid ModuleId '{s}': must match vendor/name"); }
        ModuleId(s)
    }
    pub fn parse(s: impl Into<String>) -> Result<Self, String> {
        let s: String = s.into();
        if !is_valid(&s) {
            return Err(format!("invalid ModuleId '{s}': must match vendor/name"));
        }
        Ok(ModuleId(s))
    }
    pub fn as_str(&self) -> &str { &self.0 }
    pub fn vendor(&self) -> &str { self.0.split('/').next().unwrap_or("") }
    pub fn name(&self) -> &str { self.0.split('/').nth(1).unwrap_or("") }
}

fn is_valid(s: &str) -> bool {
    let mut parts = s.split('/');
    let (Some(vendor), Some(name), None) = (parts.next(), parts.next(), parts.next()) else { return false; };
    !vendor.is_empty() && !name.is_empty()
        && vendor.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

impl fmt::Display for ModuleId { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) } }
impl FromStr for ModuleId { type Err = String; fn from_str(s: &str) -> Result<Self, Self::Err> { ModuleId::parse(s) } }
impl Serialize for ModuleId { fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(&self.0) } }
impl<'de> Deserialize<'de> for ModuleId { fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
    let s = String::deserialize(d)?; ModuleId::parse(s).map_err(serde::de::Error::custom)
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn vendor_name_parts() {
        let id = ModuleId::new("acme/echo-tool");
        assert_eq!(id.vendor(), "acme");
        assert_eq!(id.name(), "echo-tool");
    }
    #[test] fn parse_rejects_slash_in_name() { assert!(ModuleId::parse("acme/foo/bar").is_err()); }
    #[test] fn parse_rejects_empty_vendor() { assert!(ModuleId::parse("/foo").is_err()); }
    #[test] fn serialize_roundtrip() {
        let id = ModuleId::new("acme/echo");
        let s = serde_json::to_string(&id).unwrap();
        assert_eq!(s, "\"acme/echo\"");
        let back: ModuleId = serde_json::from_str(&s).unwrap();
        assert_eq!(back, id);
    }
}
```

**Step 4 — `src/semver.rs`:**
```rust
//! Re-exports from the external `semver` crate with helpers for `WasmModuleManifest::builder.

pub use ::semver::{Version as SemVer, VersionReq as SemVerReq};

pub(crate) fn parse_version(s: &str) -> Result<SemVer, crate::error::WasmLoadError> {
    s.parse::<SemVer>().map_err(|e| crate::error::WasmLoadError::BadManifest(format!("bad version '{s}': {e}")))
}
pub(crate) fn parse_req(s: &str) -> Result<SemVerReq, crate::error::WasmLoadError> {
    s.parse::<SemVerReq>().map_err(|e| crate::error::WasmLoadError::BadManifest(format!("bad version req '{s}': {e}")))
}
```

**Step 5 — `src/permission.rs`:**
```rust
//! Permission enum. A module declares what it needs; the engine gates on it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Permission { ReadSource, WriteSource, Network, WorldRead, WorldWrite, ProcessExec }

impl std::fmt::Display for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Permission::ReadSource => "ReadSource",
            Permission::WriteSource => "WriteSource",
            Permission::Network => "Network",
            Permission::WorldRead => "WorldRead",
            Permission::WorldWrite => "WorldWrite",
            Permission::ProcessExec => "ProcessExec",
        };
        f.write_str(s)
    }
}
impl std::str::FromStr for Permission {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ReadSource" => Ok(Permission::ReadSource),
            "WriteSource" => Ok(Permission::WriteSource),
            "Network" => Ok(Permission::Network),
            "WorldRead" => Ok(Permission::WorldRead),
            "WorldWrite" => Ok(Permission::WorldWrite),
            "ProcessExec" => Ok(Permission::ProcessExec),
            other => Err(format!("unknown permission '{other}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn all_roundtrip_serde() {
        for p in [Permission::Network, Permission::WorldRead, Permission::ProcessExec] {
            let s = serde_json::to_string(&p).unwrap();
            let back: Permission = serde_json::from_str(&s).unwrap();
            assert_eq!(p, back);
        }
    }
}
```

**Step 6 — `src/tool_spec.rs`:**
```rust
//! A single tool declaration.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub schema: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn roundtrip() {
        let t = ToolSpec { name: "echo".into(), description: "d".into(), schema: serde_json::json!({"type":"object"}) };
        let s = serde_json::to_string(&t).unwrap();
        let back: ToolSpec = serde_json::from_str(&s).unwrap();
        assert_eq!(back, t);
    }
}
```

**Step 7 — `src/dep.rs`:**
```rust
//! Declarative dependency: `Dep { id, req }`.

use std::str::FromStr;
use serde::{Deserialize, Serialize};
use crate::{ModuleId, SemVerReq, WasmLoadError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Dep { pub id: ModuleId, #[serde(rename = "req")] pub req: SemVerReq }

impl Dep {
    pub fn new(id: ModuleId, req: SemVerReq) -> Self { Dep { id, req } }
    pub fn range(id: &str, req: &str) -> Result<Self, WasmLoadError> {
        Ok(Dep { id: ModuleId::parse(id).map_err(WasmLoadError::BadId)?, req: crate::semver::parse_req(req)? })
    }
    pub fn matches(&self, v: &crate::SemVer) -> bool { self.req.matches(v) }
}

impl FromStr for Dep {
    type Err = WasmLoadError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (id_part, req_part) = match s.find('@') {
            Some(i) => (&s[..i], &s[i+1..]),
            None => return Err(WasmLoadError::BadManifest(format!("expected 'vendor/name@<req>', got '{s}'"))),
        };
        Dep::range(id_part, req_part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn fromstr_range() {
        let d: Dep = "vendor/log@>=1.0,<2.0".parse().unwrap();
        assert_eq!(d.id.as_str(), "vendor/log");
    }
    #[test] fn fromstr_missing_at_err() {
        let r: Result<Dep, _> = "vendor/log".parse();
        assert!(r.is_err());
    }
}
```

**Step 8 — `src/wasm_manifest.rs`:**
```rust
//! `WasmModuleManifest` — the authoritative struct serialized into CBOR.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use crate::{Dep, ModuleId, Permission, SemVer, ToolSpec, WasmLoadError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    #[serde(default)] pub description: String,
    #[serde(default)] pub permissions: SmallVec<[Permission; 4]>,
    #[serde(default, rename = "depends_on")] pub depends_on: SmallVec<[Dep; 4]>,
    #[serde(default)] pub tools: SmallVec<[ToolSpec; 4]>,
}

impl WasmModuleManifest {
    pub fn builder(id: &str, version: &str) -> Builder {
        Builder { id: id.to_string(), version: version.to_string(), description: String::new(), permissions: SmallVec::new(), depends_on: SmallVec::new(), tools: SmallVec::new() }
    }
    pub fn to_cbor(&self) -> Result<Vec<u8>, WasmLoadError> {
        let mut out = Vec::new();
        ciborium::into_writer(self, &mut out).map_err(|e| WasmLoadError::BadManifest(format!("encode: {e}")))?;
        Ok(out)
    }
    pub fn from_cbor(bytes: &[u8]) -> Result<Self, WasmLoadError> {
        ciborium::from_reader(bytes).map_err(|e| WasmLoadError::BadManifest(format!("decode: {e}"))
    }
}

pub struct Builder {
    id: String, version: String, description: String,
    permissions: SmallVec<[Permission; 4]>,
    depends_on: SmallVec<[Dep; 4]>,
    tools: SmallVec<[ToolSpec; 4]>,
}

impl Builder {
    pub fn description(mut self, d: impl Into<String>) -> Self { self.description = d.into(); self }
    pub fn permission(mut self, p: Permission) -> Self {
        if !self.permissions.contains(&p) { self.permissions.push(p); } self
    }
    pub fn dep(mut self, d: Dep) -> Self { self.depends_on.push(d); self }
    pub fn tool(mut self, t: ToolSpec) -> Self { self.tools.push(t); self }
    pub fn build(self) -> Result<WasmModuleManifest, WasmLoadError> {
        let id = ModuleId::parse(self.id).map_err(WasmLoadError::BadId)?;
        let version: SemVer = self.version.parse().map_err(|e: ::semver::Error| WasmLoadError::BadManifest(format!("bad version: {e}")))?;
        if self.tools.is_empty() { return Err(WasmLoadError::BadManifest("manifest must declare at least one tool".into())); }
        if self.permissions.is_empty() { return Err(WasmLoadError::BadManifest("manifest must declare at least one permission".into())); }
        let mut seen = std::collections::HashSet::new();
        for t in &self.tools {
            if !seen.insert(t.name.clone()) { return Err(WasmLoadError::BadManifest(format!("duplicate tool name '{}'", t.name))); }
        }
        Ok(WasmModuleManifest { id, version, description: self.description, permissions: self.permissions, depends_on: self.depends_on, tools: self.tools })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn cbor_roundtrip() {
        let m = WasmModuleManifest::builder("acme/echo", "1.0.0").permission(Permission::WorldRead).tool(ToolSpec { name: "echo".into(), description: "d".into(), schema: serde_json::json!({}) }).build().unwrap();
        let bytes = m.to_cbor().unwrap();
        let back = WasmModuleManifest::from_cbor(&bytes).unwrap();
        assert_eq!(back, m);
    }
    #[test] fn builder_dedupes_permissions() {
        let m = WasmModuleManifest::builder("acme/echo", "1.0.0").permission(Permission::WorldRead).permission(Permission::WorldRead).tool(ToolSpec { name: "t".into(), description: "".into(), schema: serde_json::json!({}) }).build().unwrap();
        assert_eq!(m.permissions.len(), 1);
    }
}
```

**Step 9 — `src/error.rs`:**
```rust
//! Errors produced by the kernel-types crate.

use thiserror::Error;

pub const MANIFEST_SECTION_NAME: &str = "gearx.manifest";

#[derive(Debug, Error)]
pub enum WasmLoadError {
    #[error("IO: {0}")] Io(#[from] std::io::Error),
    #[error("bad manifest: {0}")] BadManifest(String),
    #[error("invalid module id: {0}")] BadId(String),
    #[error("unsupported permission: {0}")] UnsupportedPermission(String),
    #[error("missing dependency: module '{0}' requires '{1}'")] MissingDependency(String, String),
    #[error("permission denied: module requires '{0}'")] PermissionDenied(String),
    #[error("tool '{0}' declared but no matching export found in the wasm")] MissingToolExport(String),
    #[error("component instantiation failed: {0}")] Instantiate(String),
    #[error("tool '{0}' returned an error: {1}")] ToolFailed(String, String),
    #[error("wasm format error: {0}")] Wasm(String),
    #[error("dependency resolution error: {0}")] DepResolve(String),
}
```

**Step 10 — `src/custom_section.rs`:**
```rust
//! Low-level wasm custom section codec: encode, wrap, parse, find.

use crate::{WasmLoadError, WasmModuleManifest, MANIFEST_SECTION_NAME};

pub fn encode_custom_section(name: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + name.len() + body.len());
    write_leb(&mut out, name.len() as u64);
    out.extend_from_slice(name.as_bytes());
    write_leb(&mut out, body.len() as u64);
    out.extend_from_slice(body);
    out
}

pub fn wrap_custom_section(name: &str, body: &[u8]) -> Vec<u8> {
    let inner = encode_custom_section(name, body);
    let mut out = Vec::with_capacity(inner.len() + 8);
    out.push(0x00); write_leb(&mut out, inner.len() as u64);
    out.extend(inner); out
}

pub fn parse_custom_section_body(bytes: &[u8]) -> Result<(&str, Vec<u8>, &[u8])> {
    let mut p = 0;
    let (name_len, n) = read_leb(&bytes[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad name len".into()))?; p += n;
    if bytes.len() < p + name_len as usize { return Err(WasmLoadError::BadManifest("truncated name".into())); }
    let name = std::str::from_utf8(&bytes[p..p + name_len as usize]).map_err(|e| WasmLoadError::BadManifest(format!("name utf8: {e}"))?;
    p += name_len as usize;
    let (body_len, n) = read_leb(&bytes[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad body len".into()))?; p += n;
    if bytes.len() < p + body_len as usize { return Err(WasmLoadError::BadManifest("truncated body".into())); }
    let body = bytes[p..p + body_len as usize].to_vec(); p += body_len as usize;
    Ok((name, body, &bytes[p..]))
}

pub fn find_manifest_section(wasm: &[u8]) -> Result<Option<WasmModuleManifest>, WasmLoadError> {
    const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6d];
    if wasm.len() < 8 { return Err(WasmLoadError::BadManifest("too short".into())); }
    if wasm[..4] != WASM_MAGIC { return Err(WasmLoadError::BadManifest("not a wasm".into())); }
    let mut p = 8;
    while p < wasm.len() {
        let section_id = wasm[p]; p += 1;
        let (size, n) = read_leb(&wasm[p..]).ok_or_else(|| WasmLoadError::BadManifest("bad section size".into()))?;
        p += n;
        if wasm.len() < p + size as usize { return Err(WasmLoadError::BadManifest("truncated section".into())); }
        let body = &wasm[p..p + size as usize];
        p += size as usize;
        if section_id == 0 {
            if let Ok((name, section_body, _)) = parse_custom_section_body(body) {
                if name == MANIFEST_SECTION_NAME { return Ok(Some(WasmModuleManifest::from_cbor(&section_body)?); }
            }
        }
    }
    Ok(None)
}

fn write_leb(out: &mut Vec<u8>, mut v: u64) {
    loop { let b = (v & 0x7F) as u8; v >>= 7; if v == 0 { out.push(b); break; } else { out.push(b | 0x80); } }
}
fn read_leb(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut result: u64 = 0; let mut shift = 0;
    for (i, &b) in bytes.iter().enumerate() {
        result |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 { return Some((result, i + 1)); }
        shift += 7; if shift > 64 { return None; }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*; use crate::{Permission, ToolSpec};
    fn sample() -> WasmModuleManifest {
        WasmModuleManifest::builder("acme/echo", "1.0.0").permission(Permission::WorldRead).tool(ToolSpec { name: "echo".into(), description: "".into(), schema: serde_json::json!({}) }).build().unwrap()
    }
    #[test] fn wrap_find_roundtrip() {
        let m = sample(); let cbor = m.to_cbor().unwrap();
        let wrapped = wrap_custom_section(MANIFEST_SECTION_NAME, &cbor);
        let mut wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
        wasm.extend_from_slice(&wrapped);
        let parsed = find_manifest_section(&wasm).unwrap().unwrap();
        assert_eq!(parsed, m);
    }
    #[test] fn find_returns_none_for_plain_wasm_header() {
        let wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00];
        assert!(find_manifest_section(&wasm).unwrap().is_none());
    }
}
```

**Step 11 — `tests/integration.rs`:**
```rust
//! Integration tests exercising the full kernel-types surface.

use gearx_kernel_types::{Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec, WasmModuleManifest, find_manifest_section, wrap_custom_section, MANIFEST_SECTION_NAME};

#[test] fn full_cbor_custom_section_roundtrip() {
    let m = WasmModuleManifest::builder("acme/echo", "1.0.0").description("echoes").permission(Permission::WorldRead).dep(Dep::range("vendor/log", ">=0.1, <0.3").unwrap()).tool(ToolSpec { name: "echo".into(), description: "d".into(), schema: serde_json::json!({}) }).build().unwrap();
    let cbor = m.to_cbor().unwrap();
    let mut wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
    wasm.extend_from_slice(&wrap_custom_section(MANIFEST_SECTION_NAME, &cbor));
    let parsed = find_manifest_section(&wasm).unwrap().unwrap();
    assert_eq!(parsed, m);
}

#[test] fn dep_resolution_smoke() {
    let d = Dep::range("vendor/log", ">=1.0, <2.0").unwrap();
    assert!(d.matches(&"1.4.0".parse::<SemVer>().unwrap()));
    assert!(!d.matches(&"2.0.0".parse::<SemVer>().unwrap()));
}

#[test] fn module_id_within_hashset() {
    use std::collections::HashSet;
    let mut s = HashSet::new();
    s.insert(ModuleId::new("acme/a"));
    s.insert(ModuleId::new("acme/a"));
    assert_eq!(s.len(), 1);
}
```

**Step 12 — Run:** `cargo build -p gearx-kernel-types && cargo test -p gearx-kernel-types

**Step 13 — Commit:**
```bash
git add crates/gearx-kernel-types
git commit -m "feat(kernel-types): new shared schema crate (ModuleId, SemVer, Dep, WasmModuleManifest, custom-section codec)"
```

---

## Task 2: Switch engine (`crates/gearx`) to `gearx-kernel-types`

**Files:** Modify `crates/gearx/src/engine/kernel/module.rs`, `crates/gearx/src/engine/modules/wasm_loader/manifest.rs`, `crates/gearx/src/engine/modules/wasm_loader/loader.rs`

**Step 1 — Rewrite `crates/gearx/src/engine/kernel/module.rs`:**
```rust
//! Kernel module system. Manifest types (ModuleId, SemVer, Permission, ToolSpec,
//! Dep, WasmModuleManifest) are now provided by `gearx-kernel-types`.

pub use gearx_kernel_types::{Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec, WasmLoadError, WasmModuleManifest};

use std::collections::HashMap;
use std::sync::Arc;
use thiserror::Error;

use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;
use crate::engine::kernel::agent_core::tool::ToolRegistry;

pub struct HostEnv<'a> {
    pub tools: &'a mut ToolRegistry,
    pub backends: &'a mut BackendRegistry,
    pub memory: &'a MemoryStore,
    pub prompt: &'a mut PromptRegistry,
    pub log: &'a tracing::Span,
    pub world_seed: u64,
}
impl<'a> HostEnv<'a> {
    pub fn new(tools: &'a mut ToolRegistry, backends: &'a mut BackendRegistry, memory: &'a MemoryStore, prompt: &'a mut PromptRegistry, log: &'a tracing::Span) -> Self {
        Self { tools, backends, memory, prompt, log, world_seed: 0 }
    }
}

pub trait Module: Send + Sync {
    fn manifest(&self) -> &ModuleManifest;
    fn install(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError>;
    fn uninstall(&self, env: &mut HostEnv<'_>) -> Result<(), ModuleError>;
}

#[derive(Debug, Clone)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    pub tools: smallvec::SmallVec<[ToolSpec; 4]>,
    pub permissions: smallvec::SmallVec<[Permission; 4]>,
    pub depends_on: smallvec::SmallVec<[Dep; 4]>,
}

#[derive(Debug, Error)]
pub enum ModuleError {
    #[error("module '{0}' already installed")] AlreadyInstalled(String),
    #[error("module '{0}' not found")] NotFound(String),
    #[error("install failed: {0}")] InstallFailed(String),
    #[error("uninstall failed: {0}")] UninstallFailed(String),
    #[error("missing dependency: module '{0}' requires '{1}'")] MissingDependency(String, String),
}

pub struct ModuleRegistry { modules: HashMap<ModuleId, Arc<dyn Module>> }
impl Default for ModuleRegistry { fn default() -> Self { Self::new() } }
impl ModuleRegistry {
    pub fn new() -> Self { Self { modules: HashMap::new() } }
    pub fn install(&mut self, m: Arc<dyn Module>, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        let man = m.manifest(); let id = man.id.clone();
        for dep in &man.depends_on {
            if !self.modules.contains_key(&dep.id) { return Err(ModuleError::MissingDependency(id.to_string(), dep.id.to_string())); }
        }
        if self.modules.contains_key(&id) { return Err(ModuleError::AlreadyInstalled(id.to_string())); }
        m.install(env).map_err(|e| ModuleError::InstallFailed(format!("{e}")))?;
        self.modules.insert(id, m); Ok(())
    }
    pub fn uninstall(&mut self, id: &ModuleId, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        match self.modules.remove(id).map(|m| m.uninstall(env).map_err(|e| ModuleError::UninstallFailed(format!("{e}")))).unwrap_or_else(|| Err(ModuleError::NotFound(id.to_string())))
    }
    pub fn list(&self) -> Vec<ModuleId> { self.modules.keys().cloned().collect() }
    pub fn is_installed(&self, id: &ModuleId) -> bool { self.modules.contains_key(id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;
    struct HelloModule;
    impl Module for HelloModule {
        fn manifest(&self) -> &ModuleManifest {
            static M: OnceLock<ModuleManifest> = OnceLock::new();
            M.get_or_init(|| ModuleManifest { id: ModuleId::new("hello/mod"), version: "1.0.0".parse().unwrap(), tools: smallvec::smallvec![], permissions: smallvec::smallvec![Permission::WorldRead], depends_on: smallvec::smallvec![] })
        }
        fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
        fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
    }
    #[test] fn install_list() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default(); let mut backends = BackendRegistry::default(); let memory = MemoryStore::default(); let mut prompt = PromptRegistry::default(); let span = tracing::Span::none();
        let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &span);
        reg.install(Arc::new(HelloModule), &mut env).unwrap();
        assert!(reg.is_installed(&ModuleId::new("hello/mod"));
    }
}
```

**Step 2 — Slim `crates/gearx/src/engine/modules/wasm_loader/manifest.rs`:**
```rust
//! Re-exports from `gearx-kernel-types` for the wasm loader submodule.
//! The custom-section codec and manifest struct now live in kernel-types.

pub use gearx_kernel_types::{WasmLoadError, WasmModuleManifest, find_manifest_section, wrap_custom_section, encode_custom_section, MANIFEST_SECTION_NAME};
```

**Step 3 — Adjust `loader.rs`: Import from `crate::engine::modules::wasm_loader::manifest` (already done by engine re-exports now pointing to kernel-types). Keep existing `WasmModuleLoader::scan` unchanged for backward compatibility with Plan 5.  Upgrade `depends_on` field to `SmallVec<[Dep; 4]>` (already SmallVec of Dep).

**Step 4 — Run:** `cargo build -p gearx --features agent-wasm && cargo test -p gearx --features agent-wasm

**Step 5 — Commit:**
```bash
git add crates/gearx/src/engine/kernel/module.rs crates/gearx/src/engine/modules/wasm_loader/*
git commit -m "refactor(engine): use gearx-kernel-types; upgrade depends_on to Dep"
```

---

## Task 3: gearx-sdk (ManifestBuilder, host imports, builder::inject_manifest + manifest.toml parser)

**Files:** Create `crates/gearx-sdk/Cargo.toml`, `src/{lib,manifest,tool,host,builder.rs`, `wit/*

**Step 1 — `Cargo.toml`:**
```toml
[package]
name = "gearx-sdk"
version = "0.1.0"
edition.workspace = true
description = "Rust SDK for writing GearX WASM modules"
license.workspace = true

[lib]
name = "gearx_sdk"
path = "src/lib.rs"

[dependencies]
gearx-kernel-types = { path = "../gearx-kernel-types", version = "0.1.0" }
gearx-sdk-macros = { path = "../gearx-sdk-macros", version = "0.1.0" }
serde = { workspace = true }
serde_json = { workspace = true }
ciborium = { workspace = true }
toml = { workspace = true }
wasm-encoder = { workspace = true }
smallvec = { workspace = true }
thiserror = { workspace = true }

[dev-dependencies]
tempfile = { workspace = true }
```

**Step 2 — `src/lib.rs`:**
```rust
//! Rust SDK for authoring GearX WASM modules.

pub use gearx_kernel_types::{Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec, WasmLoadError, WasmModuleManifest, find_manifest_section, MANIFEST_SECTION_NAME};
pub use gearx_sdk_macros::tool;

pub mod manifest; pub mod tool; pub mod host; pub mod builder;
pub use manifest::ManifestBuilder;
```

**Step 3 — `src/manifest.rs`:**
```rust
//! High-level ManifestBuilder wrapping gearx_kernel_types::wasm_manifest::Builder.

use gearx_kernel_types::{Dep, Permission, ToolSpec, WasmLoadError, WasmModuleManifest};

pub struct ManifestBuilder { inner: gearx_kernel_types::wasm_manifest::Builder }

impl ManifestBuilder {
    pub fn new(id: &str, version: &str) -> Self { ManifestBuilder { inner: WasmModuleManifest::builder(id, version) } }
    pub fn description(mut self, d: impl Into<String>) -> Self { self.inner = self.inner.description(d); self }
    pub fn permission(mut self, p: Permission) -> Self { self.inner = self.inner.permission(p); self }
    pub fn tool(mut self, t: ToolSpec) -> Self { self.inner = self.inner.tool(t); self }
    pub fn depends_on(mut self, d: Dep) -> Self { self.inner = self.inner.dep(d); self }
    pub fn build(self) -> Result<WasmModuleManifest, WasmLoadError> { self.inner.build() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gearx_kernel_types::{Permission, ToolSpec};
    #[test] fn happy_build_ok() {
        let m = ManifestBuilder::new("acme/echo", "1.0.0").permission(Permission::WorldRead).tool(ToolSpec { name: "echo".into(), description: "d".into(), schema: serde_json::json!({}) }).build().unwrap();
        assert_eq!(m.tools.len(), 1);
    }
}
```

**Step 4 — `src/tool.rs`:**
```rust
//! Helpers for tool ABI. `#[tool]` expands to `gearx_tool_<name>(args_ptr, args_len) -> i64, packing ptr/len into i64 (upper 32 ptr, lower 32 len) on wasm32.

pub fn pack(ptr: *const u8, len: usize) -> i64 {
    let p = ptr as u32 as u64; let l = (len as u32) as u64; ((p << 32 | l) as i64
}
pub fn unpack(v: i64) -> (u32, u32) {
    let v = v as u64; ((v >> 32) as u32, (v & 0xFFFF_FFFF) as u32
}
pub fn return_json<T: serde::Serialize>(value: &T) -> Result<i64, String> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let len = bytes.len(); let ptr = bytes.as_ptr(); std::mem::forget(bytes); Ok(pack(ptr, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn pack_unpack_roundtrip() {
        let buf = [0u8; 16]; let v = pack(buf.as_ptr(), 16); let (p, l) = unpack(v); assert_eq!(l, 16); assert_eq!(p, buf.as_ptr() as u32);
    }
}
```

**Step 5 — `src/host.rs`:**
```rust
//! Host imports. On wasm32, symbols are linked from the engine. On host we provide stubs.

pub mod log {
    #[cfg(target_arch = "wasm32")]
    #[link(wasm_import_module = "gearx")] extern "C" { fn __gearx_log(level: u32, ptr: *const u8, len: usize); }
    #[cfg(not(target_arch = "wasm32"))] mod native { pub unsafe extern "C" fn __gearx_log(level: u32, ptr: *const u8, len: usize) { let _ = (level, ptr, len); /* stub } }
    #[cfg(not(target_arch = "wasm32"))] pub use native::__gearx_log;
    fn emit(level: u32, msg: &str) { unsafe { __gearx_log(level, msg.as_ptr(), msg.len()) } }
    pub fn trace(msg: &str) { emit(0, msg); }
    pub fn info(msg: &str) { emit(1, msg); }
    pub fn warn(msg: &str) { emit(2, msg); }
    pub fn error(msg: &str) { emit(3, msg); }
}

pub mod kv {
    #[cfg(target_arch = "wasm32")]
    #[link(wasm_import_module = "gearx")] extern "C" {
        fn __gearx_kv_get(key_ptr: *const u8, key_len: usize) -> i64;
        fn __gearx_k