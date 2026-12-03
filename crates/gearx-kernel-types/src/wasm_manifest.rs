use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::path::Path;

use crate::module_id::ModuleId;
use crate::permission::Permission;
use crate::semver::{SemVer, SemVerReq};

pub const MANIFEST_SECTION_NAME: &str = "gearx.manifest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Dep {
    pub id: ModuleId,
    #[serde(default)]
    pub range: SemVerReq,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_schema")]
    pub schema: serde_json::Value,
}

fn default_schema() -> serde_json::Value {
    serde_json::json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmModuleManifest {
    pub id: ModuleId,
    pub version: SemVer,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub permissions: SmallVec<Permission, 4>,
    #[serde(rename = "depends_on", default)]
    pub depends_on: SmallVec<Dep, 4>,
    #[serde(default)]
    pub tools: SmallVec<ToolSpec, 4>,
}

#[derive(Debug, thiserror::Error)]
pub enum WasmLoadError {
    #[error("read failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest custom section missing or malformed: {0}")]
    BadManifest(String),
}

impl WasmModuleManifest {
    pub fn to_cbor(&self) -> Result<Vec<u8>, WasmLoadError> {
        let mut out = Vec::new();
        ciborium::into_writer(self, &mut out)
            .map_err(|e| WasmLoadError::BadManifest(e.to_string()))?;
        Ok(out)
    }

    pub fn from_cbor(bytes: &[u8]) -> Result<Self, WasmLoadError> {
        ciborium::from_reader(bytes).map_err(|e| WasmLoadError::BadManifest(e.to_string()))
    }

    /// Read a .wasm file and decode its `gearx.manifest` custom section.
    pub fn from_file(path: &Path) -> Result<Self, WasmLoadError> {
        let bytes = std::fs::read(path)?;
        let section = find_manifest_section(&bytes)?.ok_or_else(|| {
            WasmLoadError::BadManifest("missing gearx.manifest custom section".into())
        })?;
        Self::from_cbor(&section)
    }

    /// Return the names of function exports in a .wasm file.
    pub fn list_exports(bytes: &[u8]) -> Result<Vec<String>, WasmLoadError> {
        const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6D];
        if bytes.len() < 8 || bytes[..4] != WASM_MAGIC {
            return Err(WasmLoadError::BadManifest("not a wasm".into()));
        }
        let mut p = 8;
        let mut out = Vec::new();
        while p < bytes.len() {
            let section_id = bytes[p];
            p += 1;
            let (size, n) = read_leb128(&bytes[p..])
                .ok_or_else(|| WasmLoadError::BadManifest("bad section size".into()))?;
            p += n;
            if bytes.len() < p + size as usize {
                return Err(WasmLoadError::BadManifest("truncated section".into()));
            }
            let body = &bytes[p..p + size as usize];
            p += size as usize;
            if section_id == 7 {
                // export section
                let (mut q, mut exports) = (0usize, Vec::new());
                let (count, n) = read_leb128(&body[q..])
                    .ok_or_else(|| WasmLoadError::BadManifest("bad export count".into()))?;
                q += n;
                for _ in 0..count {
                    let (name_len, n) = read_leb128(&body[q..])
                        .ok_or_else(|| WasmLoadError::BadManifest("bad name len".into()))?;
                    q += n;
                    let name = std::str::from_utf8(&body[q..q + name_len as usize])
                        .map_err(|e| WasmLoadError::BadManifest(format!("export name: {e}")))?
                        .to_string();
                    q += name_len as usize;
                    if body.len() < q + 2 {
                        return Err(WasmLoadError::BadManifest("truncated export".into()));
                    }
                    let kind = body[q];
                    q += 2; // kind + index
                    if kind == 0 {
                        // function
                        exports.push(name);
                    }
                }
                out.extend(exports);
            }
        }
        Ok(out)
    }
}

/// Walk a .wasm file's bytes and return the (first) `gearx.manifest`
/// custom section body, or `None`.
fn find_manifest_section(wasm: &[u8]) -> Result<Option<Vec<u8>>, WasmLoadError> {
    const WASM_MAGIC: [u8; 4] = [0x00, 0x61, 0x73, 0x6D];
    if wasm.len() < 8 {
        return Err(WasmLoadError::BadManifest("too short".into()));
    }
    if wasm[..4] != WASM_MAGIC {
        return Err(WasmLoadError::BadManifest("bad magic".into()));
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
            // Parse custom section: <name_len:leb128> <name> <body_len:leb128> <body>
            let (name_len, n) = read_leb128(body)
                .ok_or_else(|| WasmLoadError::BadManifest("bad name len".into()))?;
            let mut q = n;
            if body.len() < q + name_len as usize {
                return Err(WasmLoadError::BadManifest("truncated name".into()));
            }
            let name = std::str::from_utf8(&body[q..q + name_len as usize])
                .map_err(|e| WasmLoadError::BadManifest(format!("name utf8: {e}")))?;
            q += name_len as usize;
            let (body_len, n) = read_leb128(&body[q..])
                .ok_or_else(|| WasmLoadError::BadManifest("bad body len".into()))?;
            q += n;
            if name == MANIFEST_SECTION_NAME {
                let end = q + body_len as usize;
                if body.len() < end {
                    return Err(WasmLoadError::BadManifest(format!(
                        "truncated manifest body: body={}, need {}",
                        body.len(),
                        end
                    )));
                }
                return Ok(Some(body[q..end].to_vec()));
            }
        }
    }
    Ok(None)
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

    #[test]
    fn cbor_roundtrip() {
        let m = WasmModuleManifest {
            id: "acme/echo".parse().unwrap(),
            version: SemVer::parse("0.1.0").unwrap(),
            description: "echoes".into(),
            permissions: smallvec::smallvec![Permission::WorldRead],
            depends_on: smallvec::smallvec![Dep {
                id: "vendor/log".parse().unwrap(),
                range: SemVerReq::parse(">=0.1, <0.3").unwrap()
            }],
            tools: smallvec::smallvec![ToolSpec {
                name: "echo".into(),
                description: "".into(),
                schema: serde_json::json!({})
            }],
        };
        let bytes = m.to_cbor().unwrap();
        let back = WasmModuleManifest::from_cbor(&bytes).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn default_dep_range_is_any() {
        let json = serde_json::json!({
            "id": "acme/echo", "version": "0.1.0",
            "depends_on": [{ "id": "vendor/log" }],
        });
        let m: WasmModuleManifest = serde_json::from_value(json).unwrap();
        assert_eq!(m.depends_on[0].range, SemVerReq::any());
    }

    #[test]
    fn list_exports_on_minimal_wasm_is_empty() {
        let bytes = b"\x00asm\x01\x00\x00\x00";
        let exports = WasmModuleManifest::list_exports(bytes).unwrap();
        assert!(exports.is_empty());
    }
}
