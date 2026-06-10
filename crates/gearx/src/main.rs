mod demo;

#[cfg(feature = "agent-module")]
use std::sync::Arc;
#[cfg(feature = "agent-module")]
use tracing::Span;

#[cfg(feature = "agent-module")]
use gearx::engine::kernel::agent_core::{BackendRegistry, MemoryStore, PromptRegistry, ToolRegistry};
#[cfg(feature = "agent-module")]
use gearx::engine::kernel::module::{HostEnv, ModuleRegistry};
#[cfg(feature = "agent-module")]
use gearx::engine::modules::noop_module::NoopModule;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env_lossy()
                .add_directive(
                    "wgpu_hal=OFF"
                        .parse()
                        .expect("valid filter directive"),
                ),
        )
        .with_target(true)
        .init();

    // Boot the kernel: create core registries, install NoopModule as a smoke test.
    #[cfg(feature = "agent-module")]
    {
        let mut tools = ToolRegistry::default();
        let mut backends = <BackendRegistry as Default>::default();
        let memory = MemoryStore::default();
        let mut prompt = PromptRegistry::default();
        let span = Span::current();
        let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &span);

        let mut registry = ModuleRegistry::new();
        registry
            .install(Arc::new(NoopModule), &mut env)
            .expect("NoopModule install failed");
        println!("Kernel booted. {} module(s) installed.", registry.list().len());
    }

    let mut demo = demo::DemoApp::new();
    demo.run()
}
