//! E1.11 — sprite sheet editor: crop region and grid slicing.

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::engine::render::atlas::{AtlasId, AtlasRegion};

/// Pixel-space crop rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Per-window state for a sprite sheet.
pub struct SpriteEditor {
    pub path: PathBuf,
    pub image_size: (u32, u32),
    pub crop: PixelRect,
    pub slice_cols: u32,
    pub slice_rows: u32,
    pub slices: Vec<AtlasRegion>,
    pub atlas_id: u32,
    pub error: Option<String>,
}

impl SpriteEditor {
    pub fn load(path: &Path) -> Result<Self, String> {
        let image_size =
            image::image_dimensions(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            image_size,
            crop: PixelRect {
                x: 0,
                y: 0,
                width: image_size.0,
                height: image_size.1,
            },
            slice_cols: 1,
            slice_rows: 1,
            slices: Vec::new(),
            atlas_id: 0,
            error: None,
        })
    }

    /// Current crop rectangle as an `AtlasRegion` (UV + pixel size).
    pub fn crop_region(&self) -> AtlasRegion {
        pixel_region(
            self.image_size,
            self.crop.x,
            self.crop.y,
            self.crop.width,
            self.crop.height,
            self.atlas_id,
        )
    }

    /// Recompute the slice grid over the whole image.
    pub fn slice(&mut self) -> Vec<AtlasRegion> {
        let cols = self.slice_cols.max(1);
        let rows = self.slice_rows.max(1);
        let (width, height) = self.image_size;
        let cell_w = width / cols;
        let cell_h = height / rows;

        let mut slices = Vec::with_capacity((cols * rows) as usize);
        if cell_w == 0 || cell_h == 0 {
            self.error = Some("slice grid is larger than the image".into());
            self.slices.clear();
            return Vec::new();
        }
        for row in 0..rows {
            for col in 0..cols {
                slices.push(pixel_region(
                    self.image_size,
                    col * cell_w,
                    row * cell_h,
                    cell_w,
                    cell_h,
                    self.atlas_id,
                ));
            }
        }
        self.error = None;
        self.slices = slices.clone();
        slices
    }

    pub fn render(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(self.path.display().to_string());
            ui.label(format!("{}×{} px", self.image_size.0, self.image_size.1));
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Crop");
            ui.add(egui::DragValue::new(&mut self.crop.x).prefix("x "));
            ui.add(egui::DragValue::new(&mut self.crop.y).prefix("y "));
            ui.add(egui::DragValue::new(&mut self.crop.width).prefix("w "));
            ui.add(egui::DragValue::new(&mut self.crop.height).prefix("h "));
        });
        let region = self.crop_region();
        ui.label(format!("uv {:?}", region.uv_rect));

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Slice");
            ui.add(egui::DragValue::new(&mut self.slice_cols).prefix("cols "));
            ui.add(egui::DragValue::new(&mut self.slice_rows).prefix("rows "));
            if ui.button("Generate").clicked() {
                self.slice();
            }
        });
        if !self.slices.is_empty() {
            ui.label(format!("{} slices", self.slices.len()));
            egui::ScrollArea::vertical()
                .max_height(160.0)
                .show(ui, |ui| {
                    for (index, slice) in self.slices.iter().enumerate() {
                        ui.label(format!(
                            "#{index}  uv [{:.3}, {:.3}, {:.3}, {:.3}]  {}×{}",
                            slice.uv_rect[0],
                            slice.uv_rect[1],
                            slice.uv_rect[2],
                            slice.uv_rect[3],
                            slice.pixel_size.0,
                            slice.pixel_size.1
                        ));
                    }
                });
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
    }
}

fn pixel_region(
    image_size: (u32, u32),
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    atlas_id: u32,
) -> AtlasRegion {
    let image_w = image_size.0.max(1) as f32;
    let image_h = image_size.1.max(1) as f32;
    let u0 = x as f32 / image_w;
    let v0 = y as f32 / image_h;
    let u1 = (x + width) as f32 / image_w;
    let v1 = (y + height) as f32 / image_h;
    AtlasRegion {
        atlas_id: AtlasId(atlas_id),
        uv_rect: [u0, v0, u1, v1],
        pixel_size: (width, height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, width: u32, height: u32) {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 255]));
        image.save(path).unwrap();
    }

    #[test]
    fn crop_maps_pixels_to_uv() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sheet.png");
        write_png(&path, 64, 32);

        let mut editor = SpriteEditor::load(&path).unwrap();
        editor.crop = PixelRect {
            x: 16,
            y: 8,
            width: 32,
            height: 16,
        };

        let region = editor.crop_region();
        assert_eq!(region.uv_rect, [0.25, 0.25, 0.75, 0.75]);
        assert_eq!(region.pixel_size, (32, 16));
    }

    #[test]
    fn slice_generates_grid_regions() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sheet.png");
        write_png(&path, 64, 32);

        let mut editor = SpriteEditor::load(&path).unwrap();
        editor.slice_cols = 2;
        editor.slice_rows = 2;
        let slices = editor.slice();

        assert_eq!(slices.len(), 4);
        assert_eq!(slices[0].uv_rect, [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(slices[0].pixel_size, (32, 16));
        assert_eq!(slices[3].uv_rect, [0.5, 0.5, 1.0, 1.0]);
    }
}
