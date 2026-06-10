# Plan 7: WASM SDK + Third-Party Module Ecosystem

**Date:** 2026-06-09

## 目标

把 Plan 5 的 WASM 模块加载能力暴露给外部作者：

- `gearx-sdk` crate — 模块作者侧 SDK（ManifestBuilder、#[tool]、host 导入、build.rs manifest 注入）
- `gearx-sdk-cli` 二进制 — `init` / `build` / `validate` / `install`
- `gearx-kernel-types` — 共享纯数据类型（ModuleId, SemVer, SemVerReq, Permission, ToolSpec, Dep, WasmModuleManifest）
- `depends_on` 升级：从 `Vec<ModuleId>` 升级为 `Vec<Dep { id, range: SemVerReq }>`，引擎可在未来加入 pubgrub 求解

## 物理结构

```
g:\Code\Rust-GearX\
├── Cargo.toml                              新：workspace 根
├── crates\
│   ├── gearx\                              原 src/ 整个迁移进来
│   │   ├── Cargo.toml
│   │   ├── build.rs
│   │   ├── proto\
│   │   ├── wit\
│   │   ├── src\
│   │   └── tests\
│   ├── gearx-kernel-types\                 新：纯数据 schema
│   │   ├── Cargo.toml
│   │   └── src\ {lib,module_id,semver,permission,wasm_manifest}.rs
│   ├── gearx-sdk-macros\                   新：#[tool] proc-macro
│   │   ├── Cargo.toml
│   │   └── src\lib.rs
│   ├── gearx-sdk\                          新：author SDK
│   │   ├── Cargo.toml
│   │   └── src\ {lib,manifest,host,builder}.rs
│   └── gearx-sdk-cli\                      新：4 个子命令
│       ├── Cargo.toml
│       └── src\ {main,error,init,build,validate,install}.rs
├── examples\greeter_wasm\                  新：最小示例
│   ├── Cargo.toml
│   ├── build.rs
│   ├── manifest.toml
│   └── src\lib.rs
└── docs\superpowers\plans\2026-06-09-wasm-sdk-design.md  设计文档
```

## 关键实现点（执行顺序）

1. **Workspace 化**：创建根 `Cargo.toml`；把引擎原内容迁入 `crates/gearx`。
2. **gearx-kernel-types**：把 `engine::kernel::module` 里的 4 个纯数据类型 + Plan 5 的 `WasmModuleManifest` 迁到独立 crate；新增 `SemVerReq` 和 `Dep`（带 range）。
3. **engine 接入**：`crates/gearx/src/engine/kernel/module.rs` 改为 `pub use gearx_kernel_types::*`；`wasm_loader/manifest.rs` 同理改为 re-export；`depends_on` 类型从 `SmallVec<[ModuleId; 4]>` 升级为 `SmallVec<[Dep; 4]>`。
4. **gearx-sdk**：`ManifestBuilder::new(id, version).permission(p).tool(t).depends_on(Dep {id, range}).build() → WasmModuleManifest`；`host.rs` 提供 wasm32 下的 `extern "C"` 声明 + fallback stub；`builder.rs` 用 `wasm-encoder` 的 `CustomSection` 把 CBOR manifest 注入 `.wasm`。
5. **gearx-sdk-macros**：`#[tool] fn foo(args: Args) -> Out` 展开为 `#[no_mangle] pub extern "C" fn gearx_tool_foo(ptr, len) -> u64`，JSON 反序列化 args、调原函数、JSON 序列化返回、返回 `(ptr << 32) | len`。
6. **gearx-sdk-cli**：`clap` 4 个子命令 — `init`（生成模板）、`build`（`cargo build --target wasm32-unknown-unknown` + build.rs 已注入 manifest）、`validate`（解析并打印 manifest + 检查导出）、`install`（按 `<id>/<version>/module.wasm` 布局复制到 registry 目录）。
7. **examples/greeter_wasm**：一个最小可构建模块，用真实的 `gearx-sdk`/`gearx-sdk-macros`。

## 验证

- `cargo build --workspace` 全通过
- `cargo test --workspace`（default features）全通过
- `cargo test -p gearx --features agent-dev,agent-openai,agent-anthropic,agent-wasm,agent-grpc` 保持 Plan 6 之前的测试全绿

---

# Plan 7.1: WASM SDK 工具链端到端 e2e

**Date:** 2026-06-09 (同日追加)

## 目标

Plan 7 的子迭代。Plan 7 把工具链拆分到位、协议定义清楚，但还**没有把 `cargo build --target wasm32` → `install` → `WasmModuleLoader::scan` 这条线真跑通过**。Plan 7.1 收这条"最后一公里"。

## 范围（不进 Plan 7.1 的）

- `WasmToolAdapter::invoke_json` 真实调用 wasm 导出（保持 v0.1 stub）
- `wasm32-unknown-unknown` target 的自动安装（文档提示）
- 自动化 CI 配置（按需后续做）

## 现状问题（Plan 7 收尾时已知）

1. `examples/greeter_wasm/Cargo.toml` 路径错（`../crates/gearx-sdk` 应为 `../../crates/gearx-sdk`）
2. `gearx-sdk build` 不打印 `.injected.wasm` 路径，作者找不到产物
3. `gearx-sdk install` 用 `vendor/name` 目录布局，引擎 `WasmModuleLoader::scan` 用 `vendor.name` → 不一致
4. 没有真 e2e 集成测试
5. `gearx-sdk-macros` 的 `#[tool]` 展开用了 `pub extern "C" fn #export_name(...)` 把 String 当 ident，编译失败
6. 引擎 `WasmInstance::instantiate` 不提供 host imports，rustc 产出的 `cdylib` 因 `gearx_sdk::host::log` 的 `extern "C"` 声明带 1 个 import，instantiate 报 `expected 1 imports, found 0`
7. 引擎 export-name 校验写的是 `tool_<name>`，但 `#[tool]` 宏生成 `gearx_tool_<name>` → 校验永远 warn 但不 fail
8. `build.rs` 调 `inject_via_build_script()` 想找 .wasm，但 build.rs 在 cdylib 编译**前**跑，必然找不到

## 实施

### 1. 路径 / build.rs 修正
- 修 `examples/greeter_wasm/Cargo.toml` 路径
- 让 `build.rs` 退化为空操作（仅 `rerun-if-changed=manifest.toml`），真正 inject 挪到 CLI `build` 之后

### 2. CLI `build` 子命令
- 调 `cargo build --target wasm32-unknown-unknown`
- 解析 `manifest.toml`（`gearx_sdk::manifest::parse_manifest_toml`）
- 在 `target/wasm32-unknown-unknown/<profile>/` 找任一 `*.wasm`
- 调 `gearx_sdk::builder::inject_manifest()` 写到 `<name>.injected.wasm`
- `println!("ok: {}", path)` 让用户能直接喂给 `install`

### 3. CLI `install` 子命令
- 改用 `id.as_str().replace('/', ".")` 布局，与 `WasmModuleLoader::scan` 对齐

### 4. 修 `gearx-sdk-macros` 的 `#[tool]`
- 用 `quote::format_ident!` 拼一个内部名（`__gearx_tool_wrapper_<fn_name>`）
- 用 `#[export_name = "gearx_tool_<fn_name>"]` 而不是把字符串当 ident

### 5. 引擎 `WasmInstance::instantiate` 提供 v0.1 host imports
- 新增 `build_v01_host_imports(store, module) -> Vec<Extern>`
- 遍历 `module.imports()`，对 `gearx.__gearx_log` 提供 `Func::wrap` stub
- 其它 v0.1 未知 import：跳过（v0.2 拒绝）

### 6. export-name 约定
- 引擎校验改成 `gearx_tool_<name>`，与 `#[tool]` 宏对齐

### 7. e2e 集成测试
- 新增 `crates/gearx/tests/sdk_e2e.rs`，`#[ignore]`（默认不跑，需 `cargo test -- --ignored`）
- 步骤：find example → `cargo build --target wasm32` → find .wasm → `parse_manifest_toml` → `inject_manifest` → 调 `cargo run -p gearx-sdk-cli -- install` → `WasmModuleLoader::scan` → 验证 `tools.get("greet")` 注册成功
- 缺 `wasm32-unknown-unknown` target 时**优雅 skip**（eprintln 提示 + return），不挂掉

## 验证

```bash
# 必备前置（一次性）
rustup target add wasm32-unknown-unknown

# 默认 cargo test 不跑（#[ignore]）
cargo test --workspace                                     # 17 + 1 ignored doctest
cargo test -p gearx --features agent-wasm                  # 145 lib + 0 ignored

# 显式触发 e2e
cargo test -p gearx --features agent-wasm --test sdk_e2e -- --ignored
# → ok: target\wasm32-unknown-unknown\debug\greeter_wasm.injected.wasm
# → installed: ...\registry\acme.greeter\0.1.0\module.wasm
# → test sdk_init_build_install_scan ... ok

# CLI 走一遍
cd examples/greeter_wasm
gearx-sdk build              # → ok: target\wasm32-unknown-unknown\debug\greeter_wasm.injected.wasm
gearx-sdk install target\wasm32-unknown-unknown\debug\greeter_wasm.injected.wasm --registry registry
# → installed: registry\acme.greeter\0.1.0\module.wasm
```

## 涉及文件

- `examples/greeter_wasm/Cargo.toml` — 路径
- `examples/greeter_wasm/build.rs` — 退化为 noop
- `crates/gearx-sdk-cli/src/build.rs` — post-build inject + 路径打印
- `crates/gearx-sdk-cli/src/init.rs` — 模板 build.rs 改 noop
- `crates/gearx-sdk-cli/src/install.rs` — `vendor.name` 布局
- `crates/gearx-sdk-macros/src/lib.rs` — `format_ident!` + `#[export_name]`
- `crates/gearx/src/engine/modules/wasm_loader/instance.rs` — v0.1 host imports
- `crates/gearx/tests/sdk_e2e.rs` — 新文件
- `crates/gearx/Cargo.toml` — dev-dep `gearx-sdk`

---

# Plan 7.2: 对齐 ModuleManifest 到 Dep+SemVerReq

**Date:** 2026-06-09 (同日追加)

## 目标

Plan 7 把 `gearx-kernel-types::WasmModuleManifest.depends_on` 升级成了 `SmallVec<[Dep; 4]>`，但**没动 engine 侧的 `kernel::module::ModuleManifest`**——它还停留在 `SmallVec<[ModuleId; 4]>`。Plan 7.2 收这条尾巴：

- engine 侧 `ModuleManifest.depends_on` 切到 `Dep`
- `ModuleRegistry::install` 改用 `dep.range.matches(&installed.version)` 校验
- 新增 `ModuleError::IncompatibleDependency` 错误变体
- 统一 engine 侧 legacy `WasmModuleManifest`（`wasm_loader/manifest.rs`）也切到 `Dep`，消除重复 schema

## 范围（不进 Plan 7.2 的）

- `pubgrub` 全量求解（v0.1 用逐条 `range.matches` 足够；冲突检测留 Plan 7.3）
- `gearx-sdk` 侧 toml/cbor 序列化格式（已经在 Plan 7 用 `Dep` 表达，无需动）

## 实施

### 1. `crates/gearx/src/engine/kernel/module.rs`
- `ModuleManifest.depends_on: SmallVec<[ModuleId; 4]>` → `SmallVec<[Dep; 4]>`
- 新增 `ModuleError::IncompatibleDependency { module, dep, range, found }`
- `ModuleRegistry::install` 改用 `dep.range.matches(&installed.manifest.version)` 校验：缺失 → `MissingDependency`，版本不匹配 → `IncompatibleDependency`
- `missing_dependency_fails` 测试改用 `Dep { id, range: SemVerReq::any() }`（默认 any 仍然等价于旧行为）

### 2. `crates/gearx/src/engine/modules/wasm_loader/manifest.rs`
- legacy `WasmModuleManifest.depends_on: SmallVec<[ModuleId; 4]>` → `SmallVec<[Dep; 4]>`
- `use` 加 `Dep`

### 3. Cascade 7 个 engine module
`agent_runtime` / `render_wgpu` / `ecs_bevy` / `noop_module` / `openai_backend` / `anthropic_backend` / `wasm_loader::instance` (3 处) / `wasm_loader::loader` (1 处) / `tests/wasm_e2e.rs`（1 处）— 所有 `depends_on: SmallVec::new()` / `smallvec![]` 字面量通过类型推断自动适配新元素类型 `Dep`，**零字面量改动**。

### 4. 新增 2 个测试（`kernel/module.rs`）
- `incompatible_dependency_fails`：先装 `acme/lower` v0.1.0，再装 `acme/needs_at_least_two`（requires `>=0.2.0`）→ 断言 `IncompatibleDependency` 4 个字段值（module / dep / range / found）
- `any_range_accepts_installed_version`：默认 `SemVerReq::any()` 接受任何已装版本

## 验证

```bash
cargo test --workspace                                      # 17 (无回归)
cargo test -p gearx --features agent-wasm,agent-dev,agent-openai,agent-anthropic
# → 148 lib + 2 demo + 1 wasm_e2e + 1 ignored sdk_e2e = 152
#   (比 Plan 7.1 后的 146 多 2 个新增 Dep range 测试)

cargo test -p gearx --features agent-wasm --test sdk_e2e -- --ignored
# → installed: ...\registry\acme.greeter\0.1.0\module.wasm
# → test sdk_init_build_install_scan ... ok
```

## 涉及文件

- `crates/gearx/src/engine/kernel/module.rs` — `ModuleManifest.depends_on` 切到 `Dep` + `IncompatibleDependency` + install 校验 + 2 个新测试
- `crates/gearx/src/engine/modules/wasm_loader/manifest.rs` — legacy `WasmModuleManifest.depends_on` 切到 `Dep`
- 7 个 cascade 文件——零字面量改动，仅类型层受影响
- `docs/superpowers/plans/2026-06-09-wasm-sdk-plan.md` — 本节

## 后续

- **Plan 7.3 (候选)**: pubgrub solver。写 `DependencyProvider`、求解循环、冲突检测报告。当前 v0.1 不需要（"装一个模块"是顺序流程，不存在多模块同时声明冲突约束的场景）。
- **Plan 7.4 (候选)**: `ModuleManifest.depends_on` 持久化 + `ModuleRegistry::uninstall` 拒绝"还有别人依赖"的目标。

---

# Plan 7.5: 真实 WasmToolAdapter::invoke_json

**Date:** 2026-06-09 (同日追加)

## 目标

Plan 7.1 显式把 `WasmToolAdapter::invoke_json` 留作 stub，Plan 7.5 收这一条。**真实打通整个 ABI 桥接**：从 `ErasedTool::invoke_json(args: serde_json::Value)` 到 wasm32 线性内存写入、`gearx_tool_<name>` 导出调用、读回结果、解析 JSON。

## ABI（由 `gearx-sdk-macros` 决定）

```rust
#[export_name = "gearx_tool_<name>"]
pub extern "C" fn __gearx_tool_wrapper_<name>(args_ptr: *mut u8, args_len: usize) -> u64;
```

- `args_ptr`, `args_len`：host 写入线性内存的 JSON args 位置
- 返回值：`u64` packed `(result_ptr << 32) | result_len`，或 0 表示错误
- 宏在 wasm 侧 `serde_json::from_slice` + 调原 fn + `serde_json::to_vec` + `mem::forget` Vec

## 关键设计：end-of-memory IPC 区

Host 写 args 不能用 `IPC_BASE = 0`：

- Rust stdlib `slice::from_raw_parts(data, len)` 在 wasm32 上**拒绝 `data=0`**（slice precondition check 把 0 当 null pointer）
- 用固定非 0 offset（如 1024）会和 wasm 静态数据/堆/栈冲突（不同工具链布局不同）

最终方案：**每次调用前 `memory.grow` 扩线性内存到 args 大小，IPC 区在 `current_size_bytes`（grow 前的 size）**。这个 offset 总是非 0，且永远在 wasm 静态数据/堆/栈之外。

## 实施

### 1. `crates/gearx/src/engine/modules/wasm_loader/instance.rs`
- `WasmInstance.store`: `tokio::sync::Mutex` → `parking_lot::Mutex`（同步访问，不再 async）
- `WasmInstance::invoke_tool` 改 sync，真实现：
  1. 序列化 args JSON
  2. lock store, get memory export
  3. `current_size = memory.size() * 65536`
  4. `needed_pages = (args.len() + 8).div_ceil(65536)`
  5. `memory.grow(needed_pages)` if needed
  6. `memory.write(current_size, args_bytes)`
  7. `func.typed::<(i32,i32), i64>().call((current_size as i32, args_len as i32))`
  8. 解码 ret val: `result_ptr = (ret >> 32) & 0xFFFF_FFFF; result_len = ret & 0xFFFF_FFFF`
  9. `memory.read(result_ptr, result_len)` → bytes
  10. `serde_json::from_slice(bytes)` → `serde_json::Value`

### 2. `crates/gearx/src/engine/modules/wasm_loader/module.rs`
- `WasmToolAdapter::invoke_json` 调 `self.instance.invoke_tool(&self.name, args)`
- `WasmLoadError::ToolFailed(name, msg)` → `AgentError::Tool { name, source: Box<dyn Error + Send + Sync> }`

### 3. `crates/gearx-sdk-macros/src/lib.rs` — 修 is_null() bug
- 旧：`if args_ptr.is_null() || args_len == 0 { return 0; }`
- 新：`if args_len == 0 { return 0; }`（wasm32 线性内存地址 0 是合法 first byte，不是 null）

### 4. 新增测试
- `invoke_tool_reads_result_from_linear_memory`：fixture 用 wasm_encoder 构建 wasm（1 page memory + data segment + `gearx_tool_<name>` 函数体返 packed `(data_offset, len)`），host 端调 invoke，断言返 `{"greeting":"hello"}`
- `invoke_tool_without_memory_export_errors`：无 memory export 的 fixture 走错误路径

### 5. 更新 `crates/gearx/tests/sdk_e2e.rs`
- 旧：断言 `greet.invoke_json(...)` 返 Err（v0.1 stub）
- 新：断言返 `Ok({"message": "hello, world"})`（Plan 7.5 真实现）

## 验证

```bash
cargo test -p gearx --features agent-wasm,agent-dev,agent-openai,agent-anthropic
# → 150 lib + 2 demo + 1 wasm_e2e + 1 ignored sdk_e2e = 154
#   (比 Plan 7.2 后 148 多 2 个新增 invoke 测试)

cargo test -p gearx --features agent-wasm --test sdk_e2e -- --ignored
# → installed: ...\registry\acme.greeter\0.1.0\module.wasm
# → greet.invoke_json({"name": "world"}) 返 {"message": "hello, world"}
# → test sdk_init_build_install_scan ... ok
```

## 涉及文件

- `crates/gearx/src/engine/modules/wasm_loader/instance.rs` — store 换 parking_lot::Mutex, invoke_tool 改 sync 真实现
- `crates/gearx/src/engine/modules/wasm_loader/module.rs` — WasmToolAdapter::invoke_json 调真 invoke_tool + 新增 2 个测试 + 新 fixture (memory section + data section)
- `crates/gearx-sdk-macros/src/lib.rs` — 修 is_null() bug
- `crates/gearx/tests/sdk_e2e.rs` — 断言改 Ok
- `docs/superpowers/plans/2026-06-09-wasm-sdk-plan.md` — 本节

## 后续

- **Plan 7.5.1 (候选)**: 内存池复用 high region，避免每次调用 grow 泄漏（v0.1 接受泄漏是因为单次会话 grow 有限）
- **Plan 7.5.2 (候选)**: WIT 化 ABI（用 `cabi_realloc` / multi-value）替代 hand-rolled `(ptr << 32) | len` 打包
- **Plan 7.6 (候选)**: Component-model migration（Plan 7+ 原 roadmap 的下一项）
