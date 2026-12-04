//! E1.11 — asset sub-editors (sprite / animation / tilemap / font).
//!
//! Double-clicking a supported asset in the Asset Browser opens a
//! floating editor window. Data models live in the engine content /
//! render modules; these types only hold per-window editing state.

pub mod animation;
pub mod font_atlas;
pub mod sprite;
pub mod tilemap;

use std::path::{Path, PathBuf};

use egui::Ui;

/// Which editor handles a file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetEditorKind {
    Sprite,
    Animation,
    Tilemap,
    Font,
}

impl AssetEditorKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "png" | "jpg" | "jpeg" => Some(Self::Sprite),
            "anim" => Some(Self::Animation),
            "tmap" => Some(Self::Tilemap),
            "ttf" | "otf" => Some(Self::Font),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sprite => "Sprite Editor",
            Self::Animation => "Animation Editor",
            Self::Tilemap => "Tilemap Editor",
            Self::Font => "Font Editor",
        }
    }
}

/// Per-window editor state.
pub enum AssetEditor {
    Sprite(sprite::SpriteEditor),
    Animation(animation::AnimationEditor),
    Tilemap(tilemap::TilemapEditor),
    Font(font_atlas::FontEditor),
    /// Fallback when a supported file fails to load.
    Pending {
        kind: AssetEditorKind,
        message: String,
    },
}

impl AssetEditor {
    pub fn kind(&self) -> AssetEditorKind {
        match self {
            Self::Sprite(_) => AssetEditorKind::Sprite,
            Self::Animation(_) => AssetEditorKind::Animation,
            Self::Tilemap(_) => AssetEditorKind::Tilemap,
            Self::Font(_) => AssetEditorKind::Font,
            Self::Pending { kind, .. } => *kind,
        }
    }

    pub fn render(&mut self, ui: &mut Ui) {
        match self {
            Self::Sprite(editor) => editor.render(ui),
            Self::Animation(editor) => editor.render(ui),
            Self::Tilemap(editor) => editor.render(ui),
            Self::Font(editor) => editor.render(ui),
            Self::Pending { message, .. } => {
                ui.label(message.as_str());
            }
        }
    }
}

/// One open asset editor window.
pub struct OpenAssetEditor {
    pub path: PathBuf,
    pub editor: AssetEditor,
}

/// All open asset editor windows.
#[derive(Default)]
pub struct AssetEditors {
    open: Vec<OpenAssetEditor>,
}

impl AssetEditors {
    pub fn open(&self) -> &[OpenAssetEditor] {
        &self.open
    }

    /// Open (or focus) the editor for `path`; unsupported files are
    /// ignored.
    pub fn open_path(&mut self, path: &Path) {
        if self.open.iter().any(|editor| editor.path == path) {
            return;
        }
        let Some(kind) = AssetEditorKind::from_path(path) else {
            return;
        };
        let editor = match kind {
            AssetEditorKind::Sprite => match sprite::SpriteEditor::load(path) {
                Ok(editor) => AssetEditor::Sprite(editor),
                Err(message) => AssetEditor::Pending { kind, message },
            },
            AssetEditorKind::Animation => match animation::AnimationEditor::load(path) {
                Ok(editor) => AssetEditor::Animation(editor),
                Err(message) => AssetEditor::Pending { kind, message },
            },
            AssetEditorKind::Tilemap => match tilemap::TilemapEditor::load(path) {
                Ok(editor) => AssetEditor::Tilemap(editor),
                Err(message) => AssetEditor::Pending { kind, message },
            },
            AssetEditorKind::Font => match font_atlas::FontEditor::load(path) {
                Ok(editor) => AssetEditor::Font(editor),
                Err(message) => AssetEditor::Pending { kind, message },
            },
        };
        self.open.push(OpenAssetEditor {
            path: path.to_path_buf(),
            editor,
        });
    }

    /// Draw every window; the window's X close button removes it.
    pub fn show(&mut self, ctx: &egui::Context) {
        let mut close = None;
        for (index, open) in self.open.iter_mut().enumerate() {
            let kind = open.editor.kind();
            let mut visible = true;
            egui::Window::new(format!("{} — {}", kind.label(), open.path.display()))
                .id(egui::Id::new(("gearx_asset_editor", &open.path)))
                .open(&mut visible)
                .resizable(true)
                .default_width(480.0)
                .show(ctx, |ui| open.editor.render(ui));
            if !visible {
                close = Some(index);
            }
        }
        if let Some(index) = close {
            self.open.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::content::tilemap::{save_tilemap, TileLayer, Tilemap};
    use crate::engine::render::atlas::AtlasId;

    #[test]
    fn kind_from_extension() {
        assert_eq!(
            AssetEditorKind::from_path(Path::new("a.png")),
            Some(AssetEditorKind::Sprite)
        );
        assert_eq!(
            AssetEditorKind::from_path(Path::new("a.tmap")),
            Some(AssetEditorKind::Tilemap)
        );
        assert_eq!(
            AssetEditorKind::from_path(Path::new("a.anim")),
            Some(AssetEditorKind::Animation)
        );
        assert_eq!(
            AssetEditorKind::from_path(Path::new("a.ttf")),
            Some(AssetEditorKind::Font)
        );
        assert_eq!(AssetEditorKind::from_path(Path::new("a.txt")), None);
    }

    #[test]
    fn open_path_dedupes_and_ignores_unknown() {
        let tmp = tempfile::tempdir().unwrap();
        let map_path = tmp.path().join("level.tmap");
        let mut tilemap = Tilemap::new("level", AtlasId(0), 1.0);
        tilemap.add_layer(TileLayer::new(2, 2));
        save_tilemap(&map_path, &tilemap).unwrap();

        let mut editors = AssetEditors::default();
        editors.open_path(&map_path);
        editors.open_path(&map_path);
        editors.open_path(&tmp.path().join("notes.txt"));

        assert_eq!(editors.open().len(), 1);
        assert_eq!(editors.open()[0].editor.kind(), AssetEditorKind::Tilemap);
    }

    #[test]
    fn missing_file_falls_back_to_pending() {
        let mut editors = AssetEditors::default();
        editors.open_path(Path::new("assets/hero.png"));
        assert_eq!(editors.open().len(), 1);
        assert_eq!(editors.open()[0].editor.kind(), AssetEditorKind::Sprite);
        assert!(matches!(
            editors.open()[0].editor,
            AssetEditor::Pending { .. }
        ));
    }

    #[test]
    fn opens_real_png_in_sprite_editor() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("hero.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([0, 0, 0, 255]))
            .save(&path)
            .unwrap();

        let mut editors = AssetEditors::default();
        editors.open_path(&path);

        assert_eq!(editors.open().len(), 1);
        assert_eq!(editors.open()[0].editor.kind(), AssetEditorKind::Sprite);
        assert!(matches!(editors.open()[0].editor, AssetEditor::Sprite(_)));
    }

    #[test]
    fn opens_real_anim_in_animation_editor() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("idle.anim");
        let clip = crate::engine::render::animation::AnimationClip::new(
            vec!["idle_0".into()],
            8.0,
            crate::engine::render::animation::LoopMode::Loop,
        );
        std::fs::write(&path, serde_json::to_string(&clip).unwrap()).unwrap();

        let mut editors = AssetEditors::default();
        editors.open_path(&path);

        assert_eq!(editors.open().len(), 1);
        assert_eq!(editors.open()[0].editor.kind(), AssetEditorKind::Animation);
        assert!(matches!(
            editors.open()[0].editor,
            AssetEditor::Animation(_)
        ));
    }

    #[test]
    fn opens_fixture_ttf_in_font_editor() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("fonts")
            .join("DejaVuSans.ttf");

        let mut editors = AssetEditors::default();
        editors.open_path(&path);

        assert_eq!(editors.open().len(), 1);
        assert_eq!(editors.open()[0].editor.kind(), AssetEditorKind::Font);
        assert!(matches!(editors.open()[0].editor, AssetEditor::Font(_)));
    }
}
