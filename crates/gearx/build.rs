use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_AGENT_GRPC");
    println!("cargo:rerun-if-changed=proto/gearx-host.proto");

    // The `agent-grpc` feature must be on to actually compile the
    // generated proto code. When it's off, build.rs is a no-op and
    // the grpc module is `#[cfg(feature = "agent-grpc")]` gated.
    if env::var_os("CARGO_FEATURE_AGENT_GRPC").is_none() {
        return;
    }

    let config = tonic_prost_build::configure()
        .build_server(true)
        .build_client(true)
        .disable_comments(["."])
        .bytes(".");

    if let Err(e) = config
        .compile_protos(&["proto/gearx-host.proto"], &["proto"])
    {
        panic!("failed to compile gearx-host.proto: {e}");
    }
}
