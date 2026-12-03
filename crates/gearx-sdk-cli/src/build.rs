use clap::Args;

use std::path::PathBuf;
use std::process::Command;

use crate::error::CliError;

#[derive(Args, Debug)]
pub struct CmdArgs {
    /// Build in release mode.
    #[arg(long)]
    pub release: bool,
    /// Path to the module's manifest.toml (default: ./manifest.toml).
    #[arg(long, default_value = "manifest.toml")]
    pub manifest: PathBuf,
}

pub fn run(args: CmdArgs) -> Result<(), CliError> {
    // 1. Run `cargo build --target wasm32-unknown-unknown` from the cwd.
    let profile = if args.release { "release" } else { "debug" };
    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("--target")
        .arg("wasm32-unknown-unknown");
    if args.release {
        cmd.arg("--release");
    }
    let status = cmd.status().map_err(|e| CliError::Other(e.to_string()))?;
    if !status.success() {
        return Err(CliError::Other(format!("cargo build failed: {status}")));
    }

    // 2. Read the manifest.
    let manifest = gearx_sdk::manifest::parse_manifest_toml(&args.manifest)
        .map_err(|e| CliError::Other(format!("parse manifest.toml: {e}")))?;

    // 3. Locate the compiled .wasm.
    //    Layout: <target_dir>/wasm32-unknown-unknown/<profile>/<pkg>.wasm
    //    We don't know the package name without `cargo metadata`, so we
    //    just glob the profile dir for any `*.wasm` and inject the first
    //    one. (Single-cdylib modules have exactly one .wasm file.)
    let target_dir: PathBuf = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"));
    let profile_dir = target_dir.join("wasm32-unknown-unknown").join(profile);
    if !profile_dir.is_dir() {
        return Err(CliError::Other(format!(
            "wasm target dir not found: {}. Did you forget `rustup target add wasm32-unknown-unknown`?",
            profile_dir.display()
        )));
    }
    let wasm_in = std::fs::read_dir(&profile_dir)
        .map_err(|e| CliError::Other(e.to_string()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().map(|x| x == "wasm").unwrap_or(false))
        .ok_or_else(|| {
            CliError::Other(format!(
                "no .wasm in {}. cdylib build may have failed silently.",
                profile_dir.display()
            ))
        })?;

    // 4. Inject the manifest and write alongside as `<name>.injected.wasm`.
    let stem = wasm_in
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module");
    let wasm_out = wasm_in.with_file_name(format!("{stem}.injected.wasm"));
    gearx_sdk::builder::inject_manifest(&wasm_in, &wasm_out, &manifest)
        .map_err(|e| CliError::Other(format!("inject: {e}")))?;

    println!("ok: {}", wasm_out.display());
    Ok(())
}
