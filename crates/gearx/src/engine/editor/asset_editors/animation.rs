//! E1.11 — `.anim` clip editor: frame list and playback rate.
//!
//! The on-disk `.anim` format is the serde JSON representation of
//! [`AnimationClip`], so the editor round-trips with the runtime type.

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::engine::render::animation::{AnimationClip, LoopMode};

/// Per-window state for an animation clip.
pub struct AnimationEditor {
    pub path: PathBuf,
    pub clip: AnimationClip,
    pub new_frame: String,
    pub error: Option<String>,
}

impl AnimationEditor {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let clip: AnimationClip = serde_json::from_str(&raw)
            .map_err(|e| format!("parse {} as anim JSON: {e}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            clip,
            new_frame: String::new(),
            error: None,
        })
    }

    /// Write the current clip back to `path`. Returns `false` on error.
    pub fn save(&mut self) -> bool {
        let json = match serde_json::to_string_pretty(&self.clip) {
            Ok(json) => json,
            Err(e) => {
                self.error = Some(format!("serialize anim: {e}"));
                return false;
            }
        };
        if let Err(e) = std::fs::write(&self.path, json) {
            self.error = Some(format!("write {}: {e}", self.path.display()));
            return false;
        }
        self.error = None;
        true
    }

    /// Append a frame name. Empty / whitespace-only names are rejected.
    pub fn add_frame(&mut self, name: String) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        self.clip.frame_names.push(name.to_string());
        true
    }

    pub fn remove_frame(&mut self, index: usize) -> bool {
        if index >= self.clip.frame_names.len() {
            return false;
        }
        self.clip.frame_names.remove(index);
        true
    }

    pub fn render(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(self.path.display().to_string());
            ui.label(format!("{} frames", self.clip.frame_names.len()));
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("FPS");
            ui.add(egui::DragValue::new(&mut self.clip.fps).speed(0.1));
        });
        ui.horizontal(|ui| {
            ui.label("Loop");
            egui::ComboBox::from_id_salt(("anim_loop", &self.path))
                .selected_text(format!("{:?}", self.clip.loop_mode))
                .show_ui(ui, |ui| {
                    for mode in [LoopMode::Once, LoopMode::Loop, LoopMode::PingPong] {
                        ui.selectable_value(&mut self.clip.loop_mode, mode, format!("{mode:?}"));
                    }
                });
        });

        ui.separator();
        let mut remove = None;
        egui::ScrollArea::vertical()
            .max_height(200.0)
            .show(ui, |ui| {
                for (index, frame) in self.clip.frame_names.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("#{index}"));
                        ui.label(frame);
                        if ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                    });
                }
            });
        if let Some(index) = remove {
            self.remove_frame(index);
        }

        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.new_frame);
            if ui.button("Add frame").clicked() {
                let name = std::mem::take(&mut self.new_frame);
                self.add_frame(name);
            }
        });

        if ui.button("Save").clicked() {
            self.save();
        }
        if let Some(error) = &self.error {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_clip() -> AnimationClip {
        AnimationClip::new(vec!["idle_0".into(), "idle_1".into()], 8.0, LoopMode::Loop)
    }

    fn write_clip(path: &Path, clip: &AnimationClip) {
        std::fs::write(path, serde_json::to_string(clip).unwrap()).unwrap();
    }

    #[test]
    fn save_and_load_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("idle.anim");
        write_clip(&path, &sample_clip());

        let editor = AnimationEditor::load(&path).unwrap();
        assert_eq!(editor.clip, sample_clip());
    }

    #[test]
    fn add_and_remove_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("idle.anim");
        write_clip(&path, &sample_clip());

        let mut editor = AnimationEditor::load(&path).unwrap();
        assert!(editor.add_frame("  idle_2  ".into()));
        assert!(!editor.add_frame("   ".into()));
        assert_eq!(editor.clip.frame_names.last().unwrap(), "idle_2");

        assert!(editor.remove_frame(0));
        assert_eq!(editor.clip.frame_names, vec!["idle_1", "idle_2"]);
        assert!(!editor.remove_frame(9));
    }
}
