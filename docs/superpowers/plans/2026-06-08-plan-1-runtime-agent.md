# Plan 1: Runtime Agent v0

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the existing ECS and renderer concrete `Module`s, add the Agent runtime types (`AgentBundle` / `AgentState` / `DecisionTrigger` / `DecisionTicket` / `Perception`), and wire a one-Agent demo that calls a Tool through `MockBackend`.

**Architecture:**
- New module `engine::modules::agent_runtime` owns bevy_ecs-dependent types (state machine, bundle, trigger, ticket, perception). The kernel stays pure.
- `engine::modules::render_wgpu` and `engine::modules::ecs_bevy` are thin wrapper modules that re-export the existing engine submodules.
- `Tool` signature gains a `ToolContext { world, entity, policy, mem }` parameter via a default-implemented method so existing tools keep working (backward compat).
- Demo binary adds: spawn one Agent Entity with `MockBackend`, schedule a `decide_system` that calls one Tool (e.g. `Echo`).

**Tech Stack:** `bevy_ecs 0.19.0-rc.2`, `tokio::sync::oneshot`, existing kernel types.

**Reference spec:** [`docs/superpowers/specs/2026-06-08-agent-first-class-design.md`](../specs/2026-06-08-agent-first-class-design.md) — §4.1/4.3/4.4/4.5/4.6/4.7, §5.1, §7.

---

## Plan Decomposition (Context)

Plan 0 laid the kernel + Module system. Plan 1 builds the runtime Agent on top.

**Plan 1 deliverable:** Demo binary `--features agent-runtime` shows one Agent that, on schedule, calls `MockBackend` and invokes one Tool. ECS state is observable.

---

## Task 1.0: Verify Plan 0 still passes

**Files:** none

- [ ] **Step 1:** Run `cargo build --features agent-module` — must succeed
- [ ] **Step 2:** Run `cargo test --features agent-module --lib` — 24 tests must pass

---

## Task 1.1: ToolContext + updated Tool signature

**Files:**
- Modify: `src/engine/kernel/agent_core/tool.rs`

Add `ToolContext` struct, change `Tool::invoke` to take it, provide default impl so existing typed tools keep compiling.

- [ ] **Step 1:** Add `ToolContext` to `tool.rs`
- [ ] **Step 2:** Change `Tool::invoke` signature to `fn invoke(&self, ctx: &ToolContext, args: Self::Args) -> Result<Self::Output, AgentError>`
- [ ] **Step 3:** Update `FnTool::func` and `register_fn` signature
- [ ] **Step 4:** Update `ErasedAdapter` to pass empty context
- [ ] **Step 5:** Update existing tests to pass `&ToolContext::default()` or a fresh `ToolContext { .. }`
- [ ] **Step 6:** Run `cargo test --features agent-module --lib engine::kernel::agent_core::tool::tests` — 3 tests pass

---

## Task 1.2: EcsBevyModule (wraps existing ecs.rs)

**Files:**
- Create: `src/engine/modules/ecs_bevy/mod.rs`

A module that re-exports the existing `engine::ecs` types so the kernel's `engine::ecs` namespace can be referenced through a `Module` for future hot-swap.

- [ ] **Step 1:** Create the module struct + impl `Module`
- [ ] **Step 2:** Add `pub mod ecs_bevy;` to `src/engine/modules/mod.rs`
- [ ] **Step 3:** Build — `cargo build --features agent-module`

---

## Task 1.3: RenderModule (wraps existing render)

**Files:**
- Create: `src/engine/modules/render_wgpu/mod.rs`

- [ ] **Step 1:** Create the module
- [ ] **Step 2:** Add to modules/mod.rs
- [ ] **Step 3:** Build

---

## Task 1.4: AgentId, Persona, AgentBundle

**Files:**
- Create: `src/engine/modules/agent_runtime/id.rs`
- Create: `src/engine/modules/agent_runtime/persona.rs`
- Create: `src/engine/modules/agent_runtime/bundle.rs`
- Create: `src/engine/modules/agent_runtime/mod.rs` (declares submodules, exports)

These types depend on bevy_ecs (`#[derive(Bundle)]`) — they live in `modules/`, not `kernel/`.

- [ ] **Step 1:** `AgentId(String)` newtype with `new` / `as_str` / `Display`
- [ ] **Step 2:** `Persona { name, backstory, traits, system_prompt }`
- [ ] **Step 3:** `AgentBundle { id, persona, state, trigger, memory_link }` with `#[derive(Bundle)]`
- [ ] **Step 4:** Build

---

## Task 1.5: AgentState state machine

**Files:**
- Create: `src/engine/modules/agent_runtime/state.rs`

- [ ] **Step 1:** Define `AgentState` enum (Idle / Thinking / Acting / Cooldown / Disabled)
- [ ] **Step 2:** Define `DisableReason` enum
- [ ] **Step 3:** Add `is_disabled()`, `is_thinking()`, `is_idle()` helpers
- [ ] **Step 4:** Add unit tests for transitions
- [ ] **Step 5:** Run tests

---

## Task 1.6: DecisionTrigger

**Files:**
- Create: `src/engine/modules/agent_runtime/trigger.rs`

- [ ] **Step 1:** Define `DecisionTrigger { interval, on_events, cooldown_after_event }` as `#[derive(Component, Default)]`
- [ ] **Step 2:** Add `should_fire(now, last_decided, last_event)` predicate
- [ ] **Step 3:** Tests

---

## Task 1.7: DecisionTicket (async oneshot)

**Files:**
- Create: `src/engine/modules/agent_runtime/ticket.rs`

- [ ] **Step 1:** Define `TicketId(Uuid)`, `DecisionTicket { id, agent, requested_at, handle }`
- [ ] **Step 2:** Add `DecisionTicket::new(agent, backend, request) -> Self` that spawns the tokio task
- [ ] **Step 3:** Add `try_take(self) -> Option<Result<LlmResponse, AgentError>>`
- [ ] **Step 4:** Tests with MockBackend (async)

---

## Task 1.8: EcsPerception (snapshot from bevy_ecs world)

**Files:**
- Create: `src/engine/modules/agent_runtime/perception.rs`

- [ ] **Step 1:** Define `Perception { agent_id, position, nearby_entities, recent_events, world_summary }` and `EntitySnapshot`
- [ ] **Step 2:** Define `EcsPerception` (no-op snapshot for v0 — returns position only via Transform component)
- [ ] **Step 3:** Tests

---

## Task 1.9: AgentRuntime module + register all sub-types

**Files:**
- Create: `src/engine/modules/agent_runtime/mod.rs`

- [ ] **Step 1:** Declare submodules
- [ ] **Step 2:** Define `AgentRuntimeModule` struct + `Module` impl
- [ ] **Step 3:** Add `pub mod agent_runtime;` to `src/engine/modules/mod.rs`
- [ ] **Step 4:** Build

---

## Task 1.10: One-Agent demo (MockBackend + EchoTool)

**Files:**
- Modify: `src/main.rs`
- Create: `src/demo/echo_tool.rs`
- Create: `src/demo/agent_loop.rs`

- [ ] **Step 1:** Create `EchoTool` (Tool impl with `Args { message: String }`, `Output { echoed: String }`)
- [ ] **Step 2:** Create `agent_loop::run(world, backend, tool)` async fn — uses `MockBackend`, builds `LlmRequest`, awaits response, invokes EchoTool, returns output
- [ ] **Step 3:** In `main.rs`, after kernel boot, register `EchoTool`, install `AgentRuntimeModule`, create bevy World, spawn one AgentBundle, run a few cycles
- [ ] **Step 4:** Print results, assert EchoTool was called at least once
- [ ] **Step 5:** Run `cargo run --features agent-module --bin gearx-demo`
- [ ] **Step 6:** Run `cargo test --features agent-module --lib` — all tests pass

---

## Self-Review

### Spec Coverage

| Spec Section | Task |
|--------------|------|
| §4.1 Tool (ToolContext) | Task 1.1 |
| §4.3 Perception | Task 1.8 |
| §4.4 AgentBundle | Task 1.4 |
| §4.5 State machine + Disabled | Task 1.5 |
| §4.6 DecisionTrigger | Task 1.6 |
| §4.7 DecisionTicket | Task 1.7 |
| §5.1 Runtime data flow (perceive/decide/dispatch) | Task 1.10 |
| §7 AgentDefaults | Embedded in trigger.rs defaults |

### Type Consistency Check

- `AgentBundle` fields match across Task 1.4 (definition) and Task 1.10 (usage)
- `AgentState` variants match across Task 1.5 and Task 1.10
- `Tool::invoke(ctx, args)` consistent across Task 1.1, 1.10

---

## Done When

- [ ] All 11 tasks complete
- [ ] `cargo test --features agent-module --lib` passes (≥ 30 tests)
- [ ] `cargo build --features agent-module` succeeds
- [ ] `cargo run --features agent-module --bin gearx-demo` shows Agent ran, EchoTool invoked

---

## Next Plan

After Plan 1: **Plan 2: OpenAI Backend** (`engine::modules::openai_backend` with real LlmBackend impl).
