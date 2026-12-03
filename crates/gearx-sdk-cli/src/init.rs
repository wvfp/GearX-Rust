use clap::Args;

use std::path::PathBuf;

use crate::error::CliError;

#[derive(Args, Debug)]
pub struct CmdArgs {
    /// Module id in `vendor/name` form.
    pub name: String,
    /// Target directory (default: `./<name>`).
    #[arg(long)]
    pub target: Option<PathBuf>,
}

pub fn run(args: CmdArgs) -> Result<(), CliError> {
    let (_vendor, name) = args.name.split_once('/').ok_or_else(|| {
        CliError::Other(format!(
            "module id must be 'vendor/name', got '{}'",
            args.name
        ))
    })?;
    let dir = args.target.unwrap_or_else(|| PathBuf::from(name));
    if dir.exists() {
        return Err(CliError::Other(format!("{} already exists", dir.display())));
    }
    std::fs::create_dir_all(&dir)?;
    std::fs::create_dir_all(dir.join("src"))?;

    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]
path = "src/lib.rs"

[dependencies]
gearx-sdk = {{ path = "../../crates/gearx-sdk" }}
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"

[workspace]
"#
        ),
    )?;

    std::fs::write(
        dir.join("build.rs"),
        r#"// Manifest injection happens in `gearx-sdk build` (post-cargo-build),
// not here: build.rs runs *before* the cdylib is compiled, so the
// target .wasm file does not yet exist when this script runs.
fn main() {
    // Re-run if manifest.toml changes (informational; the actual inject
    // is performed by `gearx-sdk build` after `cargo build` finishes).
    println!("cargo:rerun-if-changed=manifest.toml");
}
"#,
    )?;

    std::fs::write(
        dir.join("manifest.toml"),
        format!(
            r#"id = "{vendor}/{name}"
version = "0.1.0"
description = "A {name} module"

permissions = ["WorldRead"]

[[tools]]
name = "{name}"
description = "TODO"
"#,
            vendor = args.name.split_once('/').unwrap().0
        ),
    )?;

    std::fs::write(
        dir.join("src/lib.rs"),
        format!(
            r#"use gearx_sdk::tool;
use serde::{{Deserialize, Serialize}};

#[derive(Deserialize)]
struct Args {{ text: String }}

#[derive(Serialize)]
struct Out {{ text: String }}

#[tool]
fn {name}(args: Args) -> Out {{
    gearx_sdk::host::log::info("called {name}");
    Out {{ text: args.text }}
}}
"#
        ),
    )?;

    std::fs::write(dir.join(".gitignore"), "target/\n")?;
    std::fs::write(
        dir.join("README.md"),
        format!(
            "# {name}\n\nA gearx WASM module. Run `gearx-sdk build` then `gearx-sdk install`.\n"
        ),
    )?;
    println!("scaffolded at {}", dir.display());
    Ok(())
}
