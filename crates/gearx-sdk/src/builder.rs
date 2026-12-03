//! Post-build helper: append the `gearx.manifest` custom section to a
//! compiled .wasm file. Called by a module's `build.rs`.

use std::path::PathBuf;

use gearx_kernel_types::{WasmLoadError, WasmModuleManifest, MANIFEST_SECTION_NAME};

#[derive(Debug, thiserror::Error)]
pub enum InjectError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest: {0}")]
    Manifest(String),
    #[error("wasm: {0}")]
    Wasm(String),
}

pub fn inject_manifest(
    wasm_in: &std::path::Path,
    wasm_out: &std::path::Path,
    manifest: &WasmModuleManifest,
) -> Result<(), InjectError> {
    let bytes = std::fs::read(wasm_in)?;
    if bytes.len() < 4 || &bytes[..4] != b"\x00asm" {
        return Err(InjectError::Wasm(format!(
            "{} is not a wasm",
            wasm_in.display()
        )));
    }
    let cbor = manifest
        .to_cbor()
        .map_err(|e| InjectError::Wasm(e.to_string()))?;
    // Encode the section body: <name_len:leb128> <name> <body_len:leb128> <body>
    let mut body = Vec::with_capacity(cbor.len() + 32);
    let name_bytes = MANIFEST_SECTION_NAME.as_bytes();
    let name_len_leb = leb128::encode(name_bytes.len() as u64);
    let body_len_leb = leb128::encode(cbor.len() as u64);
    body.extend_from_slice(&name_len_leb);
    body.extend_from_slice(name_bytes);
    body.extend_from_slice(&body_len_leb);
    body.extend_from_slice(&cbor);

    // Wrap with wasm-level prefix: <0x00> <size:leb128>
    let size_leb = leb128::encode(body.len() as u64);
    let mut out = bytes;
    out.push(0x00);
    out.extend_from_slice(&size_leb);
    out.extend_from_slice(&body);
    std::fs::write(wasm_out, out)?;
    Ok(())
}

mod leb128 {
    pub fn encode(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (v & 0x7F) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                break;
            } else {
                out.push(b | 0x80);
            }
        }
        out
    }
}

pub fn inject_via_build_script() -> Result<PathBuf, InjectError> {
    let manifest_dir: PathBuf = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let package_name = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "module".into());
    let toml_path = manifest_dir.join("manifest.toml");
    let manifest = crate::manifest::parse_manifest_toml(&toml_path)
        .map_err(|e| InjectError::Manifest(e.to_string()))?;
    let target_dir: PathBuf = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("target"));
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let wasm_in = target_dir
        .join("wasm32-unknown-unknown")
        .join(&profile)
        .join(format!("{}.wasm", package_name.replace('-', "_")));
    if !wasm_in.exists() {
        return Err(InjectError::Wasm(format!(
            "compiled .wasm not found at {}",
            wasm_in.display()
        )));
    }
    let wasm_out =
        wasm_in.with_file_name(format!("{}.injected.wasm", package_name.replace('-', "_")));
    inject_manifest(&wasm_in, &wasm_out, &manifest)?;
    Ok(wasm_out)
}

pub fn read_manifest_from_wasm(
    path: &std::path::Path,
) -> Result<WasmModuleManifest, WasmLoadError> {
    WasmModuleManifest::from_file(path)
}

pub fn list_exports(path: &std::path::Path) -> Result<Vec<String>, WasmLoadError> {
    let bytes = std::fs::read(path)?;
    WasmModuleManifest::list_exports(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Permission, ToolSpec};
    use smallvec::smallvec;

    #[test]
    fn inject_and_read_back() {
        let dir = std::env::temp_dir();
        let in_path = dir.join("gearx-sdk-in.wasm");
        let out_path = dir.join("gearx-sdk-out.wasm");
        std::fs::write(&in_path, b"\x00asm\x01\x00\x00\x00").unwrap();
        let manifest = WasmModuleManifest {
            id: "acme/echo".parse().unwrap(),
            version: semver::Version::new(0, 1, 0),
            description: "test".into(),
            permissions: smallvec![Permission::WorldRead],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec {
                name: "echo".into(),
                description: "".into(),
                schema: serde_json::json!({})
            }],
        };
        inject_manifest(&in_path, &out_path, &manifest).unwrap();
        let back = read_manifest_from_wasm(&out_path).unwrap();
        assert_eq!(back.id, manifest.id);
    }
}
