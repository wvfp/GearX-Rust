use clap::Args;
use std::path::PathBuf;

use crate::error::CliError;

#[derive(Args, Debug)]
pub struct CmdArgs {
    /// Path to the .injected.wasm file produced by `gearx-sdk build`.
    pub wasm: PathBuf,
    /// Destination registry directory. Modules are installed to
    /// `<registry>/<vendor>.<name>/<version>/module.wasm` so the
    /// layout matches `WasmModuleLoader::scan`.
    #[arg(long, default_value = "registry")]
    pub registry: PathBuf,
}

pub fn run(args: CmdArgs) -> Result<(), CliError> {
    let manifest = gearx_sdk::read_manifest_from_wasm(&args.wasm)
        .map_err(|e| CliError::Other(e.to_string()))?;
    // `WasmModuleLoader::scan` uses `id.as_str().replace('/', ".")`
    // for the directory name — mirror that exactly.
    let id_dir_name = manifest.id.as_str().replace('/', ".");
    let dest_dir = args
        .registry
        .join(&id_dir_name)
        .join(manifest.version.to_string());
    std::fs::create_dir_all(&dest_dir)?;
    let dest = dest_dir.join("module.wasm");
    std::fs::copy(&args.wasm, &dest)?;
    println!("installed: {}", dest.display());
    Ok(())
}
