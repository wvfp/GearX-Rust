use gearx_sdk::tool;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Args { name: String }

#[derive(Serialize)]
struct Out { message: String }

#[tool]
fn greet(args: Args) -> Out {
    gearx_sdk::host::log::info(&format!("greeter called for {}", args.name));
    Out { message: format!("hello, {}", args.name) }
}
