//! gearx-sdk — tooling for authoring gearx WASM modules.

mod error;
mod init;
mod build;
mod validate;
mod install;

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(version, about = "Author gearx WASM modules")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    Init(init::CmdArgs),
    Build(build::CmdArgs),
    Validate(validate::CmdArgs),
    Install(install::CmdArgs),
}

fn main() {
    let cli = Cli::parse();
    let r = match cli.command {
        Command::Init(a) => init::run(a),
        Command::Build(a) => build::run(a),
        Command::Validate(a) => validate::run(a),
        Command::Install(a) => install::run(a),
    };
    if let Err(e) = r { eprintln!("error: {e}"); std::process::exit(1); }
}
