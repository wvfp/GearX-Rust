// gearx — editor 优先 binary (Plan E1.1 placeholder)
//
// E1.1 阶段 0.2: 验证 binary 改名 + 编译过。Task 1.3 会接 EditorApp。
// E1.2 会接 winit + egui。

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

    tracing::info!(target: "gearx", "gearx editor binary booted (E1.1 placeholder)");
    Ok(())
}
