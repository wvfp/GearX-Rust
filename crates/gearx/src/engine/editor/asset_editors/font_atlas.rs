//! E1.11 — font editor: rasterized glyph cache inspector.
//!
//! Loads a TTF/OTF through the engine's [`load_font`], then lets the
//! user rasterize / evict individual glyphs. The atlas itself is
//! CPU-side; GPU upload remains the renderer's job.

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::engine::content::font::{load_font, FontAtlas};
use crate::engine::render::atlas::AtlasId;

/// Per-window state for a font file.
pub struct FontEditor {
    pub path: PathBuf,
    pub size_px: f32,
    pub font: FontAtlas,
    pub new_glyph: String,
    pub error: Option<String>,
}

impl FontEditor {
    pub fn load(path: &Path) -> Result<Self, String> {
        let size_px = 32.0;
        let font = load_font(path, size_px, AtlasId(0))
            .map_err(|e| format!("load {}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            size_px,
            font,
            new_glyph: String::new(),
            error: None,
        })
    }

    /// Rebuild the atlas at the current `size_px`.
    pub fn reload(&mut self) -> bool {
        match load_font(&self.path, self.size_px, AtlasId(0)) {
            Ok(font) => {
                self.font = font;
                self.error = None;
                true
            }
            Err(e) => {
                self.error = Some(format!("load {}: {e}", self.path.display()));
                false
            }
        }
    }

    /// Rasterize `c` and keep it in the cache.
    pub fn add_glyph(&mut self, c: char) {
        self.font.get_or_rasterize(c, AtlasId(0));
    }

    pub fn remove_glyph(&mut self, c: char) -> bool {
        self.font.glyphs.remove(&c).is_some()
    }

    /// Cached glyphs sorted for stable display.
    pub fn cached_glyphs(&self) -> Vec<char> {
        let mut chars: Vec<char> = self.font.glyphs.keys().copied().collect();
        chars.sort_unstable();
        chars
    }

    pub fn render(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(self.path.display().to_string());
            ui.label(format!("line height {:.1}px", self.font.line_height));
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Size px");
            ui.add(egui::DragValue::new(&mut self.size_px).range(4.0..=256.0));
            if ui.button("Apply").clicked() {
                self.reload();
            }
        });

        ui.separator();
        let glyphs = self.cached_glyphs();
        ui.label(format!("{} glyphs rasterized", glyphs.len()));
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for c in &glyphs {
                    if let Some(info) = self.font.glyphs.get(c) {
                        ui.horizontal(|ui| {
                            ui.label(format!("{c:?}"));
                            ui.label(format!(
                                "advance {:.2}  {}×{}",
                                info.advance, info.region.pixel_size.0, info.region.pixel_size.1
                            ));
                            if ui.small_button("Remove").clicked() {
                                remove = Some(*c);
                            }
                        });
                    }
                }
            });
        if let Some(c) = remove {
            self.remove_glyph(c);
        }

        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_glyph);
            if ui.button("Rasterize").clicked() {
                if let Some(c) = self.new_glyph.chars().next() {
                    self.add_glyph(c);
                    self.new_glyph.clear();
                }
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_font() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("fonts")
            .join("DejaVuSans.ttf")
    }

    #[test]
    fn rasterizes_and_evicts_glyphs() {
        let mut editor = FontEditor::load(&fixture_font()).unwrap();
        assert!(editor.cached_glyphs().is_empty());

        editor.add_glyph('A');
        assert!(editor.font.glyphs.contains_key(&'A'));
        assert_eq!(editor.cached_glyphs(), vec!['A']);

        assert!(editor.remove_glyph('A'));
        assert!(!editor.remove_glyph('A'));
        assert!(editor.cached_glyphs().is_empty());
    }

    #[test]
    fn reload_clears_glyph_cache() {
        let mut editor = FontEditor::load(&fixture_font()).unwrap();
        editor.add_glyph('B');
        assert!(editor.reload());
        assert!(editor.cached_glyphs().is_empty());
    }
}
