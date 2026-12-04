//! E1.11 — tilemap asset editor.
//!
//! Loads a `.tmap` file, paints tile ids into the selected layer, and
//! saves back using the engine's `.tmap` schema.

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::engine::content::tilemap::{load_tilemap, save_tilemap, Tile, Tilemap};

/// Editing state for one `.tmap` window.
pub struct TilemapEditor {
    pub path: PathBuf,
    pub tilemap: Tilemap,
    pub selected_layer: usize,
    pub brush_id: u32,
    pub brush_solid: bool,
    pub error: Option<String>,
}

impl TilemapEditor {
    pub fn load(path: &Path) -> Result<Self, String> {
        let tilemap = load_tilemap(path).map_err(|e| format!("load {}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            tilemap,
            selected_layer: 0,
            brush_id: 1,
            brush_solid: false,
            error: None,
        })
    }

    /// Paint the current brush at `(x, y)` on the selected layer.
    pub fn paint(&mut self, x: u32, y: u32) -> bool {
        let Some(layer) = self.tilemap.layers.get_mut(self.selected_layer) else {
            return false;
        };
        let tile = if self.brush_solid {
            Tile::solid_with_id(self.brush_id)
        } else {
            Tile::new(self.brush_id)
        };
        layer.set(x, y, tile);
        true
    }

    /// Write the edited map back to `path`.
    pub fn save(&mut self) -> Result<(), String> {
        save_tilemap(&self.path, &self.tilemap)
            .map_err(|e| format!("save {}: {e}", self.path.display()))?;
        self.error = None;
        Ok(())
    }

    /// Reload from disk, dropping unsaved edits.
    pub fn reload(&mut self) -> Result<(), String> {
        let reloaded = Self::load(&self.path)?;
        self.tilemap = reloaded.tilemap;
        self.selected_layer = self
            .selected_layer
            .min(self.tilemap.layers.len().saturating_sub(1));
        self.error = None;
        Ok(())
    }

    pub fn render(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(self.path.display().to_string());
            if ui.button("Save").clicked() {
                if let Err(error) = self.save() {
                    self.error = Some(error);
                }
            }
            if ui.button("Reload").clicked() {
                if let Err(error) = self.reload() {
                    self.error = Some(error);
                }
            }
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Layer");
            let layer_count = self.tilemap.layers.len();
            if layer_count > 1 {
                egui::ComboBox::from_id_salt("tilemap_layer")
                    .selected_text(format!("{}", self.selected_layer))
                    .show_ui(ui, |ui| {
                        for index in 0..layer_count {
                            ui.selectable_value(&mut self.selected_layer, index, index.to_string());
                        }
                    });
            } else {
                ui.label(format!(
                    "{}/{}",
                    self.selected_layer.min(layer_count.saturating_sub(1)),
                    layer_count
                ));
            }
            ui.separator();
            ui.label("Brush id");
            ui.add(egui::DragValue::new(&mut self.brush_id));
            ui.checkbox(&mut self.brush_solid, "solid");
        });
        ui.separator();

        let dimensions = self
            .tilemap
            .layers
            .get(self.selected_layer)
            .map(|layer| (layer.width.min(40), layer.height.min(40)));
        let Some((width, height)) = dimensions else {
            ui.label("No layers in this tilemap.");
            return;
        };

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for y in 0..height {
                    ui.horizontal(|ui| {
                        for x in 0..width {
                            let label = self
                                .tilemap
                                .layers
                                .get(self.selected_layer)
                                .and_then(|layer| layer.get(x, y))
                                .map(|tile| tile.id)
                                .unwrap_or(0);
                            let text = if label == 0 {
                                ".".to_owned()
                            } else {
                                label.to_string()
                            };
                            if ui
                                .add(egui::Button::new(text).min_size(egui::vec2(20.0, 20.0)))
                                .clicked()
                            {
                                self.paint(x, y);
                            }
                        }
                    });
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
    use crate::engine::content::tilemap::{TileLayer, Tilemap};
    use crate::engine::render::atlas::AtlasId;

    fn temp_map() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("level.tmap");
        let mut tilemap = Tilemap::new("level", AtlasId(0), 1.0);
        tilemap.add_layer(TileLayer::new(4, 3));
        save_tilemap(&path, &tilemap).unwrap();
        (tmp, path)
    }

    #[test]
    fn paint_adds_and_overwrites_tiles() {
        let (_tmp, path) = temp_map();
        let mut editor = TilemapEditor::load(&path).unwrap();

        editor.brush_id = 5;
        assert!(editor.paint(1, 1));
        assert_eq!(editor.tilemap.layers[0].get(1, 1).unwrap().id, 5);

        editor.brush_id = 9;
        assert!(editor.paint(1, 1));
        assert_eq!(editor.tilemap.layers[0].get(1, 1).unwrap().id, 9);
    }

    #[test]
    fn save_persists_painted_tiles() {
        let (_tmp, path) = temp_map();
        let mut editor = TilemapEditor::load(&path).unwrap();
        editor.brush_id = 7;
        editor.paint(2, 0);
        editor.save().unwrap();

        let reloaded = TilemapEditor::load(&path).unwrap();
        assert_eq!(reloaded.tilemap.layers[0].get(2, 0).unwrap().id, 7);
    }
}
