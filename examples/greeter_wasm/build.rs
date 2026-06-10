// Manifest injection happens in `gearx-sdk build` (post-cargo-build),
// not here: build.rs runs *before* the cdylib is compiled, so the
// target .wasm file does not yet exist when this script runs.
fn main() {
    // Re-run if manifest.toml changes (informational; the actual inject
    // is performed by `gearx-sdk build` after `cargo build` finishes).
    println!("cargo:rerun-if-changed=manifest.toml");
}
