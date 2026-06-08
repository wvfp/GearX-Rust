# Plan 0: Foundation (Kernel + Module System)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Establish the Linux-style kernel + Module system: tiny stable kernel, all capabilities as plug-in Modules, Mock backend for testing, one demonstrative Module wired into the demo binary.

**Architecture:** Kernel (`engine::kernel/`) contains only Module trait, HostEnv, ModuleRegistry, ModuleManifest, platform abstractions, and Agent **pure traits** (no implementations). All concrete code lives in `engine::modules/<name>/` as `impl Module`.

**Tech Stack:** Rust 2021 edition, `tokio`, `serde`, `thiserror`, `parking_lot`, `semver`, `smallvec`, `uuid`. No WASM in Plan 0 (deferred to Plan 9).

**Reference spec:** [`docs/superpowers/specs/2026-06-08-agent-first-class-design.md`](../specs/2026-06-08-agent-first-class-design.md) — sections §2.7/§2.8, §3.1, §3.2, §4, §15.1/15.2/15.3/15.4.

---

## Plan Decomposition (Context)

This is **Plan 0 of 9**:
- Plan 0: Foundation ← **this document**
- Plan 1: Runtime Agent (ecs_bevy module + agent_runtime module)
- Plan 2: OpenAI Backend (openai_backend module)
- Plan 3: Long-term Memory (file_long_term module)
- Plan 4: Perception + Event Trigger (ecs_perception module)
- Plan 5: Dev Host + CLI (tui_frontend module skeleton)
- Plan 6: TUI (tui_frontend ratatui)
- Plan 7: gRPC (grpc_transport module)
- Plan 8: Android (android_runtime module)
- Plan 9: WASM Module Loader (wasm_loader module)

**Plan 0 deliverable:** A demo binary that loads a "Noop" Module, demonstrating the Module pattern works end-to-end. No Agent logic yet, no render yet — those are Plan 1+.

---

## Task 0.0: Verify Baseline

**Files:** none

- [ ] **Step 1: Confirm `cargo build` passes**

Run: `cargo build`
Expected: succeeds, no errors. Existing demo still compiles.

- [ ] **Step 2: Confirm `cargo test` passes (no tests yet)**

Run: `cargo test`
Expected: "test result: ok. 0 passed; 0 failed"

- [ ] **Step 3: Read current `src/lib.rs` to understand entry point**

Read: `src/lib.rs`
Expected: `pub mod engine;` (current state)

- [ ] **Step 4: Note any baseline issues for later tasks**

If baseline fails, stop and report. Otherwise proceed to Task 0.1.

---

## Task 0.1: Cargo Features & Dependencies

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Add agent-module feature to `[features]` section**

In `Cargo.toml`, replace the `[features]` section with:

```toml
[features]
# Kernel: Module trait / HostEnv / ModuleRegistry (Plan 0)
agent-module    = ["dep:tokio", "dep:serde", "dep:serde_json",
                   "dep:parking_lot", "dep:thiserror", "dep:anyhow",
                   "dep:smallvec", "dep:uuid", "dep:semver",
                   "dep:async-trait"]
# Agent runtime (Plan 1+, not used here)
agent-runtime   = ["agent-module", "dep:bevy_ecs"]
# gRPC transport (Plan 7)
agent-grpc      = ["agent-module", "dep:tonic", "dep:prost", "dep:bytes"]
# Dev host (Plan 5+)
agent-dev       = ["agent-module", "agent-grpc",
                   "dep:clap", "dep:notify", "dep:dunce",
                   "dep:walkdir", "dep:ignore"]
# TUI (Plan 6)
agent-dev-tui   = ["agent-dev", "dep:ratatui", "dep:crossterm"]
# WASM (Plan 9, v0.1 off)
agent-wasm      = ["agent-module", "dep:wasmtime"]
```

- [ ] **Step 2: Add new dependencies under `[dependencies]`**

In `Cargo.toml`, add (preserving existing deps):

```toml
async-trait = "0.1"
semver = { version = "1", features = ["serde"] }
```

- [ ] **Step 3: Verify `cargo build` still works (no new code yet)**

Run: `cargo build --features agent-module`
Expected: builds without errors. If `tokio`/`serde` etc. are already present as direct deps, this should be a no-op upgrade.

- [ ] **Step 4: Commit**

```bash
git add Cargo.toml
git commit -m "feat(plan-0): add agent-module feature and core deps"
```

---

## Task 0.2: Create Kernel Skeleton (No Logic)

**Files:**
- Create: `src/engine/kernel/mod.rs`
- Modify: `src/engine/mod.rs` (add `pub mod kernel;`)

- [ ] **Step 1: Create kernel module declaration**

Create `src/engine/kernel/mod.rs`:

```rust
//! GearX-Pro Kernel
//!
//! The kernel is the small, stable core of the engine. It contains:
//! - The Module trait, HostEnv, ModuleRegistry, ModuleManifest (the loader)
//! - Cross-platform abstractions (ipc, path, process, tty, app_data)
//! - Agent **pure traits** (no implementations)
//!
//! All concrete functionality lives in `engine::modules::*` as `impl Module`.
//! This mirrors Linux: `vmlinux` + loadable `.ko`.

#![deny(unsafe_code)]

pub mod module;
pub mod platform;
pub mod agent_core;
```

- [ ] **Step 2: Create empty sub-module files**

Create each of these as `// placeholder` files (filled in later tasks):

- `src/engine/kernel/module.rs`:
```rust
//! Module trait, HostEnv, ModuleRegistry, ModuleManifest.
//! Filled in by Task 0.3–0.6.
```

- `src/engine/kernel/platform/mod.rs`:
```rust
//! Cross-platform abstractions. Filled in by Task 0.7–0.10.
```

- `src/engine/kernel/agent_core/mod.rs`:
```rust
//! Agent pure traits (Tool, LlmBackend, Memory, Perception, Prompt, Error).
//! Filled in by Task 0.11–0.15.
```

- [ ] **Step 3: Wire kernel into engine**

In `src/engine/mod.rs`, add `pub mod kernel;` (preserve existing `pub mod`s).

If the file currently looks like:
```rust
pub mod render;
pub mod camera;
pub mod core;
pub mod ecs;
pub mod math;
pub mod resource;
pub mod window;
```
Change to:
```rust
pub mod camera;
pub mod core;
pub mod ecs;
pub mod kernel;       // NEW
pub mod math;
pub mod render;
pub mod resource;
pub mod window;
```

- [ ] **Step 4: Verify `cargo build --features agent-module` compiles**

Run: `cargo build --features agent-module`
Expected: builds. (Empty sub-modules are valid Rust.)

- [ ] **Step 5: Commit**

```bash
git add src/engine/kernel/
git commit -m "feat(plan-0): create kernel skeleton with empty sub-modules"
```

---

## Task 0.3: ModuleId and SemVer Types

**Files:**
- Create: `src/engine/kernel/module.rs`

- [ ] **Step 1: Write the failing test file**

Create `src/engine/kernel/module.rs` with ONLY the test at the bottom:

```rust
//! Module trait, HostEnv, ModuleRegistry, ModuleManifest.

use semver::Version;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModuleId(String);

impl ModuleId {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ModuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub type SemVer = Version;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_id_round_trip() {
        let id = ModuleId::new("render_wgpu");
        assert_eq!(id.as_str(), "render_wgpu");
        assert_eq!(id.to_string(), "render_wgpu");
    }

    #[test]
    fn semver_parsing() {
        let v: SemVer = "0.1.0".parse().unwrap();
        assert_eq!(v.major, 0);
        assert_eq!(v.minor, 1);
        assert_eq!(v.patch, 0);
    }
}
```

- [ ] **Step 2: Run test, verify it passes (sanity check)**

Run: `cargo test --features agent-module --lib engine::kernel::module::tests`
Expected: 2 tests pass.

(Tests pass on first try because we wrote the impl + tests together; this validates the test file compiles. Failure to compile is the real signal we want to catch.)

- [ ] **Step 3: Commit**

```bash
git add src/engine/kernel/module.rs
git commit -m "feat(plan-0): ModuleId and SemVer types"
```

---

## Task 0.4: ModuleManifest

**Files:**
- Modify: `src/engine/kernel/module.rs`

- [ ] **Step 1: Add ModuleManifest type to module.rs**

Insert above the `#[cfg(test)]` block:

```rust
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    /// Tools this module registers on install.
    pub tools: SmallVec<[ToolSpec; 4]>,
    /// Permissions required to install this module.
    pub permissions: SmallVec<[Permission; 4]>,
    /// Dependencies on other modules (by ModuleId).
    pub depends_on: SmallVec<[ModuleId; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema describing the tool's arguments.
    pub schema: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    ReadSource,
    WriteSource,
    Network,
    WorldRead,
    WorldWrite,
    ProcessExec,
}
```

- [ ] **Step 2: Add tests for ModuleManifest**

Add to the `tests` mod:

```rust
    #[test]
    fn manifest_serializes_round_trip() {
        let m = ModuleManifest {
            id: ModuleId::new("render_wgpu"),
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
```

- [ ] **Step 3: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::module::tests`
Expected: 4 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/engine/kernel/module.rs
git commit -m "feat(plan-0): ModuleManifest and Permission types"
```

---

## Task 0.5: Module Trait and HostEnv

**Files:**
- Modify: `src/engine/kernel/module.rs`

- [ ] **Step 1: Add Module trait and HostEnv stub**

Insert above the `#[cfg(test)]` block:

```rust
use std::sync::Arc;
use crate::engine::kernel::agent_core::tool::ToolRegistry;
use crate::engine::kernel::agent_core::memory::MemoryStore;
use crate::engine::kernel::agent_core::backend::BackendRegistry;
use crate::engine::kernel::agent_core::prompt::PromptRegistry;
use thiserror::Error;
use tracing::Span;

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
    /// World access (deferred to Plan 1; v0.1 we don't have a real World yet)
    pub world_seed: u64,
}

impl<'a> HostEnv<'a> {
    pub fn new(
        tools: &'a mut ToolRegistry,
        backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore,
        prompt: &'a mut PromptRegistry,
        log: &'a Span,
    ) -> Self {
        Self { tools, backends, memory, prompt, log, world_seed: 0 }
    }
}
```

- [ ] **Step 2: Add a NoopModule test that compiles (will fail to compile because agent_core doesn't exist yet)**

We'll create stubs in Task 0.6. For now, leave the file in a known-broken state and proceed.

- [ ] **Step 3: Commit (this commit may not compile — that's OK, fix in Task 0.6)**

```bash
git add src/engine/kernel/module.rs
git commit -m "feat(plan-0): Module trait and HostEnv (refs agent_core stubs)"
```

---

## Task 0.6: Agent Core Stubs (Empty Types)

**Files:**
- Create: `src/engine/kernel/agent_core/{tool,backend,memory,perception,prompt,error}.rs`

These stubs satisfy the imports in Task 0.5. Each subsequent task fills them in.

- [ ] **Step 1: Create error.rs**

Create `src/engine/kernel/agent_core/error.rs`:

```rust
//! AgentError and LlmError.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AgentError {
    #[error("backend error: {0}")]
    Backend(LlmError),
    #[error("tool '{name}' failed: {source}")]
    Tool { name: String, source: Box<dyn std::error::Error + Send + Sync> },
    #[error("parse error: {0}")]
    Parse(String),
    #[error("timeout after {0:?}")]
    Timeout(std::time::Duration),
}

#[derive(Debug, Error)]
pub enum LlmError {
    #[error("rate limited, retry after {retry_after:?}")]
    RateLimited { retry_after: std::time::Duration },
    #[error("network: {0}")]
    Network(String),
    #[error("server 5xx: {0}")]
    Server(String),
    #[error("auth: {0}")]
    Auth(String),
    #[error("context overflow: {used}/{max}")]
    ContextOverflow { used: usize, max: usize },
    #[error("cancelled")]
    Cancelled,
}
```

- [ ] **Step 2: Create tool.rs (stub)**

Create `src/engine/kernel/agent_core/tool.rs`:

```rust
//! Tool trait + ToolRegistry. Filled in by Task 0.12.

use serde::{Serialize, de::DeserializeOwned};
use crate::engine::kernel::module::Permission;
use crate::engine::kernel::agent_core::error::AgentError;

pub trait Tool: Send + Sync + 'static {
    type Args: DeserializeOwned + Send;
    type Output: Serialize + Send;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke(&self, args: Self::Args) -> Result<Self::Output, AgentError>;
}

#[derive(Default)]
pub struct ToolRegistry {
    _placeholder: (),
}
```

- [ ] **Step 3: Create backend.rs (stub)**

Create `src/engine/kernel/agent_core/backend.rs`:

```rust
//! LlmBackend trait + BackendRegistry. Filled in by Task 0.13.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use crate::engine::kernel::agent_core::error::LlmError;

#[async_trait]
pub trait LlmBackend: Send + Sync {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub args: serde_json::Value,
}

#[derive(Default)]
pub struct BackendRegistry {
    _placeholder: (),
}
```

- [ ] **Step 4: Create memory.rs (stub)**

Create `src/engine/kernel/agent_core/memory.rs`:

```rust
//! MemoryStore + LongTermStore trait. Filled in by Task 0.14.

use std::sync::Arc;
use parking_lot::RwLock;
use std::collections::VecDeque;
use std::time::Instant;
use smallvec::SmallVec;
use serde::{Serialize, Deserialize};
use crate::engine::kernel::agent_core::error::AgentError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub role: String,
    pub content: String,
    pub ts: Instant,
    pub tags: SmallVec<[String; 4]>,
}

pub trait LongTermStore: Send + Sync {
    fn append(&self, agent_id: &str, entry: &MemoryEntry) -> Result<(), AgentError>;
    fn recall(&self, agent_id: &str, query: &str, k: usize) -> Result<Vec<MemoryEntry>, AgentError>;
}

pub struct NoopLongTermStore;
impl LongTermStore for NoopLongTermStore {
    fn append(&self, _: &str, _: &MemoryEntry) -> Result<(), AgentError> { Ok(()) }
    fn recall(&self, _: &str, _: &str, _: usize) -> Result<Vec<MemoryEntry>, AgentError> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
pub struct MemoryStore {
    pub short: RwLock<VecDeque<MemoryEntry>>,
    pub long: Option<Arc<dyn LongTermStore>>,
}
```

- [ ] **Step 5: Create perception.rs (stub)**

Create `src/engine/kernel/agent_core/perception.rs`:

```rust
//! PerceptionSource trait. Filled in by Plan 4.

pub trait PerceptionSource: Send + Sync {}
```

- [ ] **Step 6: Create prompt.rs (stub)**

Create `src/engine/kernel/agent_core/prompt.rs`:

```rust
//! PromptRegistry. Filled in by Plan 1+.

#[derive(Default)]
pub struct PromptRegistry {
    _placeholder: (),
}
```

- [ ] **Step 7: Update agent_core/mod.rs to export all submodules**

Replace `src/engine/kernel/agent_core/mod.rs` with:

```rust
//! Agent pure traits (Tool, LlmBackend, Memory, Perception, Prompt, Error).
//! These types have no concrete implementations here; they live in
//! `engine::modules::*` as `impl Module` deliverables.

pub mod tool;
pub mod backend;
pub mod memory;
pub mod perception;
pub mod prompt;
pub mod error;

pub use tool::{Tool, ToolRegistry};
pub use backend::{LlmBackend, BackendRegistry, LlmRequest, LlmResponse, Message, ToolCall};
pub use memory::{MemoryStore, LongTermStore, NoopLongTermStore, MemoryEntry};
pub use perception::PerceptionSource;
pub use prompt::PromptRegistry;
pub use error::{AgentError, LlmError};
```

- [ ] **Step 8: Verify `cargo build --features agent-module` compiles**

Run: `cargo build --features agent-module`
Expected: builds. (Stubs are sufficient for the trait to be referenced.)

- [ ] **Step 9: Commit**

```bash
git add src/engine/kernel/agent_core/
git commit -m "feat(plan-0): agent_core stubs (trait-only types)"
```

---

## Task 0.7: Platform - IpcChannel

**Files:**
- Create: `src/engine/kernel/platform/ipc.rs`
- Modify: `src/engine/kernel/platform/mod.rs`

- [ ] **Step 1: Create ipc.rs with IpcChannel trait + TcpLoopbackChannel**

Create `src/engine/kernel/platform/ipc.rs`:

```rust
//! Cross-platform IPC. v0.1: TCP loopback only. UDS/Named Pipe deferred.

use async_trait::async_trait;
use std::net::SocketAddr;
use thiserror::Error;
use tokio::net::{TcpListener, TcpStream, ToSocketAddrs};

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("io: {0}")] Io(#[from] std::io::Error),
    #[error("connection closed")] Closed,
}

#[async_trait]
pub trait IpcChannel: Send + Sync {
    async fn send(&self, bytes: &[u8]) -> Result<(), IpcError>;
    async fn recv(&self) -> Result<Vec<u8>, IpcError>;
}

pub struct TcpLoopbackChannel {
    stream: parking_lot::Mutex<Option<TcpStream>>,
    peer: SocketAddr,
}

impl TcpLoopbackChannel {
    pub async fn connect(peer: SocketAddr) -> Result<Self, IpcError> {
        let stream = TcpStream::connect(peer).await?;
        Ok(Self { stream: parking_lot::Mutex::new(Some(stream)), peer })
    }
    pub fn peer(&self) -> SocketAddr { self.peer }
}

#[async_trait]
impl IpcChannel for TcpLoopbackChannel {
    async fn send(&self, bytes: &[u8]) -> Result<(), IpcError> {
        use tokio::io::AsyncWriteExt;
        let mut guard = self.stream.lock();
        let stream = guard.as_mut().ok_or(IpcError::Closed)?;
        stream.write_all(bytes).await?;
        stream.flush().await?;
        Ok(())
    }
    async fn recv(&self) -> Result<Vec<u8>, IpcError> {
        use tokio::io::AsyncReadExt;
        let mut guard = self.stream.lock();
        let stream = guard.as_mut().ok_or(IpcError::Closed)?;
        let mut buf = vec![0u8; 4096];
        let n = stream.read(&mut buf).await?;
        if n == 0 { return Err(IpcError::Closed); }
        buf.truncate(n);
        Ok(buf)
    }
}

/// Helper to bind a TcpListener on an ephemeral port and return its address.
pub async fn bind_loopback<A: ToSocketAddrs + Send>(addr: A) -> Result<(TcpListener, SocketAddr), IpcError> {
    let listener = TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    Ok((listener, local))
}
```

- [ ] **Step 2: Update platform/mod.rs to export**

Replace `src/engine/kernel/platform/mod.rs` with:

```rust
//! Cross-platform abstractions. Only `kernel/` may use `#[cfg(target_os=...)]`.

pub mod ipc;
pub mod path;
pub mod app_data;
pub mod tty;

pub use ipc::{IpcChannel, IpcError, TcpLoopbackChannel, bind_loopback};
```

- [ ] **Step 3: Write tests**

Append to `src/engine/kernel/platform/ipc.rs` (replace the `// at the bottom` comment if present):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn tcp_loopback_round_trip() {
        let (listener, addr) = bind_loopback("127.0.0.1:0").await.unwrap();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 5];
            s.read_exact(&mut buf).await.unwrap();
            assert_eq!(&buf, b"hello");
        });
        let client = TcpLoopbackChannel::connect(addr).await.unwrap();
        client.send(b"hello").await.unwrap();
        server.await.unwrap();
    }
}
```

- [ ] **Step 4: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::platform::ipc::tests`
Expected: 1 test passes.

- [ ] **Step 5: Commit**

```bash
git add src/engine/kernel/platform/
git commit -m "feat(plan-0): platform::ipc (TcpLoopbackChannel)"
```

---

## Task 0.8: Platform - path::canonicalize

**Files:**
- Create: `src/engine/kernel/platform/path.rs`

- [ ] **Step 1: Create path.rs with canonicalize_for_sandbox + is_within_sandbox**

Create `src/engine/kernel/platform/path.rs`:

```rust
//! Path canonicalization and sandbox check.

use std::path::{Path, PathBuf};

/// Resolve `path` to a canonical absolute path (after `dunce` on Windows).
pub fn canonicalize_for_sandbox(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path.as_ref())
}

/// Returns true if `child` resolves to a path inside `root` (canonical comparison).
pub fn is_within_sandbox(root: impl AsRef<Path>, child: impl AsRef<Path>) -> std::io::Result<bool> {
    let root = canonicalize_for_sandbox(root)?;
    let child = canonicalize_for_sandbox(child)?;
    Ok(child.starts_with(&root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn canonicalize_works() {
        let dir = std::env::temp_dir();
        let c = canonicalize_for_sandbox(&dir).unwrap();
        assert!(c.is_absolute());
    }

    #[test]
    fn sandbox_includes_self() {
        let dir = std::env::temp_dir();
        let f = dir.join("gearx_sandbox_test.txt");
        fs::write(&f, "x").unwrap();
        assert!(is_within_sandbox(&dir, &f).unwrap());
        let _ = fs::remove_file(&f);
    }
}
```

- [ ] **Step 2: Add `dunce` to kernel dependencies (NOT optional — kernel uses it)**

In `Cargo.toml`, the kernel will be unconditionally compiled. Since `dunce` was already in `[target.'cfg(not(target_os = "android"))'.dependencies]` (or as a feature-gated dep), ensure it can be referenced from kernel. Move it to unconditional:

```toml
dunce = "1"
```

(Remove from any feature-gated section.)

- [ ] **Step 3: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::platform::path::tests`
Expected: 2 tests pass.

- [ ] **Step 4: Commit**

```bash
git add src/engine/kernel/platform/path.rs Cargo.toml
git commit -m "feat(plan-0): platform::path (canonicalize + sandbox check)"
```

---

## Task 0.9: Platform - app_data

**Files:**
- Modify: `src/engine/kernel/platform/app_data.rs`

- [ ] **Step 1: Create app_data.rs**

Create `src/engine/kernel/platform/app_data.rs`:

```rust
//! Cross-platform "user app data dir" resolver.
//! Win: %APPDATA%/gearx | macOS: ~/Library/Application Support/gearx |
//! Linux: $XDG_DATA_HOME/gearx or ~/.local/share/gearx |
//! Android: /data/data/<pkg>/files (set by android_runtime module via env var)

use std::path::PathBuf;

pub fn app_data_dir() -> std::io::Result<PathBuf> {
    if let Ok(p) = std::env::var("GEARX_DATA_DIR") {
        return Ok(PathBuf::from(p));
    }
    #[cfg(target_os = "android")]
    {
        if let Ok(p) = std::env::var("GEARX_ANDROID_FILES_DIR") {
            return Ok(PathBuf::from(p));
        }
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var("APPDATA").map(PathBuf::from)?
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME").map(PathBuf::from)?;
        home.join("Library").join("Application Support")
    } else {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            PathBuf::from(xdg)
        } else {
            let home = std::env::var("HOME").map(PathBuf::from)?;
            home.join(".local").join("share")
        }
    };
    Ok(base.join("gearx"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_override_wins() {
        std::env::set_var("GEARX_DATA_DIR", "/tmp/gearx_test");
        let d = app_data_dir().unwrap();
        std::env::remove_var("GEARX_DATA_DIR");
        assert_eq!(d, PathBuf::from("/tmp/gearx_test"));
    }
}
```

- [ ] **Step 2: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::platform::app_data::tests`
Expected: 1 test passes.

- [ ] **Step 3: Commit**

```bash
git add src/engine/kernel/platform/app_data.rs
git commit -m "feat(plan-0): platform::app_data (cross-platform data dir)"
```

---

## Task 0.10: Platform - tty

**Files:**
- Modify: `src/engine/kernel/platform/tty.rs`

- [ ] **Step 1: Create tty.rs**

Create `src/engine/kernel/platform/tty.rs`:

```rust
//! TTY detection. Used to decide TUI vs plain CLI on Android.

#[cfg(unix)]
pub fn is_stdin_tty() -> bool {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdin().as_raw_fd();
    unsafe { libc::isatty(fd) != 0 }
}

#[cfg(unix)]
pub fn is_stdout_tty() -> bool {
    use std::os::unix::io::AsRawFd;
    let fd = std::io::stdout().as_raw_fd();
    unsafe { libc::isatty(fd) != 0 }
}

#[cfg(windows)]
pub fn is_stdin_tty() -> bool {
    use std::os::windows::io::AsRawHandle;
    let handle = std::io::stdin().as_raw_handle();
    unsafe { windows_sys_is_console(handle as *mut _) }
}

#[cfg(windows)]
pub fn is_stdout_tty() -> bool {
    use std::os::windows::io::AsRawHandle;
    let handle = std::io::stdout().as_raw_handle();
    unsafe { windows_sys_is_console(handle as *mut _) }
}

#[cfg(unix)]
extern "C" {
    fn isatty(fd: i32) -> i32;
}

#[cfg(windows)]
unsafe fn windows_sys_is_console(_h: *mut std::ffi::c_void) -> bool {
    // Best-effort: assume console if we can't query. Plan 1+ may refine.
    true
}

pub fn is_tty() -> bool {
    is_stdin_tty() && is_stdout_tty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_tty_returns_bool() {
        let _ = is_tty();
    }
}
```

- [ ] **Step 2: Add `libc` dep for unix isatty**

In `Cargo.toml`, add:
```toml
[target.'cfg(unix)'.dependencies]
libc = "0.2"
```

- [ ] **Step 3: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::platform::tty::tests`
Expected: 1 test passes.

- [ ] **Step 4: Commit**

```bash
git add src/engine/kernel/platform/tty.rs Cargo.toml
git commit -m "feat(plan-0): platform::tty (isatty probe)"
```

---

## Task 0.11: ToolRegistry Real Implementation

**Files:**
- Modify: `src/engine/kernel/agent_core/tool.rs`

- [ ] **Step 1: Replace stub with real ToolRegistry**

Replace `src/engine/kernel/agent_core/tool.rs` with:

```rust
//! Tool trait + ToolRegistry + `register_fn` escape hatch.

use serde::{Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::sync::Arc;
use crate::engine::kernel::module::{Permission, ToolSpec};
use crate::engine::kernel::agent_core::error::AgentError;

/// Object-safe trait for runtime dispatch. Concrete Tools implement
/// the typed `Tool` trait; the adapter `ErasedTool` exposes it as
/// `dyn ErasedTool`.
pub trait ErasedTool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError>;
}

pub trait Tool: Send + Sync + 'static {
    type Args: DeserializeOwned + Send;
    type Output: Serialize + Send;
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn permission(&self) -> Permission;
    fn schema(&self) -> serde_json::Value;
    fn invoke(&self, args: Self::Args) -> Result<Self::Output, AgentError>;
}

pub struct ErasedAdapter<T: Tool>(pub T);

impl<T: Tool> ErasedTool for ErasedAdapter<T> {
    fn name(&self) -> &'static str { self.0.name() }
    fn description(&self) -> &'static str { self.0.description() }
    fn permission(&self) -> Permission { self.0.permission() }
    fn schema(&self) -> serde_json::Value { self.0.schema() }
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError> {
        let parsed: T::Args = serde_json::from_value(args)
            .map_err(|e| AgentError::Parse(format!("args: {e}")))?;
        let out = self.0.invoke(parsed)?;
        serde_json::to_value(out).map_err(|e| AgentError::Parse(format!("output: {e}")))
    }
}

pub struct FnTool {
    pub name: &'static str,
    pub description: &'static str,
    pub permission: Permission,
    pub schema: serde_json::Value,
    pub func: Arc<dyn Fn(serde_json::Value) -> Result<serde_json::Value, AgentError> + Send + Sync>,
}

impl ErasedTool for FnTool {
    fn name(&self) -> &'static str { self.name }
    fn description(&self) -> &'static str { self.description }
    fn permission(&self) -> Permission { self.permission }
    fn schema(&self) -> serde_json::Value { self.schema.clone() }
    fn invoke_json(&self, args: serde_json::Value) -> Result<serde_json::Value, AgentError> {
        (self.func)(args)
    }
}

#[derive(Default)]
pub struct ToolRegistry {
    map: HashMap<String, Arc<dyn ErasedTool>>,
}

impl ToolRegistry {
    pub fn register<T: Tool>(&mut self, t: T) {
        let erased = Arc::new(ErasedAdapter(t));
        self.map.insert(erased.name().to_string(), erased);
    }

    pub fn register_fn<F, A, O>(&mut self, name: &'static str, desc: &'static str,
                                perm: Permission, schema: serde_json::Value, f: F)
    where
        F: Fn(A) -> Result<O, AgentError> + Send + Sync + 'static,
        A: DeserializeOwned,
        O: Serialize,
    {
        let func = Arc::new(move |args: serde_json::Value| -> Result<serde_json::Value, AgentError> {
            let parsed: A = serde_json::from_value(args)
                .map_err(|e| AgentError::Parse(format!("args: {e}")))?;
            let out = f(parsed)?;
            serde_json::to_value(out).map_err(|e| AgentError::Parse(format!("output: {e}")))
        });
        let t = FnTool { name, description: desc, permission: perm, schema, func };
        self.map.insert(name.to_string(), Arc::new(t));
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn ErasedTool>> {
        self.map.get(name).cloned()
    }

    pub fn list(&self) -> Vec<ToolSpec> {
        self.map.values().map(|t| ToolSpec {
            name: t.name().to_string(),
            description: t.description().to_string(),
            schema: t.schema(),
        }).collect()
    }

    pub fn unregister(&mut self, name: &str) -> bool {
        self.map.remove(name).is_some()
    }

    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};
    use crate::engine::kernel::agent_core::error::AgentError;

    #[derive(Deserialize)]
    struct AddArgs { a: i32, b: i32 }
    #[derive(Serialize)]
    struct AddOut { sum: i32 }

    #[test]
    fn register_and_invoke_typed_tool() {
        struct Add;
        impl Tool for Add {
            type Args = AddArgs;
            type Output = AddOut;
            fn name(&self) -> &'static str { "add" }
            fn description(&self) -> &'static str { "sum two ints" }
            fn permission(&self) -> Permission { Permission::WorldRead }
            fn schema(&self) -> serde_json::Value { serde_json::json!({}) }
            fn invoke(&self, args: AddArgs) -> Result<AddOut, AgentError> {
                Ok(AddOut { sum: args.a + args.b })
            }
        }
        let mut reg = ToolRegistry::default();
        reg.register(Add);
        let tool = reg.get("add").unwrap();
        let v = tool.invoke_json(serde_json::json!({"a": 2, "b": 3})).unwrap();
        assert_eq!(v["sum"], 5);
    }

    #[test]
    fn register_fn_works() {
        let mut reg = ToolRegistry::default();
        reg.register_fn::<AddArgs, AddOut, _>(
            "add_fn", "sum", Permission::WorldRead,
            serde_json::json!({}),
            |args| Ok(AddOut { sum: args.a + args.b }),
        );
        let tool = reg.get("add_fn").unwrap();
        let v = tool.invoke_json(serde_json::json!({"a": 10, "b": 5})).unwrap();
        assert_eq!(v["sum"], 15);
    }

    #[test]
    fn unregister() {
        let mut reg = ToolRegistry::default();
        reg.register_fn::<AddArgs, AddOut, _>(
            "x", "x", Permission::WorldRead, serde_json::json!({}),
            |a| Ok(AddOut { sum: a.a }),
        );
        assert_eq!(reg.len(), 1);
        assert!(reg.unregister("x"));
        assert!(reg.is_empty());
    }
}
```

- [ ] **Step 2: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::agent_core::tool::tests`
Expected: 3 tests pass.

- [ ] **Step 3: Commit**

```bash
git add src/engine/kernel/agent_core/tool.rs
git commit -m "feat(plan-0): ToolRegistry with register_fn escape hatch"
```

---

## Task 0.12: BackendRegistry Real Implementation

**Files:**
- Modify: `src/engine/kernel/agent_core/backend.rs`

- [ ] **Step 1: Replace stub with real BackendRegistry**

Replace `src/engine/kernel/agent_core/backend.rs` with:

```rust
//! LlmBackend trait + BackendRegistry.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use crate::engine::kernel::agent_core::error::LlmError;

#[async_trait]
pub trait LlmBackend: Send + Sync {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError>;
    fn name(&self) -> &str;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmRequest {
    pub model: String,
    pub messages: Vec<Message>,
    pub tools: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub args: serde_json::Value,
}

#[derive(Default)]
pub struct BackendRegistry {
    map: HashMap<String, Arc<dyn LlmBackend>>,
    default: Option<String>,
}

impl BackendRegistry {
    pub fn register(&mut self, name: impl Into<String>, backend: Arc<dyn LlmBackend>) {
        let n = name.into();
        if self.map.is_empty() {
            self.default = Some(n.clone());
        }
        self.map.insert(n, backend);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn LlmBackend>> {
        self.map.get(name).cloned()
    }

    pub fn default(&self) -> Option<Arc<dyn LlmBackend>> {
        self.default.as_ref().and_then(|n| self.map.get(n).cloned())
    }

    pub fn set_default(&mut self, name: &str) -> Result<(), LlmError> {
        if !self.map.contains_key(name) {
            return Err(LlmError::Network(format!("backend '{name}' not registered")));
        }
        self.default = Some(name.to_string());
        Ok(())
    }

    pub fn unregister(&mut self, name: &str) -> bool {
        let removed = self.map.remove(name).is_some();
        if self.default.as_deref() == Some(name) {
            self.default = self.map.keys().next().cloned();
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Echo;
    #[async_trait]
    impl LlmBackend for Echo {
        async fn complete(&self, _req: LlmRequest) -> Result<LlmResponse, LlmError> {
            Ok(LlmResponse { content: "echo".into(), tool_calls: vec![] })
        }
        fn name(&self) -> &str { "echo" }
    }

    #[tokio::test]
    async fn register_and_get() {
        let mut reg = BackendRegistry::default();
        reg.register("echo", Arc::new(Echo));
        let b = reg.get("echo").unwrap();
        let r = b.complete(LlmRequest {
            model: "x".into(), messages: vec![], tools: vec![],
        }).await.unwrap();
        assert_eq!(r.content, "echo");
        // First registered is default
        assert_eq!(reg.default().unwrap().name(), "echo");
    }

    #[test]
    fn set_default_missing_fails() {
        let mut reg = BackendRegistry::default();
        assert!(reg.set_default("nope").is_err());
    }

    #[test]
    fn unregister_clears_default() {
        let mut reg = BackendRegistry::default();
        reg.register("a", Arc::new(Echo));
        assert!(reg.unregister("a"));
        assert!(reg.default().is_none());
    }
}
```

- [ ] **Step 2: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::agent_core::backend::tests`
Expected: 3 tests pass.

- [ ] **Step 3: Commit**

```bash
git add src/engine/kernel/agent_core/backend.rs
git commit -m "feat(plan-0): BackendRegistry with default selection"
```

---

## Task 0.13: MockBackend

**Files:**
- Modify: `src/engine/kernel/agent_core/backend.rs`

- [ ] **Step 1: Add MockBackend to backend.rs**

Append to `src/engine/kernel/agent_core/backend.rs` (before the `#[cfg(test)]` block, or in a separate `mod mock` inside the same file):

```rust
/// A scripted LlmBackend for testing. Replays pre-recorded responses.
pub struct MockBackend {
    script: parking_lot::Mutex<std::collections::VecDeque<LlmResponse>>,
    pub recorded: parking_lot::Mutex<Vec<LlmRequest>>,
}

impl MockBackend {
    pub fn new(script: Vec<LlmResponse>) -> Self {
        Self {
            script: parking_lot::Mutex::new(script.into()),
            recorded: parking_lot::Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl LlmBackend for MockBackend {
    async fn complete(&self, req: LlmRequest) -> Result<LlmResponse, LlmError> {
        self.recorded.lock().push(req);
        self.script.lock().pop_front().ok_or_else(||
            LlmError::Network("MockBackend script exhausted".into()))
    }
    fn name(&self) -> &str { "mock" }
}
```

- [ ] **Step 2: Add tests for MockBackend**

Append to the existing `tests` mod:

```rust
    #[tokio::test]
    async fn mock_replays_script_and_records() {
        let mock = MockBackend::new(vec![
            LlmResponse { content: "one".into(), tool_calls: vec![] },
            LlmResponse { content: "two".into(), tool_calls: vec![] },
        ]);
        let r1 = mock.complete(LlmRequest {
            model: "m".into(), messages: vec![], tools: vec![],
        }).await.unwrap();
        let r2 = mock.complete(LlmRequest {
            model: "m".into(), messages: vec![], tools: vec![],
        }).await.unwrap();
        assert_eq!(r1.content, "one");
        assert_eq!(r2.content, "two");
        assert_eq!(mock.recorded.lock().len(), 2);
    }

    #[tokio::test]
    async fn mock_exhaustion_errors() {
        let mock = MockBackend::new(vec![]);
        let r = mock.complete(LlmRequest {
            model: "m".into(), messages: vec![], tools: vec![],
        }).await;
        assert!(matches!(r, Err(LlmError::Network(_))));
    }
```

- [ ] **Step 3: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::agent_core::backend::tests`
Expected: 5 tests pass (3 previous + 2 new).

- [ ] **Step 4: Commit**

```bash
git add src/engine/kernel/agent_core/backend.rs
git commit -m "feat(plan-0): MockBackend for testing"
```

---

## Task 0.14: MemoryStore Real Implementation

**Files:**
- Modify: `src/engine/kernel/agent_core/memory.rs`

- [ ] **Step 1: Replace stub with real MemoryStore**

Replace `src/engine/kernel/agent_core/memory.rs` with:

```rust
//! MemoryStore: short-term RingBuffer + pluggable LongTermStore.

use std::sync::Arc;
use std::collections::VecDeque;
use std::time::Instant;
use parking_lot::RwLock;
use smallvec::SmallVec;
use serde::{Deserialize, Serialize};
use crate::engine::kernel::agent_core::error::AgentError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub role: String,
    pub content: String,
    pub ts: Instant,
    pub tags: SmallVec<[String; 4]>,
}

pub trait LongTermStore: Send + Sync {
    fn append(&self, agent_id: &str, entry: &MemoryEntry) -> Result<(), AgentError>;
    fn recall(&self, agent_id: &str, query: &str, k: usize) -> Result<Vec<MemoryEntry>, AgentError>;
}

pub struct NoopLongTermStore;
impl LongTermStore for NoopLongTermStore {
    fn append(&self, _: &str, _: &MemoryEntry) -> Result<(), AgentError> { Ok(()) }
    fn recall(&self, _: &str, _: &str, _: usize) -> Result<Vec<MemoryEntry>, AgentError> {
        Ok(Vec::new())
    }
}

pub struct MemoryStore {
    pub short: RwLock<VecDeque<MemoryEntry>>,
    pub long: Option<Arc<dyn LongTermStore>>,
    pub capacity: usize,
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::with_capacity(32, None)
    }
}

impl MemoryStore {
    pub fn with_capacity(cap: usize, long: Option<Arc<dyn LongTermStore>>) -> Self {
        Self { short: RwLock::new(VecDeque::with_capacity(cap)), long, capacity: cap }
    }

    pub fn push(&self, entry: MemoryEntry) {
        let mut q = self.short.write();
        if q.len() == self.capacity {
            q.pop_front();
        }
        q.push_back(entry);
    }

    pub fn recent(&self, k: usize) -> Vec<MemoryEntry> {
        let q = self.short.read();
        q.iter().rev().take(k).cloned().collect::<Vec<_>>().into_iter().rev().collect()
    }

    pub fn persist(&self, agent_id: &str, entry: &MemoryEntry) -> Result<(), AgentError> {
        if let Some(lt) = &self.long { lt.append(agent_id, entry)?; }
        Ok(())
    }

    pub fn recall(&self, agent_id: &str, query: &str, k: usize) -> Result<Vec<MemoryEntry>, AgentError> {
        match &self.long { Some(lt) => lt.recall(agent_id, query, k), None => Ok(Vec::new()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_evicts_oldest() {
        let m = MemoryStore::with_capacity(2, None);
        m.push(MemoryEntry { role: "u".into(), content: "1".into(), ts: Instant::now(), tags: Default::default() });
        m.push(MemoryEntry { role: "u".into(), content: "2".into(), ts: Instant::now(), tags: Default::default() });
        m.push(MemoryEntry { role: "u".into(), content: "3".into(), ts: Instant::now(), tags: Default::default() });
        let r = m.recent(10);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].content, "2");
        assert_eq!(r[1].content, "3");
    }

    #[test]
    fn noop_long_term_is_no_op() {
        let s = NoopLongTermStore;
        s.append("a", &MemoryEntry { role: "u".into(), content: "x".into(), ts: Instant::now(), tags: Default::default() }).unwrap();
        assert!(s.recall("a", "x", 5).unwrap().is_empty());
    }

    #[test]
    fn persist_with_no_long_term_is_ok() {
        let m = MemoryStore::default();
        m.persist("a", &MemoryEntry { role: "u".into(), content: "x".into(), ts: Instant::now(), tags: Default::default() }).unwrap();
    }
}
```

- [ ] **Step 2: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::agent_core::memory::tests`
Expected: 3 tests pass.

- [ ] **Step 3: Commit**

```bash
git add src/engine/kernel/agent_core/memory.rs
git commit -m "feat(plan-0): MemoryStore (RingBuffer + LongTermStore)"
```

---

## Task 0.15: ModuleRegistry

**Files:**
- Modify: `src/engine/kernel/module.rs`

- [ ] **Step 1: Add ModuleRegistry at the bottom of module.rs (above the existing tests)**

Insert:

```rust
pub struct ModuleRegistry {
    modules: HashMap<ModuleId, InstalledModule>,
}

struct InstalledModule {
    _module: Arc<dyn Module>,
    manifest: ModuleManifest,
}

impl Default for ModuleRegistry {
    fn default() -> Self { Self::new() }
}

impl ModuleRegistry {
    pub fn new() -> Self { Self { modules: HashMap::new() } }

    pub fn install(&mut self, m: Arc<dyn Module>, env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        let manifest = m.manifest().clone();
        let id = manifest.id.clone();

        // Verify dependencies are installed
        for dep in &manifest.depends_on {
            if !self.modules.contains_key(dep) {
                return Err(ModuleError::MissingDependency(id.clone(), dep.clone()));
            }
        }
        if self.modules.contains_key(&id) {
            return Err(ModuleError::AlreadyInstalled(id));
        }
        m.install(env)?;
        self.modules.insert(id, InstalledModule { _module: m, manifest });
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
```

- [ ] **Step 2: Add tests**

Add to the `tests` mod:

```rust
    use crate::engine::kernel::agent_core::{ToolRegistry, BackendRegistry, PromptRegistry, MemoryStore};
    use crate::engine::kernel::module::{Module, HostEnv, ModuleRegistry, ModuleManifest, ToolSpec, Permission, ModuleId, SemVer};
    use std::sync::Arc;
    use tracing::Span;

    struct HelloModule;
    impl Module for HelloModule {
        fn manifest(&self) -> &ModuleManifest {
            use std::sync::OnceLock;
            static M: OnceLock<ModuleManifest> = OnceLock::new();
            M.get_or_init(|| ModuleManifest {
                id: ModuleId::new("hello"),
                version: "0.1.0".parse().unwrap(),
                tools: SmallVec::new(),
                permissions: SmallVec::new(),
                depends_on: SmallVec::new(),
            })
        }
        fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
        fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
    }

    fn make_env<'a>(
        tools: &'a mut ToolRegistry, backends: &'a mut BackendRegistry,
        memory: &'a MemoryStore, prompt: &'a mut PromptRegistry,
    ) -> HostEnv<'a> {
        HostEnv::new(tools, backends, memory, prompt, Span::current())
    }

    #[test]
    fn install_and_list() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
        reg.install(Arc::new(HelloModule), &mut env).unwrap();
        assert!(reg.is_installed(&ModuleId::new("hello")));
        assert_eq!(reg.list().len(), 1);
    }

    #[test]
    fn install_twice_fails() {
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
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
        {
            let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(HelloModule), &mut env).unwrap();
        }
        {
            let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
            reg.uninstall(&ModuleId::new("hello"), &mut env).unwrap();
        }
        {
            let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
            reg.install(Arc::new(HelloModule), &mut env).unwrap();
        }
        assert!(reg.is_installed(&ModuleId::new("hello")));
    }

    #[test]
    fn missing_dependency_fails() {
        struct DepModule;
        impl Module for DepModule {
            fn manifest(&self) -> &ModuleManifest {
                use std::sync::OnceLock;
                static M: OnceLock<ModuleManifest> = OnceLock::new();
                M.get_or_init(|| ModuleManifest {
                    id: ModuleId::new("needs_foo"),
                    version: "0.1.0".parse().unwrap(),
                    tools: SmallVec::new(),
                    permissions: SmallVec::new(),
                    depends_on: {
                        let mut v: SmallVec<[ModuleId; 4]> = SmallVec::new();
                        v.push(ModuleId::new("foo"));
                        v
                    },
                })
            }
            fn install(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
            fn uninstall(&self, _: &mut HostEnv<'_>) -> Result<(), ModuleError> { Ok(()) }
        }
        let mut reg = ModuleRegistry::new();
        let mut tools = ToolRegistry::default();
        let mut backends = BackendRegistry::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let mut env = make_env(&mut tools, &mut backends, &memory, &mut prompt);
        let r = reg.install(Arc::new(DepModule), &mut env);
        assert!(matches!(r, Err(ModuleError::MissingDependency(_, _))));
    }
```

- [ ] **Step 3: Run tests**

Run: `cargo test --features agent-module --lib engine::kernel::module::tests`
Expected: 8 tests pass (4 from earlier + 4 new).

- [ ] **Step 4: Commit**

```bash
git add src/engine/kernel/module.rs
git commit -m "feat(plan-0): ModuleRegistry with dependency check"
```

---

## Task 0.16: NoopModule (Demonstrative Module)

**Files:**
- Create: `src/engine/modules/mod.rs`
- Create: `src/engine/modules/noop_module/mod.rs`

This Module does nothing but proves the pattern works end-to-end. Plan 1+ replaces it with real modules.

- [ ] **Step 1: Create modules/mod.rs**

Create `src/engine/modules/mod.rs`:

```rust
//! Built-in and optional Modules. Each submodule is one `impl Module`.
//! The directory structure mirrors the spec's §3.2 Linux-layered tree.

pub mod noop_module;
```

- [ ] **Step 2: Create noop_module/mod.rs**

Create `src/engine/modules/noop_module/mod.rs`:

```rust
//! NoopModule: a Module that does nothing. Proves the kernel + Module pattern
//! works end-to-end. Replaced in Plan 1 by real modules.

use std::sync::OnceLock;
use smallvec::SmallVec;
use crate::engine::kernel::module::{Module, HostEnv, ModuleManifest, ModuleError, ModuleId, ToolSpec, Permission};
use crate::engine::kernel::agent_core::tool::ToolRegistry;
use semver::Version;

pub struct NoopModule;

impl Module for NoopModule {
    fn manifest(&self) -> &ModuleManifest {
        static M: OnceLock<ModuleManifest> = OnceLock::new();
        M.get_or_init(|| ModuleManifest {
            id: ModuleId::new("noop"),
            version: Version::new(0, 1, 0),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }
    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!("NoopModule installed");
        Ok(())
    }
    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        tracing::info!("NoopModule uninstalled");
        Ok(())
    }
}

/// Helper to ensure the unused import stays in scope if the file shrinks.
#[allow(dead_code)]
fn _ensure_tool_registry_in_scope(_: &ToolRegistry) {}
```

- [ ] **Step 3: Wire modules into engine/mod.rs**

Add `pub mod modules;` to `src/engine/mod.rs` (preserve existing exports).

- [ ] **Step 4: Verify `cargo build --features agent-module` compiles**

Run: `cargo build --features agent-module`
Expected: builds.

- [ ] **Step 5: Commit**

```bash
git add src/engine/modules/
git commit -m "feat(plan-0): NoopModule (demonstrative)"
```

---

## Task 0.17: Wire ModuleRegistry into demo Binary

**Files:**
- Modify: `src/main.rs` (or `src/demo.rs`)

- [ ] **Step 1: Read existing main.rs to understand current entry point**

Read: `src/main.rs`
Expected: calls into `gearx::engine::*` to start the demo.

- [ ] **Step 2: Add kernel boot to main**

Add at the top of `fn main()` (after any existing `tracing` init):

```rust
// Boot the kernel
use gearx::engine::kernel::module::{ModuleRegistry, HostEnv};
use gearx::engine::kernel::agent_core::{ToolRegistry, BackendRegistry, PromptRegistry, MemoryStore};
use gearx::engine::modules::noop_module::NoopModule;
use std::sync::Arc;
use tracing::Span;

let mut tools = ToolRegistry::default();
let mut backends = BackendRegistry::default();
let memory = MemoryStore::default();
let mut prompt = PromptRegistry::default();
let span = Span::current();
let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &span);

let mut registry = ModuleRegistry::new();
registry.install(Arc::new(NoopModule), &mut env)
    .expect("NoopModule install failed");
println!("Kernel booted. {} module(s) installed.", registry.list().len());
```

(Preserve any existing demo init code; this block runs **before** it.)

- [ ] **Step 3: Run demo binary**

Run: `cargo run --features agent-module --bin gearx-demo`
Expected: prints "Kernel booted. 1 module(s) installed." and continues to existing demo behavior. Tracing should show "NoopModule installed".

- [ ] **Step 4: Commit**

```bash
git add src/main.rs
git commit -m "feat(plan-0): wire ModuleRegistry into demo entry point"
```

---

## Task 0.18: Final Verification

**Files:** none

- [ ] **Step 1: `cargo build` with default features**

Run: `cargo build`
Expected: succeeds (no new defaults yet; nothing should regress).

- [ ] **Step 2: `cargo build --features agent-module`**

Run: `cargo build --features agent-module`
Expected: succeeds.

- [ ] **Step 3: `cargo test --features agent-module`**

Run: `cargo test --features agent-module`
Expected: all kernel tests pass.

- [ ] **Step 4: `cargo clippy --features agent-module --all-targets -- -D warnings`**

Run: `cargo clippy --features agent-module --all-targets -- -D warnings`
Expected: no warnings. Fix any that surface.

- [ ] **Step 5: Verify demo runs end-to-end**

Run: `cargo run --features agent-module --bin gearx-demo 2>&1 | head -50`
Expected: "Kernel booted. 1 module(s) installed." in output.

- [ ] **Step 6: Final commit (changelog/docs)**

If `clippy` produced fixes, commit them. Otherwise no commit.

```bash
git status
# If clean, no commit. If changes:
git add -A
git commit -m "chore(plan-0): clippy fixes"
```

---

## Self-Review

### Spec Coverage

| Spec Section | Task |
|--------------|------|
| §2.7 Module principle | Task 0.5 (Module trait), Task 0.15 (Registry) |
| §2.8 Linux layering | Task 0.2 (kernel/ structure), Task 0.16 (modules/) |
| §3.1 Architecture diagram | Implicit in directory layout |
| §3.2 Module map (kernel only) | Task 0.2 + 0.6 + 0.7-0.10 |
| §4.1 Tool | Task 0.11 |
| §4.2 Memory (short only) | Task 0.14 (Long-term deferred to Plan 3) |
| §4.3 Perception trait | Task 0.6 stub (real impl Plan 4) |
| §4.4 AgentBundle | Deferred to Plan 1 |
| §4.5 State machine | Deferred to Plan 1 |
| §4.6 DecisionTrigger | Deferred to Plan 1 |
| §4.7 DecisionTicket | Deferred to Plan 1 |
| §6.1 Permission | Task 0.4 |
| §6.2 LlmError | Task 0.6 |
| §10.1 platform table | Tasks 0.7-0.10 (Ipc/Path/AppData/Tty); Process/Manifest/Wakelock deferred |
| §15.1 Linux framing | Tasks 0.5, 0.15 |
| §15.2 Module trait | Task 0.5 |
| §15.3 HostEnv | Task 0.5 |
| §15.4 ModuleRegistry | Task 0.15 |
| §15.5 WASM (deferred) | N/A — Plan 9 |

**Gaps acknowledged**: Anything in §3.1 beyond kernel + agent_core + platform is deferred. All Plans 1-9 build on this foundation.

### Type Consistency Check

- `ModuleId` used consistently (Task 0.3, 0.4, 0.15, 0.16)
- `ModuleManifest` shape consistent (Task 0.4 definition matches Task 0.15 usage)
- `HostEnv` field names consistent (Task 0.5 defined, Task 0.15 used in tests)
- `ModuleError` variants consistent (Task 0.5 declared, Task 0.15 returned)
- `ToolRegistry` fields `map` (not `tools`) consistent (Task 0.11 definition, Task 0.15 used)
- `BackendRegistry` fields `map`/`default` consistent (Task 0.12, Task 0.15 used)

### Placeholder Scan

No "TBD", "TODO", "fill in later", "appropriate error handling" in tasks. All code is shown.

---

## Done When

- [ ] All 18 tasks complete
- [ ] `cargo test --features agent-module` passes (≥ 22 tests)
- [ ] `cargo clippy --features agent-module --all-targets -- -D warnings` clean
- [ ] `cargo run --features agent-module --bin gearx-demo` shows "1 module(s) installed"
- [ ] Spec section 15.1/15.2/15.3/15.4 implementation is in `src/engine/kernel/`
- [ ] At least one demonstrative Module (`NoopModule`) proves the pattern

---

## Next Plan

After Plan 0 is merged, proceed to **Plan 1: Runtime Agent v0**, which will:
- Wrap the existing `src/engine/ecs.rs` and `src/engine/render/*` in `engine::modules::ecs_bevy` and `engine::modules::render_wgpu` modules
- Add `AgentBundle` / `AgentState` / `DecisionTrigger` / `DecisionTicket` to `engine::modules::agent_runtime`
- Wire `MockBackend` into a small demo with one Agent that calls one Tool

Plan 1 spec is referenced but **not written here** — it's a separate plan document.
