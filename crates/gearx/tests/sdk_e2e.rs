//! End-to-end smoke test for the Plan 7 SDK toolchain.
//!
//! Drives the full pipeline:
//!   1. `cargo build --target wasm32-unknown-unknown` on the
//!      `examples/greeter_wasm` example
//!   2. `gearx-sdk install` on the produced `.injected.wasm` (drives
//!      the same `inject_manifest` + `vendor.name/version/module.wasm`
//!      layout the CLI uses)
//!   3. `WasmModuleLoader::scan` on the install destination
//!   4. Verifies the `greet` tool is registered in the `ToolRegistry`
//!
//! Gated by `#[ignore]` so the default `cargo test` does not require
//! the `wasm32-unknown-unknown` target. Run with:
//!   cargo test -p gearx --features agent-wasm --test sdk_e2e -- --ignored
//!
//! Also auto-skips (with a clear message) when the wasm32 target is
//! not installed, so a missing toolchain produces a passing test
//! rather than a hard failure on a developer machine.

#![cfg(feature = "agent-wasm")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use gearx::engine::kernel::agent_core::prompt::PromptRegistry;
use gearx::engine::kernel::agent_core::{BackendRegistry, MemoryStore, ToolRegistry};
use gearx::engine::kernel::module::{HostEnv, ModuleRegistry};
use gearx::engine::modules::wasm_loader::WasmModuleLoader;
use tempfile::TempDir;
use wasmtime::Engine;

/// Locate the workspace root by walking up from CARGO_MANIFEST_DIR
/// until we find the workspace `Cargo.toml`. The example
/// `examples/greeter_wasm` lives directly under the workspace root.
fn workspace_root() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // `gearx` is at <root>/crates/gearx, so go up two.
    p.pop();
    p.pop();
    p
}

fn wasm32_target_installed() -> bool {
    Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("wasm32-unknown-unknown"))
        .unwrap_or(false)
}

#[tokio::test]
#[ignore = "requires wasm32-unknown-unknown target; run with --ignored"]
async fn sdk_init_build_install_scan() {
    if !wasm32_target_installed() {
        eprintln!("skipping: `rustup target add wasm32-unknown-unknown` first");
        return;
    }

    let root = workspace_root();
    let example_dir = root.join("examples").join("greeter_wasm");
    let example_manifest = example_dir.join("manifest.toml");
    assert!(
        example_manifest.exists(),
        "example manifest not found at {}",
        example_manifest.display(),
    );

    // 1. Build the example as a cdylib for wasm32.
    let build_status = Command::new("cargo")
        .current_dir(&example_dir)
        .args(["build", "--target", "wasm32-unknown-unknown"])
        .status()
        .expect("spawn cargo build");
    assert!(build_status.success(), "cargo build (wasm32) failed");

    // 2. Locate the compiled .wasm.
    let target_dir = example_dir.join("target");
    let profile_dir = target_dir.join("wasm32-unknown-unknown").join("debug");
    let wasm_in: PathBuf = std::fs::read_dir(&profile_dir)
        .expect("read profile dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().map(|x| x == "wasm").unwrap_or(false))
        .unwrap_or_else(|| panic!("no .wasm in {}", profile_dir.display()));

    // 3. Inject the manifest.
    let manifest =
        gearx_sdk::manifest::parse_manifest_toml(&example_manifest).expect("parse manifest.toml");
    let tmp = TempDir::new().expect("tempdir");
    let injected = tmp.path().join("greeter_wasm.injected.wasm");
    gearx_sdk::builder::inject_manifest(&wasm_in, &injected, &manifest).expect("inject_manifest");

    let registry_path = tmp.path().join("registry");

    // 4. Drive the CLI's `install` subcommand. `gearx-sdk-cli` lives
    //    in a separate crate and is therefore not directly linkable
    //    as a dev-dep (Cargo requires a lib target for dev-deps).
    //    We invoke it via `cargo run -p gearx-sdk-cli`, which Cargo
    //    builds on demand before exec'ing it.
    let cli_status = Command::new("cargo")
        .current_dir(&root)
        .args([
            "run",
            "--quiet",
            "-p",
            "gearx-sdk-cli",
            "--",
            "install",
            injected.to_str().unwrap(),
            "--registry",
            registry_path.to_str().unwrap(),
        ])
        .status()
        .expect("spawn `cargo run gearx-sdk-cli install`");
    assert!(cli_status.success(), "gearx-sdk install failed");

    // 5. Run the engine's WASM module loader.
    let engine = Engine::default();
    let registry_arc = Arc::new(tokio::sync::Mutex::new(ModuleRegistry::new()));
    let mut loader = WasmModuleLoader::new(registry_path.clone(), registry_arc.clone(), engine);
    let mut tools = ToolRegistry::default();
    let mut backends = BackendRegistry::default();
    let memory = MemoryStore::default();
    let mut prompt = PromptRegistry::default();
    let span = tracing::Span::none();
    let mut env = HostEnv::new(&mut tools, &mut backends, &memory, &mut prompt, &span);
    let installed = loader.scan(&mut env).await.expect("scan");
    assert_eq!(installed, 1, "expected 1 module installed, got {installed}");

    // 6. Verify the `greet` tool is registered and actually invokes
    //    through the real `WasmToolAdapter::invoke_json` bridge.
    let greet = tools.get("greet").expect("tool `greet` not registered");
    assert_eq!(greet.name(), "greet");
    let result = greet
        .invoke_json(serde_json::json!({ "name": "world" }))
        .expect("Plan 7.5: real invoke_json should succeed");
    assert_eq!(result, serde_json::json!({ "message": "hello, world" }));
}
