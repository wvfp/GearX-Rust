# ADR-001: 依赖稳定化决策（winit / bevy_ecs / bevy_reflect）

- **Status:** Accepted
- **Date:** 2026-12-03
- **Deciders:** 引擎维护者
- **相关:** ROADMAP R0 · P2-1 · D8

## Context

基线（`main` @ `ec863d0`）锁定：

| 依赖 | 基线版本 | 审计时 crates.io 最新 |
|------|----------|------------------------|
| winit | 0.31.0-beta.2 | 0.31.0-beta.4（仍为 beta，尚无 0.31 正式版） |
| bevy_ecs | 0.19.0-rc.2 | 0.20.1（正式版） |
| bevy_reflect | 0.19.0-rc.2 | 0.20.1（正式版） |

约束与事实：

- winit 0.31 尚无稳定版，事件循环 / 窗口 API 仍可能在 beta 之间变动。
- bevy_ecs / bevy_reflect 已有 0.20.1 正式版，但与 0.19-rc.2 存在 API 差异（Schedule、SystemParam、Reflect 派生与注册）。
- `bevy_ecs 0.19.0-rc.2` 声明 `rust-version = 1.95.0`，`winit` 声明 1.85；工作区原 `rust-version = 1.81` 与事实不符。
- R1 计划把窗口与事件循环收敛到 `platform::desktop`，在此之前大幅更换 winit 会增加回归面。

## Decision

1. **R0 不升级依赖**。保持 `winit 0.31.0-beta.2`、`bevy_ecs / bevy_reflect 0.19.0-rc.2`，以最小变更完成止血与基线。
2. **winit 继续停留在 beta**，直到出现 0.31 正式版或 0.32；所有 winit 调用限制在 `platform::desktop`（R1 D7）。每个阶段边界（R1 / R2 / R3 结束）复查一次升级窗口。
3. **bevy_ecs / bevy_reflect 升级到 0.20.1 作为独立提交**，安排在 R1 完成后、R2 开始前：
   - 分支 `deps/bevy-0.20`，不夹带功能改动；
   - 通过 `cargo test --workspace`、最小 feature 配置与完整质量门禁；
   - 升级后在本 ADR 追加决策记录（必要时拆出新 ADR）。
4. 工作区 `rust-version` 修正为 **1.95**，`rust-toolchain.toml` 固定 **1.96.0**，保证 fmt / clippy 在本地与 CI 一致。

## Consequences

- 当前所有测试与质量门禁可绿灯运行，R0 不被依赖迁移拖慢。
- beta 风险被限制在平台层，编辑器 / 运行时逻辑不直接接触 winit 类型。
- bevy_ecs 升级仍是一次真实成本，必须在 R2 渲染闭环前完成，避免与渲染改造交叉。
- MSRV 从 1.81 提升到 1.95，旧工具链用户需要升级；这是依赖事实决定的下限，不是新增要求。

## Alternatives considered

| 方案 | 结论 |
|------|------|
| R0 立即升级到 bevy_ecs 0.20.1 + winit beta.4 | 拒绝：R0 目标是止血；迁移与编辑器 / 渲染重写交叉，回归不可控 |
| 长期停留在 rc / beta，不设升级窗口 | 拒绝：与 D8 冲突，风险持续累积 |
| 把 3D 或渲染拆成独立 crate 以规避依赖 | 拒绝：当前规模不值得，见 ADR-006 倾向 |

## Follow-ups

- R1：落地 `platform::desktop`，集中 winit 事件翻译。
- R1 结束后：执行 bevy 0.20.1 升级分支并更新本 ADR。
- CI：`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo fmt --check` 已成为 PR 必过项（`.github/workflows/ci.yml`）。
