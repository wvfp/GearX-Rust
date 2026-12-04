//! E1.7 — Asset browser: filesystem scan, thumbnails, drag-to-spawn.
//!
//! The browser walks the project `assets/` directory (or a custom
//! root), lists files in a collapsible tree, shows a thumbnail when a
//! file is selected, and lets the user drag a file into the viewport
//! to spawn a placeholder sprite.
//!
//! Drag state lives in [`AssetDrag`] so it can cross the dock boundary
//! (Assets tab → central viewport) inside a single egui frame.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::World;
use egui::Ui;
use glam::Vec2;

use crate::engine::ecs::components::{NameComponent, SpriteComponent};

/// Size cap (in pixels) for generated thumbnails.
pub const THUMBNAIL_SIZE: u32 = 128;

/// A recursive filesystem listing rooted at a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetBrowser {
    root: PathBuf,
    entries: Vec<PathBuf>,
}

impl AssetBrowser {
    /// Walk `root` recursively and collect every file.
    pub fn scan(root: &Path) -> Self {
        let mut entries = Vec::new();
        visit_dirs(root, &mut entries);
        Self {
            root: root.to_path_buf(),
            entries,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn entries(&self) -> &[PathBuf] {
        &self.entries
    }

    /// File entries with the given extension (case-insensitive).
    pub fn with_extension(&self, extension: &str) -> Vec<PathBuf> {
        self.entries
            .iter()
            .filter(|p| {
                p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            })
            .cloned()
            .collect()
    }
}

fn visit_dirs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_dirs(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// Decoded thumbnail pixels (RGBA8, row-major).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Decode an image file and scale it down to fit `max_size` on both axes.
///
/// Images smaller than `max_size` are returned at their native size.
pub fn load_thumbnail(path: &Path, max_size: u32) -> Result<Thumbnail, String> {
    let image =
        image::open(path).map_err(|e| format!("failed to decode {}: {e}", path.display()))?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let max_size = max_size.max(1);
    let resized = if width > max_size || height > max_size {
        image::imageops::thumbnail(&rgba, max_size, max_size)
    } else {
        rgba
    };
    Ok(Thumbnail {
        width: resized.width(),
        height: resized.height(),
        rgba: resized.into_raw(),
    })
}

/// Asset being dragged from the browser to the viewport.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetDrag {
    path: Option<PathBuf>,
}

impl AssetDrag {
    pub fn start(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub fn is_active(&self) -> bool {
        self.path.is_some()
    }

    pub fn take(&mut self) -> Option<PathBuf> {
        self.path.take()
    }
}

/// Editor-side asset panel state (browser + selection + preview cache).
pub struct AssetPanelState {
    pub browser: AssetBrowser,
    pub drag: AssetDrag,
    pub selected: Option<PathBuf>,
    pub preview: Option<egui::TextureHandle>,
    pub preview_error: Option<String>,
    preview_for: Option<PathBuf>,
    /// Set by a double-click; the runtime opens the matching editor.
    pub open_request: Option<PathBuf>,
}

impl AssetPanelState {
    pub fn new(root: PathBuf) -> Self {
        Self {
            browser: AssetBrowser::scan(&root),
            drag: AssetDrag::default(),
            selected: None,
            preview: None,
            preview_error: None,
            preview_for: None,
            open_request: None,
        }
    }

    /// Default project asset root (`<cwd>/assets`).
    pub fn default_root() -> PathBuf {
        std::env::current_dir().unwrap_or_default().join("assets")
    }

    /// Re-scan the root and drop cached preview state.
    pub fn refresh(&mut self) {
        self.browser = AssetBrowser::scan(self.browser.root());
        self.selected = None;
        self.preview = None;
        self.preview_error = None;
        self.preview_for = None;
        self.open_request = None;
    }
}

/// Render the asset tree plus a preview of the selected file.
pub fn render_assets(ui: &mut Ui, panel: &mut AssetPanelState) {
    ui.horizontal(|ui| {
        ui.label(format!("root: {}", panel.browser.root().display()));
        if ui.small_button("Refresh").clicked() {
            panel.refresh();
        }
    });
    ui.separator();

    let root = panel.browser.root().to_path_buf();
    // Render from the cached scan so we do not hit the filesystem every
    // frame (which made the panel stutter on large asset folders).
    let entries = panel.browser.entries().to_vec();
    let list_height = (ui.available_height() * 0.6).max(80.0);
    egui::ScrollArea::vertical()
        .max_height(list_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if root.is_dir() {
                render_tree(ui, &root, &entries, panel);
            } else {
                ui.label(format!("No assets directory at {}", root.display()));
            }
        });

    ui.separator();
    render_preview(ui, panel);
}

/// Draw one directory level from the cached flat entry list.
fn render_tree(ui: &mut Ui, dir: &Path, entries: &[PathBuf], panel: &mut AssetPanelState) {
    let mut subdirs = BTreeSet::new();
    let mut files = Vec::new();
    for entry in entries {
        let Ok(relative) = entry.strip_prefix(dir) else {
            continue;
        };
        let mut parts = relative.components();
        let Some(first) = parts.next() else {
            continue;
        };
        if parts.next().is_some() {
            subdirs.insert(dir.join(first.as_os_str()));
        } else {
            files.push(entry);
        }
    }

    for sub in subdirs {
        let label = file_name(&sub);
        egui::CollapsingHeader::new(label)
            .id_salt(sub.clone())
            .default_open(false)
            .show(ui, |ui| render_tree(ui, &sub, entries, panel));
    }

    for file in files {
        let label = file_name(file);
        let selected = panel.selected.as_deref() == Some(file.as_path());
        let response =
            ui.add(egui::Button::selectable(selected, label).sense(egui::Sense::click_and_drag()));
        if response.clicked() {
            panel.selected = Some(file.clone());
        }
        if response.double_clicked() {
            panel.open_request = Some(file.clone());
        }
        if response.drag_started() {
            panel.drag.start(file.clone());
        }
    }
}

fn render_preview(ui: &mut Ui, panel: &mut AssetPanelState) {
    let Some(selected) = panel.selected.clone() else {
        ui.label("Select an asset to preview it; drag it into the viewport to spawn.");
        return;
    };

    ui.label(selected.display().to_string());
    if panel.preview_for.as_deref() != Some(selected.as_path()) {
        panel.preview_for = Some(selected.clone());
        panel.preview = None;
        panel.preview_error = None;
        match load_thumbnail(&selected, THUMBNAIL_SIZE) {
            Ok(thumb) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [thumb.width as usize, thumb.height as usize],
                    &thumb.rgba,
                );
                panel.preview = Some(ui.ctx().load_texture(
                    selected.to_string_lossy().into_owned(),
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
            Err(e) => panel.preview_error = Some(e),
        }
    }

    if let Some(preview) = &panel.preview {
        ui.add(
            egui::Image::new(preview)
                .max_size(egui::vec2(THUMBNAIL_SIZE as f32, THUMBNAIL_SIZE as f32)),
        );
    } else if let Some(error) = &panel.preview_error {
        ui.colored_label(egui::Color32::LIGHT_RED, error);
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("?")
        .to_owned()
}

/// Spawn a placeholder sprite for an asset dropped into the viewport.
pub fn spawn_asset_entity(world: &mut World, asset: &Path, position: Vec2) -> Entity {
    let name = asset
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Asset");
    world
        .spawn((
            NameComponent(name.to_owned()),
            SpriteComponent::solid(position, Vec2::splat(1.0), [0.55, 0.65, 0.85]),
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_browser_scans_directories() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.png"), b"fake").unwrap();
        std::fs::create_dir(tmp.path().join("sub")).unwrap();
        std::fs::write(tmp.path().join("sub").join("b.png"), b"fake").unwrap();

        let browser = AssetBrowser::scan(tmp.path());
        assert_eq!(browser.entries().len(), 2);
    }

    #[test]
    fn asset_browser_filters_by_extension() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.png"), b"").unwrap();
        std::fs::write(tmp.path().join("b.txt"), b"").unwrap();

        let browser = AssetBrowser::scan(tmp.path());
        assert_eq!(browser.with_extension("png").len(), 1);
        assert_eq!(browser.with_extension("txt").len(), 1);
        assert!(browser.with_extension("ron").is_empty());
    }

    #[test]
    fn thumbnail_loader_decodes_png() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("thumb.png");
        let image = image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]));
        image.save(&path).unwrap();

        let thumb = load_thumbnail(&path, THUMBNAIL_SIZE).unwrap();
        assert_eq!((thumb.width, thumb.height), (4, 2));
        assert_eq!(thumb.rgba.len(), 4 * 2 * 4);
        assert_eq!(&thumb.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn thumbnail_loader_reports_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let err = load_thumbnail(&tmp.path().join("missing.png"), THUMBNAIL_SIZE).unwrap_err();
        assert!(err.contains("missing.png"));
    }

    #[test]
    fn asset_drag_roundtrips_path() {
        let mut drag = AssetDrag::default();
        assert!(!drag.is_active());
        drag.start(PathBuf::from("assets/hero.png"));
        assert!(drag.is_active());
        assert_eq!(drag.take(), Some(PathBuf::from("assets/hero.png")));
        assert!(!drag.is_active());
    }

    #[test]
    fn drop_spawns_named_sprite() {
        let mut world = World::new();
        let entity = spawn_asset_entity(
            &mut world,
            Path::new("assets/hero.png"),
            Vec2::new(2.0, 3.0),
        );

        assert_eq!(world.get::<NameComponent>(entity).unwrap().0, "hero.png");
        let sprite = world.get::<SpriteComponent>(entity).unwrap();
        assert_eq!(sprite.position(), Vec2::new(2.0, 3.0));
    }
}
