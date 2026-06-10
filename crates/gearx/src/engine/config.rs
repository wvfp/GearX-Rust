//! Engine-wide configuration loaded from `engine.toml` at startup.
//!
//! The struct is split into four `Resource` segments so systems that
//! only need one slice (`Res<WindowConfig>`) don't have to read the
//! whole config. The top-level [`EngineConfig`] is the container used
//! at load / save time.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowConfig {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub resizable: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "GearX-Pro".into(),
            width: 1280,
            height: 720,
            fullscreen: false,
            resizable: true,
        }
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioConfig {
    pub master_volume: f32,
    pub muted: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            muted: false,
        }
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderConfig {
    pub vsync: bool,
    pub msaa_samples: u32,
    pub target_fps: u32,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            vsync: true,
            msaa_samples: 1,
            target_fps: 60,
        }
    }
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct AssetsConfig {
    pub root: PathBuf,
}

#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineConfig {
    pub window: WindowConfig,
    pub audio: AudioConfig,
    pub render: RenderConfig,
    pub assets: AssetsConfig,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            window: WindowConfig::default(),
            audio: AudioConfig::default(),
            render: RenderConfig::default(),
            assets: AssetsConfig::default(),
        }
    }
}

impl EngineConfig {
    /// Load config from a TOML file. Returns an error if the file is
    /// missing or invalid; callers that want a graceful fallback
    /// should do `.unwrap_or_default()`.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("read config {}", path.display()))?;
        let cfg: EngineConfig = toml::from_str(&raw)
            .with_context(|| format!("parse TOML {}", path.display()))?;
        Ok(cfg)
    }

    /// Serialize and write the config to a TOML file.
    pub fn save(&self, path: &Path) -> Result<()> {
        let s = toml::to_string_pretty(self).context("serialize EngineConfig")?;
        std::fs::write(path, s).with_context(|| format!("write {}", path.display()))?;
        Ok(())
    }
}
