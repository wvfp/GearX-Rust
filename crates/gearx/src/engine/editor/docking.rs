//! E1.3 — `egui_dock` layout and tab persistence.
//!
//! Five regions:
//! - left: Agent panel (placeholder until E1.10)
//! - center: Viewport (E1.4)
//! - right: Hierarchy / Inspector / Assets tabs
//! - bottom: Console / Status / Log tabs
//! - top: toolbar / status bar (drawn by `runtime.rs`)
//!
//! Only the selected tab of each dock is persisted (a small JSON file),
//! not the full split tree. That keeps the layout stable even when the
//! tab set changes between runs.

use std::path::{Path, PathBuf};

use egui::{Ui, WidgetText};
use egui_dock::{DockState, NodeIndex, TabIndex, TabViewer};
use serde::{Deserialize, Serialize};

/// Right-hand dock tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RightTab {
    #[default]
    Hierarchy,
    Inspector,
    Assets,
}

impl RightTab {
    pub const ALL: [RightTab; 3] = [Self::Hierarchy, Self::Inspector, Self::Assets];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hierarchy => "Hierarchy",
            Self::Inspector => "Inspector",
            Self::Assets => "Assets",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Hierarchy => 0,
            Self::Inspector => 1,
            Self::Assets => 2,
        }
    }
}

/// Bottom dock tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BottomTab {
    #[default]
    Console,
    Status,
    Log,
}

impl BottomTab {
    pub const ALL: [BottomTab; 3] = [Self::Console, Self::Status, Self::Log];

    pub fn label(self) -> &'static str {
        match self {
            Self::Console => "Console",
            Self::Status => "Status",
            Self::Log => "Log",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Console => 0,
            Self::Status => 1,
            Self::Log => 2,
        }
    }
}

/// Persisted selection of the dock tabs.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabState {
    pub right: RightTab,
    pub bottom: BottomTab,
}

impl TabState {
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).unwrap_or_default())
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        let s = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&s).unwrap_or_default())
    }

    /// Where the editor keeps its tab selection between runs.
    ///
    /// `GEARX_EDITOR_STATE` overrides the location (used by tests and
    /// portable installs); otherwise `<cwd>/.gearx/editor_tabs.json`.
    pub fn default_path() -> PathBuf {
        if let Ok(p) = std::env::var("GEARX_EDITOR_STATE") {
            return PathBuf::from(p);
        }
        std::env::current_dir()
            .unwrap_or_default()
            .join(".gearx")
            .join("editor_tabs.json")
    }
}

/// Runtime dock state for both tab areas.
pub struct Docking {
    pub right: DockState<RightTab>,
    pub bottom: DockState<BottomTab>,
    pub tabs: TabState,
}

impl Docking {
    /// Build both dock states, restoring the previously active tabs.
    pub fn new(tabs: TabState) -> Self {
        let mut right = DockState::new(RightTab::ALL.to_vec());
        let _ = right
            .main_surface_mut()
            .set_active_tab(NodeIndex::root(), TabIndex(tabs.right.index()));

        let mut bottom = DockState::new(BottomTab::ALL.to_vec());
        let _ = bottom
            .main_surface_mut()
            .set_active_tab(NodeIndex::root(), TabIndex(tabs.bottom.index()));

        Self {
            right,
            bottom,
            tabs,
        }
    }

    /// Copy the currently active tabs back into [`Self::tabs`].
    /// Returns `true` when the persisted selection changed.
    pub fn sync_active(&mut self) -> bool {
        let mut changed = false;

        if let Some((_, tab)) = self.right.main_surface_mut().find_active() {
            if self.tabs.right != *tab {
                self.tabs.right = *tab;
                changed = true;
            }
        }
        if let Some((_, tab)) = self.bottom.main_surface_mut().find_active() {
            if self.tabs.bottom != *tab {
                self.tabs.bottom = *tab;
                changed = true;
            }
        }

        changed
    }
}

/// Renders the right-hand tabs. Panels land in E1.5–E1.7.
///
/// Holds the editor scene world and selection so the panels can read
/// and mutate editor state (e.g. Hierarchy selection / Delete).
pub struct RightTabViewer<'a> {
    pub world: &'a mut bevy_ecs::prelude::World,
    pub selection: &'a mut crate::engine::editor::selection::SelectionResource,
    pub assets: &'a mut crate::engine::editor::chrome::asset_browser::AssetPanelState,
    pub commands: &'a mut crate::engine::editor::commands::CommandStack,
}

impl TabViewer for RightTabViewer<'_> {
    type Tab = RightTab;

    fn title(&mut self, tab: &mut RightTab) -> WidgetText {
        tab.label().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut RightTab) {
        // The dock tab bar already shows the title; avoid repeating it.
        ui.add_space(2.0);
        match tab {
            RightTab::Hierarchy => {
                crate::engine::editor::chrome::hierarchy::render_hierarchy(
                    ui,
                    self.world,
                    self.selection,
                    self.commands,
                );
            }
            RightTab::Inspector => {
                crate::engine::editor::chrome::inspector::render_inspector(
                    ui,
                    self.world,
                    self.selection,
                );
            }
            RightTab::Assets => {
                crate::engine::editor::chrome::asset_browser::render_assets(ui, self.assets);
            }
        }
    }

    fn is_closeable(&self, _tab: &RightTab) -> bool {
        false
    }
}

/// Renders the bottom tabs.
pub struct BottomTabViewer;

impl TabViewer for BottomTabViewer {
    type Tab = BottomTab;

    fn title(&mut self, tab: &mut BottomTab) -> WidgetText {
        tab.label().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut BottomTab) {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match tab {
                BottomTab::Console => {
                    ui.weak("Editor console (E1.10).");
                }
                BottomTab::Status => {
                    ui.weak("Frame / mode / viewport status.");
                }
                BottomTab::Log => {
                    ui.weak("Tracing output will be mirrored here.");
                }
            });
    }

    fn is_closeable(&self, _tab: &BottomTab) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_tab_default_is_hierarchy() {
        assert_eq!(RightTab::default(), RightTab::Hierarchy);
    }

    #[test]
    fn bottom_tab_default_is_console() {
        assert_eq!(BottomTab::default(), BottomTab::Console);
    }

    #[test]
    fn tab_state_roundtrip() {
        let state = TabState {
            right: RightTab::Inspector,
            bottom: BottomTab::Log,
        };
        let json = serde_json::to_string(&state).unwrap();
        let decoded: TabState = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, state);
    }

    #[test]
    fn tab_state_saves_to_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tabs.json");
        let state = TabState {
            right: RightTab::Assets,
            bottom: BottomTab::Status,
        };
        state.save(&path).unwrap();
        let loaded = TabState::load(&path).unwrap();
        assert_eq!(loaded, state);
    }

    #[test]
    fn docking_restores_active_tabs() {
        let tabs = TabState {
            right: RightTab::Assets,
            bottom: BottomTab::Log,
        };
        let mut docking = Docking::new(tabs);
        let (_, active) = docking.right.main_surface_mut().find_active().unwrap();
        assert_eq!(*active, RightTab::Assets);
        let (_, active) = docking.bottom.main_surface_mut().find_active().unwrap();
        assert_eq!(*active, BottomTab::Log);
    }

    #[test]
    fn sync_active_detects_selection_change() {
        let mut docking = Docking::new(TabState::default());
        let _ = docking
            .right
            .main_surface_mut()
            .set_active_tab(NodeIndex::root(), TabIndex(1));
        assert!(docking.sync_active());
        assert_eq!(docking.tabs.right, RightTab::Inspector);
        assert!(!docking.sync_active());
    }
}
