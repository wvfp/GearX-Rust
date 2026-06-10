// gearx — editor 优先 binary (Plan E1.1 Task 1.3)
//
// 默认进 editor 模式, --play <scene> 跳过 editor 直接进 play 模式 (TODO E1.3 真实接)。
// E1.1 阶段: 验证 --play flag 解析 + EditorApp 状态机。E1.2 接 winit + egui。

use gearx::engine::editor::{app::EditorApp, mode::EditorMode};

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy()
                .add_directive("wgpu_hal=OFF".parse().expect("valid filter directive")),
        )
        .with_target(true)
        .init();

    let args: Vec<String> = std::env::args().collect();
    let play_scene = args
        .iter()
        .position(|a| a == "--play")
        .and_then(|i| args.get(i + 1).cloned());

    let mut app = EditorApp::new();
    if play_scene.is_some() {
        app.play();
    }

    tracing::info!(
        target: "gearx",
        mode = ?app.mode(),
        play_scene = ?play_scene,
        "gearx editor binary booted"
    );

    // E1.1 阶段: 不进 egui loop, 直接退出 (E1.2 替换为 winit + egui run)
    if app.should_quit() {
        return Ok(());
    }

    // 用 mode 演示 E1.1 状态机工作
    match app.mode() {
        EditorMode::Editor => tracing::info!(target: "gearx", "running in Editor mode (chrome + panels)"),
        EditorMode::Playing => tracing::info!(target: "gearx", "running in Playing mode (game loop)"),
        EditorMode::Paused => tracing::info!(target: "gearx", "running in Paused mode"),
    }

    Ok(())
}
