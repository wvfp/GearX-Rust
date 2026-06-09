//! Demo binary entry point.
//!
//! Splits the demo into:
//! - `scene`:  wgpu + winit scene that draws a rotating triangle.
//! - `echo_tool`: Tool impl used by the one-Agent demo.
//! - `agent_loop`: Decision loop that drives one `AgentBundle` through
//!   `MockBackend` and invokes `EchoTool`.
//! - `real_agent_loop` (gated by `agent-openai`): same loop but with the
//!   real `OpenAIBackend` and an `OPENAI_API_KEY` env var.
//!
//! `DemoApp::run` boots the engine, then runs the Agent loop as a smoke
//! test, then opens the window for the scene.

mod scene;
#[cfg(feature = "agent-module")]
mod echo_tool;
#[cfg(feature = "agent-module")]
mod agent_loop;
#[cfg(feature = "agent-openai")]
mod real_agent_loop;
#[cfg(feature = "agent-dev")]
mod engine_host;

use gearx::engine::core::GearXEngine;
use gearx::engine::demo::asteroids;
use gearx::engine::ecs::rotation_system;

use scene::{setup_scene, render_frame, SceneResources};
#[cfg(feature = "agent-module")]
use agent_loop::AgentLoopReport;

pub struct DemoApp {
    scene: Option<SceneResources>,
}

impl DemoApp {
    pub fn new() -> Self {
        Self { scene: None }
    }

    pub fn run(&mut self) -> anyhow::Result<()> {
        // Plan 1 / Task 1.10: one-Agent smoke test (MockBackend + EchoTool).
        // Runs BEFORE the window is created so that any failure is reported
        // on stdout, not lost in a window close.
        #[cfg(feature = "agent-module")]
        {
            let report: AgentLoopReport = agent_loop::run(6);
            println!(
                "[agent-demo] cycles={} tool_invocations={}",
                report.cycles, report.tool_invocations
            );
            assert!(
                report.tool_invocations >= 1,
                "EchoTool should have been invoked at least once",
            );
        }

        // Plan 2 / Task 2.10: real LLM (only compiled under `agent-openai`).
        // Silently no-ops when OPENAI_API_KEY is unset so dev machines without
        // a key still run the demo.
        #[cfg(feature = "agent-openai")]
        {
            match real_agent_loop::run_if_configured(3) {
                Some(report) => println!(
                    "[real-agent-demo] cycles={} tool_invocations={}",
                    report.cycles, report.tool_invocations
                ),
                None => println!("[real-agent-demo] OPENAI_API_KEY not set; skipped real backend"),
            }
        }

        // Plan 4 / Task 4.7: spawn an EngineHostServer that the TUI binary
        // can connect to. Prints `enginehost://127.0.0.1:PORT` so a user
        // can copy-paste it into the TUI's `--connect` flag.
        #[cfg(feature = "agent-dev")]
        {
            let addr = engine_host::spawn();
            println!("[engine-host] listening on enginehost://{}", addr);
            println!("[engine-host] run `gearx-tui --connect {}` in another shell", addr);
        }

        // Plan 6: spawn a gRPC EngineHost server alongside the TCP one.
        #[cfg(feature = "agent-grpc")]
        {
            let grpc_addr = engine_host::spawn_grpc();
            println!("[engine-host] gRPC listening on {}", grpc_addr);
        }

        let mut engine = GearXEngine::new("GearX-Pro Demo", 1280, 720);
        engine.initialize()?;

        engine.schedule.add_systems(rotation_system);

        engine
            .resource_manager
            .register_reload_callback(|path| {
                tracing::info!(target: "gearx::demo", "Hot-reload triggered for: {}", path);
            });

        // M1.4: Asteroids demo (additive — runs after the basic triangle).
        // For v0.1 we just print a "demo ready" line; the actual frame
        // callback below uses the basic scene. The asteroids world
        // construction can be exercised by `cargo test --test asteroids_e2e`.
        {
            let (world, schedule, _render) = asteroids::setup_demo(&mut engine)?;
            // We don't merge `world` into `engine.world` (cross-world entity
            // transfer is non-trivial in bevy_ecs) and we don't add
            // `schedule` to `engine.schedule` — the existing `rotation_system`
            // is the only system wired into the demo's frame loop. The
            // asteroids schedule and render path are exercised by the
            // `asteroids_e2e` tests and by future "real" frame-loop work.
            for entity_ref in world.iter_entities() {
                let _ = entity_ref.id();
            }
            drop(schedule);
            println!(
                "[asteroids-demo] spawned {} entities",
                world.iter_entities().count()
            );
        }

        let backend = engine.render_backend();
        self.scene = Some(setup_scene(backend)?);

        engine.run(|eng, dt| {
            if let Some(ref mut scene) = self.scene {
                if let Err(e) = render_frame(eng, scene, dt) {
                    tracing::error!(target: "gearx::demo", "Render error: {}", e);
                }
            }
        })?;

        Ok(())
    }
}
