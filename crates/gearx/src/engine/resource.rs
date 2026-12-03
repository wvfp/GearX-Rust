use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use dashmap::DashMap;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::RwLock;
use tracing::info;

pub struct ResourceManager {
    textures: DashMap<String, Vec<u8>>,
    shaders: DashMap<String, String>,
    #[allow(clippy::type_complexity)]
    reload_callbacks: Arc<RwLock<Vec<Box<dyn Fn(&str) + Send + Sync>>>>,
    watcher: Option<RecommendedWatcher>,
}

impl ResourceManager {
    pub fn new() -> Self {
        Self {
            textures: DashMap::new(),
            shaders: DashMap::new(),
            reload_callbacks: Arc::new(RwLock::new(Vec::new())),
            watcher: None,
        }
    }

    pub fn load_shader_source(&self, path: &str) -> Result<String> {
        if let Some(cached) = self.shaders.get(path) {
            return Ok(cached.clone());
        }
        let source = std::fs::read_to_string(path)?;
        self.shaders.insert(path.to_string(), source.clone());
        info!(target: "gearx::resource", "Loaded shader: {}", path);
        Ok(source)
    }

    pub fn load_texture_bytes(&self, path: &str) -> Result<Vec<u8>> {
        if let Some(cached) = self.textures.get(path) {
            return Ok(cached.clone());
        }
        let bytes = std::fs::read(path)?;
        self.textures.insert(path.to_string(), bytes.clone());
        info!(target: "gearx::resource", "Loaded texture: {}", path);
        Ok(bytes)
    }

    pub fn invalidate(&self, path: &str) {
        self.textures.remove(path);
        self.shaders.remove(path);
        info!(target: "gearx::resource", "Invalidated cache: {}", path);
    }

    pub fn register_reload_callback<F>(&self, callback: F)
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.reload_callbacks.write().push(Box::new(callback));
    }

    pub fn start_watcher(&mut self, base_path: &str) -> Result<()> {
        let path = base_path.to_string();
        let callbacks = self.reload_callbacks.clone();

        let mut watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if let Ok(event) = res {
                if matches!(event.kind, EventKind::Modify(_)) {
                    for path in event.paths {
                        if let Some(path_str) = path.to_str() {
                            info!(target: "gearx::resource", "File changed: {}", path_str);
                            let callbacks = callbacks.read();
                            for cb in callbacks.iter() {
                                cb(path_str);
                            }
                        }
                    }
                }
            }
        })?;

        watcher.watch(Path::new(&path), RecursiveMode::Recursive)?;
        self.watcher = Some(watcher);
        info!(target: "gearx::resource", "Hot-reload watcher started on: {}", path);
        Ok(())
    }

    pub fn watching_paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for entry in self.shaders.iter() {
            paths.push(entry.key().clone());
        }
        for entry in self.textures.iter() {
            paths.push(entry.key().clone());
        }
        paths
    }
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new()
    }
}
