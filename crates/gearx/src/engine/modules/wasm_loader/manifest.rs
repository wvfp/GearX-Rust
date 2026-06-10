//! WasmModuleManifest + CBOR codec + custom-section parser.
//!
//! Each `.wasm` file carries a `gearx.manifest` custom section whose body
//! is a CBOR-encoded `WasmModuleManifest`. The host reads it during
//! `instantiate`, before linking imports, so that the import set is
//! decided before wasmtime resolves them.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use thiserror::Error;

use crate::engine::kernel::module::{Dep, ModuleId, Permission, SemVer, ToolSpec};

/// Name of the wasm custom section that carries the manifest.
pub const MANIFEST_SECTION_NAME: &str = "gearx.manifest";

/// Runtime metadata embedded in a wasm's `gearx.manifest` custom section.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    #[serde(default)]
    pub permissions: SmallVec<[Permission; 4]>,
    /// Dependencies on other modules. Each `Dep` carries a `SemVerReq`
    /// (default = `*`/any) that the engine checks at install time.
    #[serde(rename = "depends_on", default)]
    pub depends_on: SmallVec<[Dep; 4]>,
    #[serde(default)]
    pub tools: SmallVec<[ToolSpec; 4]>,
}

impl WasmModuleManifest {
    /// Encode to canonical CBOR.
    pub fn to_cbor(&self) -> Result<Vec<u8>, WasmLoadError> {
        let mut out = Vec::new();
        ciborium::into_writer(self, &mut out)
            .map_err(|e| WasmLoadError::BadManifest(format!("encode: {e}")))?;
        Ok(out)
    }

    /// Decode from CBOR bytes.
    pub fn from_cbor(bytes: &[u8]) -> Result<Self, WasmLoadError> {
        ciborium::from_reader(bytes)
            .map_err(|e| WasmLoadError::BadManifest(format!("decode: {e}")))
    }
}

#[derive(Debug, Error)]
pub enum WasmLoadError {
    #[error("read failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest custom section missing or malformed: {0}")]
    BadManifest(String),
    #[error("unknown module id '{0}' (must be 'vendor/name')")]
    BadId(String),
    #[error("unsupported permission: {0:?}")]
    UnsupportedPermission(Permission),
    #[error("missing dependency: module '{0}' requires '{1}'")]
    MissingDependency(ModuleId, ModuleId),
    #[error("permission denied: manifest declares {0:?} but module is gated against it")]
    PermissionDenied(Permission),
    #[error("tool '{0}' declared in manifest but not exported by the component")]
    MissingToolExport(String),
    #[error("component instantiation failed: {0}")]
    Instantiate(String),
    #[error("tool '{0}' returned an error: {1}")]
    ToolFailed(String, String),
    #[error("wasm-encoder / wasmtime error: {0}")]
    Wasm(String),
    #[error("watch error: {0}")]
    Watch(String),
}

impl From<wasmtime::Error> for WasmLoadError {
    fn from(e: wasmtime::Error) -> Self {
        WasmLoadError::Wasm(e.to_string())
    }
}

/// Encode the *body* of a wasm custom section: `<name_len:leb128> <name>
/// <body_len:leb128> <body>`. The wasm-level section id (0x00) and size
/// prefix are added by the caller when concatenating into a wasm file.
pub fn encode_custom_section(name: &str, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write_leb128(&mut out, name.len() as u64);
    out.extend_from_slice(name.as_bytes());
    write_leb128(&mut out, body.len() as u64);
    out.extend_from_slice(body);
    out
}

/// Wrap a custom-section body with the wasm-level prefix
/// `<0x00> <size:leb128>` so it can be appended to a wasm binary.
pub fn wrap_custom_section(name: &str, body: &[u8]) -> Vec<u8> {
    let mut section = encode_custom_section(name, body);
    let mut out = Vec::with_capacity(section.len() + 5);
    out.push(0x00);
    write_leb128(&mut out, section.len() as u64);
    out.append(&mut section);
    out
}

/// Parse a custom section body. `bytes` is the section body — the
/// wasm-level `<id:1> <size:leb128>` prefix must already have been
/// consumed by the caller. Returns `(name, body, rest)`.
pub fn parse_custom_section_body(bytes: &[u8]) -> Result<(&str, Vec<u8>, &[u8]), WasmLoadError> {
    let mut p = 0;
    let (name_len, n) = read_leb128(&bytes[p..])
        .ok_or_else(|| WasmLoadError::BadManifest("bad name len".into()))?;
    p += n;
    if bytes.len() < p + name_len as usize {
        return Err(WasmLoadError::BadManifest("truncated name".into()));
    }
    let name_bytes = &bytes[p..p + name_len as usize];
    let name = std::str::from_utf8(name_bytes)
        .map_err(|e| WasmLoadError::BadManifest(format!("name utf8: {e}")))?;
    p += name_len as usize;
    let (body_len, n) = read_leb128(&bytes[p..])
        .ok_or_else(|| WasmLoadError::BadManifest("bad body len".into()))?;
    p += n;
    if bytes.len() < p + body_len as usize {
        return Err(WasmLoadError::BadManifest("truncated body".into()));
    }
    let body = bytes[p..p + body_len as usize].to_vec();
    p += body_len as usize;
    Ok((name, body, &bytes[p..]))
}

/// Walk wasm bytes and find the `gearx.manifest` custom section.
/// Returns `Ok(None)` if no such section exists.
pub fn find_manifest_section(wasm: &[u8]) -> Result<Option<WasmModuleManifest>, WasmLoadError> {
    // wasm binary format: <magic:4> <version:4> <sections...>
    //   magic  = 0x00 0x61 0x73 0x6D  ("\0asm")
    //   version= 0x01 0x00 0x00 0x00
    const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6D];
    if wasm.len() < 8 {
        return Err(WasmLoadError::BadManifest("too short for header".into()));
    }
    if wasm[..4] != WASM_MAGIC {
        return Err(WasmLoadError::BadManifest("not a wasm (bad magic)".into()));
    }
    let mut p = 8;
    while p < wasm.len() {
        let section_id = wasm[p];
        p += 1;
        let (size, n) = read_leb128(&wasm[p..])
            .ok_or_else(|| WasmLoadError::BadManifest("bad section size".into()))?;
        p += n;
        if wasm.len() < p + size as usize {
            return Err(WasmLoadError::BadManifest("truncated section".into()));
        }
        let body = &wasm[p..p + size as usize];
        p += size as usize;
        if section_id == 0 {
            if let Ok((name, section_body, _)) = parse_custom_section_body(body) {
                if name == MANIFEST_SECTION_NAME {
                    return Ok(Some(WasmModuleManifest::from_cbor(&section_body)?));
                }
            }
        }
    }
    Ok(None)
}

fn write_leb128(out: &mut Vec<u8>, mut v: u64) {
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
}

fn read_leb128(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut result: u64 = 0;
    let mut shift = 0;
    for (i, &b) in bytes.iter().enumerate() {
        result |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 {
            return Some((result, i + 1));
        }
        shift += 7;
        if shift > 64 {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::kernel::module::ModuleId_const;
    use smallvec::smallvec;

    fn fixture_manifest() -> WasmModuleManifest {
        WasmModuleManifest {
            id: ModuleId_const("acme/echo-tool"),
            version: "0.1.0".parse().unwrap(),
            permissions: smallvec![Permission::WorldRead],
            depends_on: smallvec![],
            tools: smallvec![ToolSpec {
                name: "echo".into(),
                description: "echo back".into(),
                schema: serde_json::json!({"type": "object"}),
            }],
        }
    }

    #[test]
    fn cbor_round_trip() {
        let m = fixture_manifest();
        let bytes = m.to_cbor().unwrap();
        let back = WasmModuleManifest::from_cbor(&bytes).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn custom_section_round_trip() {
        let m = fixture_manifest();
        let bytes = m.to_cbor().unwrap();
        // The wasm-level wrapped form (id=0 + size + body) should round-trip
        // through find_manifest_section.
        let wrapped = wrap_custom_section(MANIFEST_SECTION_NAME, &bytes);
        let mut wasm = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00];
        wasm.extend_from_slice(&wrapped);
        let parsed = find_manifest_section(&wasm).unwrap().unwrap();
        assert_eq!(parsed, m);
    }

    #[test]
    fn missing_section_returns_none() {
        // A valid wasm header followed by a single empty type section
        // (id=1, size=0). No `gearx.manifest` custom section present.
        let bytes = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00];
        let r = find_manifest_section(&bytes);
        assert!(matches!(r, Ok(None)));
    }
}
