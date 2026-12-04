// gearx — editor 优先 binary
//
// 默认进 editor 模式, --play <scene> 跳过 editor 直接进 play 模式。
// E1.2: 真正的 winit + egui 循环 (替换 E1.1 stub)。

use std::path::PathBuf;

use gearx::engine::editor::{app::EditorApp, mode::EditorMode, run_editor};
use gearx::engine::error::install_panic_hook;

fn main() -> anyhow::Result<()> {
    install_panic_hook();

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
    let project_root = args
        .iter()
        .position(|a| a == "--project")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let mut app = EditorApp::new();
    if play_scene.is_some() {
        app.play();
    }

    tracing::info!(
        target: "gearx",
        mode = ?app.mode(),
        play_scene = ?play_scene,
        project_root = ?project_root,
        "gearx editor binary booted"
    );

    // 用 mode 演示 E1.1 状态机工作
    match app.mode() {
        EditorMode::Editor => {
            tracing::info!(target: "gearx", "running in Editor mode (chrome + panels)")
        }
        EditorMode::Playing => {
            tracing::info!(target: "gearx", "running in Playing mode (game loop)")
        }
        EditorMode::Paused => tracing::info!(target: "gearx", "running in Paused mode"),
    }

    // E1.2: enter the actual winit + egui event loop.
    run_editor(app, play_scene, project_root)?;
    Ok(())
}
