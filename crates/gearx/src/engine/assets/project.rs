//! Project layout: `project.gearx` (RON) + conventional `assets/` and
//! `scenes/` directories.
//!
//! The editor discovers the nearest `project.gearx` from the current
//! directory upwards; without one it falls back to the legacy `assets/`
//! root.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Contents of `project.gearx`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub name: String,
    /// Asset directory, relative to the project root unless absolute.
    pub assets: PathBuf,
    /// Scene directory, relative to the project root unless absolute.
    pub scenes: PathBuf,
    /// Optional scene loaded when `--play` has no explicit path.
    pub start_scene: Option<PathBuf>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: "gearx-project".into(),
            assets: PathBuf::from("assets"),
            scenes: PathBuf::from("scenes"),
            start_scene: None,
        }
    }
}

impl ProjectConfig {
    pub const FILE_NAME: &str = "project.gearx";

    /// Write `project.gearx` under `root`.
    pub fn save(&self, root: &Path) -> Result<()> {
        std::fs::create_dir_all(root).with_context(|| format!("create dir {}", root.display()))?;
        let path = root.join(Self::FILE_NAME);
        let ron = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| anyhow::anyhow!("encode {}: {e}", path.display()))?;
        std::fs::write(&path, ron).with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }

    /// Read `project.gearx` from `root`.
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join(Self::FILE_NAME);
        let raw =
            std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        ron::from_str(&raw).with_context(|| format!("parse {}", path.display()))
    }

    /// Walk `start` and its ancestors looking for a project root.
    /// Returns `(root, config)`.
    pub fn discover(start: &Path) -> Option<(PathBuf, Self)> {
        let mut dir = if start.is_dir() {
            start.to_path_buf()
        } else {
            start.parent()?.to_path_buf()
        };
        loop {
            if dir.join(Self::FILE_NAME).is_file() {
                if let Ok(config) = Self::load(&dir) {
                    return Some((dir, config));
                }
            }
            if !dir.pop() {
                return None;
            }
        }
    }

    /// Absolute asset root for this project.
    pub fn asset_root(&self, root: &Path) -> PathBuf {
        if self.assets.is_absolute() {
            self.assets.clone()
        } else {
            root.join(&self.assets)
        }
    }

    /// Absolute scene directory for this project.
    pub fn scene_dir(&self, root: &Path) -> PathBuf {
        if self.scenes.is_absolute() {
            self.scenes.clone()
        } else {
            root.join(&self.scenes)
        }
    }

    /// Resolve a scene argument: absolute paths pass through, paths that
    /// already start with the scene directory are relative to the project
    /// root, everything else is relative to the scene directory.
    pub fn resolve_scene(&self, root: &Path, scene: &Path) -> PathBuf {
        if scene.is_absolute() {
            return scene.to_path_buf();
        }
        if scene.starts_with(&self.scenes) {
            return root.join(scene);
        }
        self.scene_dir(root).join(scene)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_conventional_paths() {
        let config = ProjectConfig::default();
        assert_eq!(config.name, "gearx-project");
        assert_eq!(config.assets, PathBuf::from("assets"));
        assert_eq!(config.scenes, PathBuf::from("scenes"));
        assert!(config.start_scene.is_none());

        let root = Path::new("/proj");
        assert_eq!(config.asset_root(root), root.join("assets"));
        assert_eq!(config.scene_dir(root), root.join("scenes"));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let config = ProjectConfig {
            name: "demo".into(),
            start_scene: Some(PathBuf::from("main.ron")),
            ..ProjectConfig::default()
        };

        config.save(tmp.path()).unwrap();
        assert!(tmp.path().join(ProjectConfig::FILE_NAME).is_file());
        assert_eq!(ProjectConfig::load(tmp.path()).unwrap(), config);
    }

    #[test]
    fn discover_walks_up_from_nested_dir() {
        let tmp = tempfile::tempdir().unwrap();
        ProjectConfig::default().save(tmp.path()).unwrap();
        let nested = tmp.path().join("assets").join("sprites");
        std::fs::create_dir_all(&nested).unwrap();

        let (root, config) = ProjectConfig::discover(&nested).expect("project discovered");
        assert_eq!(root, tmp.path());
        assert_eq!(config, ProjectConfig::default());

        let unrelated = tempfile::tempdir().unwrap();
        assert!(ProjectConfig::discover(unrelated.path()).is_none());
    }

    #[test]
    fn resolve_scene_handles_relative_and_prefixed() {
        let tmp = tempfile::tempdir().unwrap();
        let config = ProjectConfig::default();

        assert_eq!(
            config.resolve_scene(tmp.path(), Path::new("main.ron")),
            tmp.path().join("scenes").join("main.ron")
        );
        assert_eq!(
            config.resolve_scene(tmp.path(), Path::new("scenes/level.ron")),
            tmp.path().join("scenes").join("level.ron")
        );

        let absolute = tmp.path().join("elsewhere.ron");
        assert_eq!(config.resolve_scene(tmp.path(), &absolute), absolute);
    }
}
