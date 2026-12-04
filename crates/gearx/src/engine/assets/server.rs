//! Asynchronous asset loading with a small state machine and events.
//!
//! [`AssetServer`] is a cheap, cloneable handle (an `Arc` internally).
//! Loading runs on a small pool of background threads and reuses the
//! engine's existing synchronous loaders. Callers drive the state
//! machine by calling [`AssetServer::poll`] once per frame; a file
//! watcher can be enabled with [`AssetServer::watch`] to re-load changed
//! assets and emit [`AssetEvent::Changed`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};
use bevy_ecs::prelude::Resource;
use dashmap::DashMap;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::{info, warn};

use crate::engine::content::font::{load_font, FontAtlas};
use crate::engine::content::tilemap::{load_tilemap, Tilemap};
use crate::engine::render::animation::AnimationClip;
use crate::engine::render::atlas::AtlasId;
use crate::engine::scene::{self, Scene};

/// Stable identifier handed out by [`AssetServer::request`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetId(u64);

/// Asset family, inferred from the file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetKind {
    Image,
    Tilemap,
    Font,
    Scene,
    Sound,
    Animation,
}

impl AssetKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "png" | "jpg" | "jpeg" => Some(Self::Image),
            "tmap" => Some(Self::Tilemap),
            "ttf" | "otf" => Some(Self::Font),
            "ron" => Some(Self::Scene),
            "ogg" | "wav" => Some(Self::Sound),
            "anim" => Some(Self::Animation),
            _ => None,
        }
    }
}

/// Decoded image payload (metadata + raw file bytes for thumbnails).
pub struct ImageAsset {
    pub width: u32,
    pub height: u32,
    pub bytes: Arc<Vec<u8>>,
}

/// Typed payload of a loaded asset.
pub enum AssetData {
    Image(ImageAsset),
    Tilemap(Arc<Tilemap>),
    Font(Arc<FontAtlas>),
    Scene(Arc<Scene>),
    /// Sound decoding stays in the audio module; the server only
    /// tracks the path so hot reload can notify it.
    Sound(PathBuf),
    Animation(Arc<AnimationClip>),
}

/// Loading state machine for one asset.
#[derive(Clone)]
pub enum AssetState {
    Loading,
    Loaded(Arc<AssetData>),
    Failed(String),
}

/// Events produced by [`AssetServer::poll`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetEvent {
    Loaded {
        id: AssetId,
        path: PathBuf,
    },
    Failed {
        id: AssetId,
        path: PathBuf,
        message: String,
    },
    Changed {
        id: AssetId,
        path: PathBuf,
    },
}

struct LoadJob {
    id: AssetId,
    path: PathBuf,
    kind: AssetKind,
}

struct LoadResult {
    id: AssetId,
    path: PathBuf,
    outcome: Result<AssetData, String>,
}

struct ServerInner {
    states: DashMap<AssetId, AssetState>,
    paths: DashMap<PathBuf, AssetId>,
    loading: DashMap<PathBuf, ()>,
    reload_flags: DashMap<AssetId, bool>,
    next_id: AtomicU64,
    events: Mutex<Vec<AssetEvent>>,
    jobs: Mutex<Sender<LoadJob>>,
    results: Mutex<Receiver<LoadResult>>,
    watchers: Mutex<Vec<RecommendedWatcher>>,
}

impl ServerInner {
    fn push_event(&self, event: AssetEvent) {
        self.events.lock().expect("asset events lock").push(event);
    }
}

/// Cloneable asset server handle.
#[derive(Clone, Resource)]
pub struct AssetServer {
    inner: Arc<ServerInner>,
}

impl Default for AssetServer {
    fn default() -> Self {
        Self::new(2)
    }
}

impl AssetServer {
    /// Start `workers` background loader threads.
    pub fn new(workers: usize) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<LoadJob>();
        let (result_tx, result_rx) = mpsc::channel::<LoadResult>();
        let job_rx = Arc::new(Mutex::new(job_rx));

        for index in 0..workers.max(1) {
            let rx = job_rx.clone();
            let tx = result_tx.clone();
            thread::Builder::new()
                .name(format!("gearx-asset-{index}"))
                .spawn(move || loop {
                    let job = {
                        let rx = rx.lock().expect("asset job lock");
                        match rx.recv() {
                            Ok(job) => job,
                            Err(_) => break,
                        }
                    };
                    let outcome = load_asset(job.kind, &job.path);
                    let result = LoadResult {
                        id: job.id,
                        path: job.path,
                        outcome,
                    };
                    if tx.send(result).is_err() {
                        break;
                    }
                })
                .expect("spawn asset worker");
        }

        Self {
            inner: Arc::new(ServerInner {
                states: DashMap::new(),
                paths: DashMap::new(),
                loading: DashMap::new(),
                reload_flags: DashMap::new(),
                next_id: AtomicU64::new(0),
                events: Mutex::new(Vec::new()),
                jobs: Mutex::new(job_tx),
                results: Mutex::new(result_rx),
                watchers: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Request (or re-request) an asset. Repeated calls for the same
    /// path while it is loading return the same id without enqueuing a
    /// second job.
    pub fn request(&self, path: impl Into<PathBuf>) -> AssetId {
        let path = path.into();
        if let Some(existing) = self.inner.paths.get(&path) {
            let id = *existing;
            drop(existing);
            if self.inner.loading.contains_key(&path) {
                return id;
            }
            let Some(kind) = AssetKind::from_path(&path) else {
                return id;
            };
            self.enqueue(id, path, kind, true);
            return id;
        }

        let id = AssetId(self.inner.next_id.fetch_add(1, Ordering::Relaxed));
        self.inner.paths.insert(path.clone(), id);
        match AssetKind::from_path(&path) {
            Some(kind) => {
                self.inner.states.insert(id, AssetState::Loading);
                self.enqueue(id, path, kind, false);
            }
            None => {
                let message = format!("unsupported extension: {}", path.display());
                self.inner
                    .states
                    .insert(id, AssetState::Failed(message.clone()));
                self.inner
                    .push_event(AssetEvent::Failed { id, path, message });
            }
        }
        id
    }

    fn enqueue(&self, id: AssetId, path: PathBuf, kind: AssetKind, reload_hint: bool) {
        // Reload only applies to assets that were already fully loaded;
        // a first load keeps emitting `Loaded`.
        let reload = reload_hint
            && matches!(
                self.inner.states.get(&id).map(|state| state.clone()),
                Some(AssetState::Loaded(_))
            );
        self.inner.loading.insert(path.clone(), ());
        self.inner.reload_flags.insert(id, reload);
        let job = LoadJob {
            id,
            path: path.clone(),
            kind,
        };
        if self
            .inner
            .jobs
            .lock()
            .expect("asset jobs lock")
            .send(job)
            .is_err()
        {
            warn!(target: "gearx::assets", "asset worker channel closed");
            self.inner.loading.remove(&path);
            self.inner.reload_flags.remove(&id);
        }
    }

    /// Drain completed loads and return the events generated since the
    /// previous call.
    pub fn poll(&self) -> Vec<AssetEvent> {
        {
            let results = self.inner.results.lock().expect("asset results lock");
            while let Ok(result) = results.try_recv() {
                self.finish(result);
            }
        }
        std::mem::take(&mut *self.inner.events.lock().expect("asset events lock"))
    }

    fn finish(&self, result: LoadResult) {
        self.inner.loading.remove(&result.path);
        let reload = self
            .inner
            .reload_flags
            .remove(&result.id)
            .map(|(_, reload)| reload)
            .unwrap_or(false);
        match result.outcome {
            Ok(data) => {
                self.inner
                    .states
                    .insert(result.id, AssetState::Loaded(Arc::new(data)));
                let event = if reload {
                    AssetEvent::Changed {
                        id: result.id,
                        path: result.path,
                    }
                } else {
                    AssetEvent::Loaded {
                        id: result.id,
                        path: result.path,
                    }
                };
                self.inner.push_event(event);
            }
            Err(message) => {
                self.inner
                    .states
                    .insert(result.id, AssetState::Failed(message.clone()));
                self.inner.push_event(AssetEvent::Failed {
                    id: result.id,
                    path: result.path,
                    message,
                });
            }
        }
    }

    pub fn state(&self, id: AssetId) -> Option<AssetState> {
        self.inner.states.get(&id).map(|state| state.clone())
    }

    pub fn asset_id_for_path(&self, path: &Path) -> Option<AssetId> {
        self.inner.paths.get(path).map(|id| *id)
    }

    fn data(&self, id: AssetId) -> Option<Arc<AssetData>> {
        match self.state(id)? {
            AssetState::Loaded(data) => Some(data),
            _ => None,
        }
    }

    pub fn get_tilemap(&self, id: AssetId) -> Option<Arc<Tilemap>> {
        match &*self.data(id)? {
            AssetData::Tilemap(tilemap) => Some(tilemap.clone()),
            _ => None,
        }
    }

    pub fn get_font(&self, id: AssetId) -> Option<Arc<FontAtlas>> {
        match &*self.data(id)? {
            AssetData::Font(font) => Some(font.clone()),
            _ => None,
        }
    }

    pub fn get_scene(&self, id: AssetId) -> Option<Arc<Scene>> {
        match &*self.data(id)? {
            AssetData::Scene(scene) => Some(scene.clone()),
            _ => None,
        }
    }

    pub fn get_animation(&self, id: AssetId) -> Option<Arc<AnimationClip>> {
        match &*self.data(id)? {
            AssetData::Animation(clip) => Some(clip.clone()),
            _ => None,
        }
    }

    pub fn image_meta(&self, id: AssetId) -> Option<(u32, u32)> {
        match &*self.data(id)? {
            AssetData::Image(image) => Some((image.width, image.height)),
            _ => None,
        }
    }

    pub fn bytes(&self, id: AssetId) -> Option<Arc<Vec<u8>>> {
        match &*self.data(id)? {
            AssetData::Image(image) => Some(image.bytes.clone()),
            _ => None,
        }
    }

    /// Recursively watch `root` for asset changes. Multiple roots may be
    /// watched; the returned watchers are kept alive by the server.
    pub fn watch(&self, root: &Path) -> Result<()> {
        let inner = self.inner.clone();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            if !matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_)) {
                return;
            }
            for path in event.paths {
                if AssetKind::from_path(&path).is_none() {
                    continue;
                }
                info!(target: "gearx::assets", "Change detected: {}", path.display());
                let server = AssetServer {
                    inner: inner.clone(),
                };
                server.handle_modify(&path);
            }
        })
        .with_context(|| format!("create asset watcher for {}", root.display()))?;
        watcher
            .watch(root, RecursiveMode::Recursive)
            .with_context(|| format!("watch {}", root.display()))?;
        self.inner
            .watchers
            .lock()
            .expect("asset watchers lock")
            .push(watcher);
        info!(target: "gearx::assets", "Watching {}", root.display());
        Ok(())
    }

    /// Re-request a path after a filesystem change. Public so tests can
    /// drive the reload path without relying on watcher timing.
    pub fn handle_modify(&self, path: &Path) {
        self.request(path.to_path_buf());
    }
}

fn load_asset(kind: AssetKind, path: &Path) -> Result<AssetData, String> {
    match kind {
        AssetKind::Image => {
            let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let (width, height) = image::image_dimensions(path)
                .map_err(|e| format!("decode {}: {e}", path.display()))?;
            Ok(AssetData::Image(ImageAsset {
                width,
                height,
                bytes: Arc::new(bytes),
            }))
        }
        AssetKind::Tilemap => load_tilemap(path)
            .map(|tilemap| AssetData::Tilemap(Arc::new(tilemap)))
            .map_err(|e| format!("load {}: {e}", path.display())),
        AssetKind::Font => load_font(path, 32.0, AtlasId(0))
            .map(|font| AssetData::Font(Arc::new(font)))
            .map_err(|e| format!("load {}: {e}", path.display())),
        AssetKind::Scene => scene::load(path)
            .map(|scene| AssetData::Scene(Arc::new(scene)))
            .map_err(|e| format!("load {}: {e}", path.display())),
        AssetKind::Sound => {
            if !path.is_file() {
                return Err(format!("missing {}", path.display()));
            }
            Ok(AssetData::Sound(path.to_path_buf()))
        }
        AssetKind::Animation => {
            let raw = std::fs::read_to_string(path)
                .map_err(|e| format!("read {}: {e}", path.display()))?;
            let clip: AnimationClip = serde_json::from_str(&raw)
                .map_err(|e| format!("parse {} as anim: {e}", path.display()))?;
            Ok(AssetData::Animation(Arc::new(clip)))
        }
    }
}

/// Blocking wait used only by tests.
#[cfg(test)]
fn wait_events(server: &AssetServer, predicate: impl Fn(&AssetEvent) -> bool) -> Vec<AssetEvent> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut all = Vec::new();
    loop {
        all.extend(server.poll());
        if all.iter().any(&predicate) {
            return all;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for asset event; saw {all:?}"
        );
        thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::content::tilemap::{save_tilemap, Tile, TileLayer, Tilemap};
    use crate::engine::ecs::components::NameComponent;
    use bevy_ecs::prelude::World;

    fn write_tilemap(path: &Path, tile_id: u32) {
        let mut tilemap = Tilemap::new("level", AtlasId(0), 1.0);
        let mut layer = TileLayer::new(2, 2);
        layer.set(1, 0, Tile::new(tile_id));
        tilemap.add_layer(layer);
        save_tilemap(path, &tilemap).unwrap();
    }

    #[test]
    fn loads_tilemap_and_emits_loaded_event() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        write_tilemap(&path, 5);

        let server = AssetServer::new(2);
        let id = server.request(&path);
        assert!(matches!(server.state(id), Some(AssetState::Loading)));

        let events = wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id: event_id, .. } if *event_id == id),
        );
        assert!(events
            .iter()
            .any(|event| matches!(event, AssetEvent::Loaded { path: p, .. } if p == &path)));

        let tilemap = server.get_tilemap(id).expect("tilemap loaded");
        assert_eq!(tilemap.layers[0].get(1, 0).unwrap().id, 5);
    }

    #[test]
    fn duplicate_requests_share_one_id() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        write_tilemap(&path, 1);

        let server = AssetServer::new(2);
        let first = server.request(&path);
        let second = server.request(&path);
        assert_eq!(first, second);
        assert_eq!(server.asset_id_for_path(&path), Some(first));

        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id, .. } if *id == first),
        );
    }

    #[test]
    fn missing_file_fails_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("missing.tmap");

        let server = AssetServer::new(1);
        let id = server.request(&path);
        let events = wait_events(
            &server,
            |event| matches!(event, AssetEvent::Failed { id: event_id, .. } if *event_id == id),
        );
        assert!(events
            .iter()
            .any(|event| matches!(event, AssetEvent::Failed { message, .. } if message.contains("missing.tmap"))));
        assert!(matches!(server.state(id), Some(AssetState::Failed(_))));
    }

    #[test]
    fn unsupported_extension_fails_without_worker() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.txt");

        let server = AssetServer::new(1);
        let id = server.request(&path);
        let events = server.poll();
        assert!(events.iter().any(|event| matches!(
            event,
            AssetEvent::Failed { id: event_id, message, .. }
                if *event_id == id && message.contains("unsupported")
        )));
    }

    #[test]
    fn loads_font_tilemap_scene_image_and_animation() {
        let tmp = tempfile::tempdir().unwrap();
        let server = AssetServer::new(2);

        // Font: reuse the in-tree fixture.
        let font_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("fonts")
            .join("DejaVuSans.ttf");
        let font_id = server.request(&font_path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id, .. } if *id == font_id),
        );
        assert!(server.get_font(font_id).unwrap().line_height > 0.0);

        // Scene.
        let scene_path = tmp.path().join("main.ron");
        let mut world = World::new();
        world.spawn(NameComponent("hero".into()));
        crate::engine::scene::save(&world, "main", &scene_path).unwrap();
        let scene_id = server.request(&scene_path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id, .. } if *id == scene_id),
        );
        assert_eq!(server.get_scene(scene_id).unwrap().entities.len(), 1);

        // Image metadata + bytes.
        let image_path = tmp.path().join("hero.png");
        image::RgbaImage::from_pixel(4, 2, image::Rgba([1, 2, 3, 255]))
            .save(&image_path)
            .unwrap();
        let image_id = server.request(&image_path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id, .. } if *id == image_id),
        );
        assert_eq!(server.image_meta(image_id), Some((4, 2)));
        let bytes = server.bytes(image_id).unwrap();
        assert_eq!(&bytes[..4], b"\x89PNG");

        // Animation clip.
        let anim_path = tmp.path().join("idle.anim");
        let clip = AnimationClip::new(
            vec!["idle_0".into()],
            8.0,
            crate::engine::render::animation::LoopMode::Loop,
        );
        std::fs::write(&anim_path, serde_json::to_string(&clip).unwrap()).unwrap();
        let anim_id = server.request(&anim_path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id, .. } if *id == anim_id),
        );
        assert_eq!(server.get_animation(anim_id).unwrap().frame_names.len(), 1);
    }

    #[test]
    fn modify_reloads_and_emits_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        write_tilemap(&path, 1);

        let server = AssetServer::new(1);
        let id = server.request(&path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id: event_id, .. } if *event_id == id),
        );

        write_tilemap(&path, 9);
        server.handle_modify(&path);
        let events = wait_events(
            &server,
            |event| matches!(event, AssetEvent::Changed { id: event_id, .. } if *event_id == id),
        );
        assert!(events
            .iter()
            .any(|event| matches!(event, AssetEvent::Changed { .. })));
        assert_eq!(
            server.get_tilemap(id).unwrap().layers[0]
                .get(1, 0)
                .unwrap()
                .id,
            9
        );
    }

    #[test]
    fn rapid_modify_events_coalesce_before_poll() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        write_tilemap(&path, 1);

        let server = AssetServer::new(1);
        let id = server.request(&path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id: event_id, .. } if *event_id == id),
        );

        write_tilemap(&path, 2);
        server.handle_modify(&path);
        server.handle_modify(&path);

        let events = wait_events(
            &server,
            |event| matches!(event, AssetEvent::Changed { id: event_id, .. } if *event_id == id),
        );
        let changed = events
            .iter()
            .filter(|event| matches!(event, AssetEvent::Changed { .. }))
            .count();
        assert_eq!(changed, 1, "duplicate modify events must coalesce");
    }

    #[test]
    #[ignore = "filesystem watcher timing is platform dependent"]
    fn watcher_emits_changed_on_write() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        write_tilemap(&path, 1);

        let server = AssetServer::new(1);
        let id = server.request(&path);
        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Loaded { id: event_id, .. } if *event_id == id),
        );

        server.watch(tmp.path()).unwrap();
        write_tilemap(&path, 3);

        wait_events(
            &server,
            |event| matches!(event, AssetEvent::Changed { id: event_id, .. } if *event_id == id),
        );
        assert_eq!(
            server.get_tilemap(id).unwrap().layers[0]
                .get(1, 0)
                .unwrap()
                .id,
            3
        );
    }
}
