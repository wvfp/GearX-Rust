use serde::Deserialize;
use smallvec::SmallVec;
use std::path::Path;

use crate::{Dep, ModuleId, Permission, SemVer, SemVerReq, ToolSpec, WasmModuleManifest};

#[derive(Debug, thiserror::Error)]
pub enum BuildManifestError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("manifest.toml parse: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("id: {0}")]
    Id(String),
    #[error("version: {0}")]
    Version(String),
    #[error("dependency '{dep}': {msg}")]
    Dep { dep: String, msg: String },
    #[error("no tools declared")]
    NoTools,
    #[error("empty permissions")]
    NoPermissions,
}

pub struct ManifestBuilder {
    inner: WasmModuleManifest,
}

impl ManifestBuilder {
    pub fn new(id: impl AsRef<str>, version: impl AsRef<str>) -> Result<Self, BuildManifestError> {
        let id = ModuleId::new(id.as_ref()).map_err(|e| BuildManifestError::Id(e.to_string()))?;
        let version = SemVer::parse(version.as_ref())
            .map_err(|e| BuildManifestError::Version(e.to_string()))?;
        Ok(Self {
            inner: WasmModuleManifest {
                id,
                version,
                description: String::new(),
                permissions: SmallVec::new(),
                depends_on: SmallVec::new(),
                tools: SmallVec::new(),
            },
        })
    }
    pub fn description(mut self, t: impl Into<String>) -> Self {
        self.inner.description = t.into();
        self
    }
    pub fn permission(mut self, p: Permission) -> Self {
        self.inner.permissions.push(p);
        self
    }
    pub fn tool(mut self, spec: ToolSpec) -> Self {
        self.inner.tools.push(spec);
        self
    }
    pub fn depends_on(mut self, dep: Dep) -> Self {
        self.inner.depends_on.push(dep);
        self
    }
    pub fn build(self) -> Result<WasmModuleManifest, BuildManifestError> {
        if self.inner.tools.is_empty() {
            return Err(BuildManifestError::NoTools);
        }
        if self.inner.permissions.is_empty() {
            return Err(BuildManifestError::NoPermissions);
        }
        Ok(self.inner)
    }
}

#[derive(Debug, Deserialize)]
struct ManifestFile {
    id: String,
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    tools: Vec<ToolFile>,
    #[serde(default)]
    depends_on: Vec<DepFile>,
}

#[derive(Debug, Deserialize)]
struct ToolFile {
    name: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Deserialize)]
struct DepFile {
    id: String,
    #[serde(default = "star_range")]
    range: String,
}

fn star_range() -> String {
    "*".into()
}

pub fn parse_manifest_toml(path: &Path) -> Result<WasmModuleManifest, BuildManifestError> {
    let text = std::fs::read_to_string(path)?;
    let file: ManifestFile = toml::from_str(&text)?;
    let mut b = ManifestBuilder::new(&file.id, &file.version)?.description(file.description);
    for perm in file.permissions {
        let p: Permission = serde_json::from_str(&format!("\"{perm}\""))
            .map_err(|e| BuildManifestError::Version(e.to_string()))?;
        b = b.permission(p);
    }
    for t in file.tools {
        b = b.tool(ToolSpec {
            name: t.name,
            description: t.description,
            schema: serde_json::json!({}),
        });
    }
    for d in file.depends_on {
        let id = ModuleId::new(&d.id).map_err(|e| BuildManifestError::Dep {
            dep: d.id.clone(),
            msg: e.to_string(),
        })?;
        let range = SemVerReq::parse(&d.range).map_err(|e| BuildManifestError::Dep {
            dep: d.id,
            msg: e.to_string(),
        })?;
        b = b.depends_on(Dep { id, range });
    }
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_builds() {
        let m = ManifestBuilder::new("acme/echo", "0.1.0")
            .unwrap()
            .description("echoes")
            .permission(Permission::WorldRead)
            .tool(ToolSpec {
                name: "echo".into(),
                description: "echo".into(),
                schema: serde_json::json!({}),
            })
            .build()
            .unwrap();
        assert_eq!(m.id.as_str(), "acme/echo");
        assert_eq!(m.tools.len(), 1);
    }

    #[test]
    fn builder_rejects_no_tools() {
        assert!(ManifestBuilder::new("acme/echo", "0.1.0")
            .unwrap()
            .permission(Permission::WorldRead)
            .build()
            .is_err());
    }

    #[test]
    fn parse_toml() {
        let dir = std::env::temp_dir();
        let p = dir.join("gearx-sdk-test-manifest.toml");
        std::fs::write(
            &p,
            r#"
id = "acme/echo"
version = "0.1.0"
description = "echoes"
permissions = ["WorldRead"]
[[tools]]
name = "echo"
description = "echoes text"
[[depends_on]]
id = "vendor/log"
range = ">=0.1, <0.3"
"#,
        )
        .unwrap();
        let m = parse_manifest_toml(&p).unwrap();
        assert_eq!(m.tools[0].name, "echo");
        assert_eq!(m.depends_on[0].id.as_str(), "vendor/log");
        assert_eq!(m.depends_on[0].range.to_string(), ">=0.1, <0.3");
    }
}
