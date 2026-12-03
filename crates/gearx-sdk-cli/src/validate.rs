use clap::Args;

use std::path::PathBuf;

use crate::error::CliError;

#[derive(Args, Debug)]
pub struct CmdArgs {
    pub wasm: PathBuf,
}

pub fn run(args: CmdArgs) -> Result<(), CliError> {
    let manifest = gearx_sdk::read_manifest_from_wasm(&args.wasm)
        .map_err(|e| CliError::Other(e.to_string()))?;
    println!("id:           {}", manifest.id);
    println!("version:      {}", manifest.version);
    println!("description:  {}", manifest.description);
    println!("permissions:  {:?}", manifest.permissions);
    println!("tools:        {}", manifest.tools.len());
    for t in &manifest.tools {
        println!("  - {}: {}", t.name, t.description);
    }
    println!("depends_on:   {}", manifest.depends_on.len());
    for d in &manifest.depends_on {
        println!("  - {} {}", d.id, d.range);
    }

    let exports =
        gearx_sdk::list_exports(&args.wasm).map_err(|e| CliError::Other(e.to_string()))?;
    for t in &manifest.tools {
        let want = format!("gearx_tool_{}", t.name);
        if !exports.contains(&want) {
            return Err(CliError::Other(format!(
                "tool `{}` declared in manifest but no `{}` export found",
                t.name, want
            )));
        }
    }
    println!("ok ({} tools validated)", manifest.tools.len());
    Ok(())
}
