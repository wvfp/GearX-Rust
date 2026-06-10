//! E1.1 EditorMode — boot/editor/playing/paused state of the in-engine editor.

/// Current mode of the editor binary.
///
/// Transitions:
/// - `Editor → Playing` via `EditorApp::play()` (F5)
/// - `Playing → Paused` via `EditorApp::pause()` (F6)
/// - `Playing | Paused → Editor` via `EditorApp::stop()` (Esc)
/// - `Paused → Playing` via `EditorApp::play()` (resume)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    /// Default state: chrome + panels visible, no game loop running.
    #[default]
    Editor,
    /// Game loop is running, chrome is hidden (or transparent).
    Playing,
    /// Game loop is suspended; world state preserved.
    Paused,
}

impl EditorMode {
    pub fn is_editor(&self) -> bool {
        matches!(self, EditorMode::Editor)
    }

    pub fn is_playing(&self) -> bool {
        matches!(self, EditorMode::Playing)
    }

    pub fn is_paused(&self) -> bool {
        matches!(self, EditorMode::Paused)
    }

    /// Mode is `Playing` or `Paused` — i.e. the game world is loaded.
    pub fn is_active(&self) -> bool {
        matches!(self, EditorMode::Playing | EditorMode::Paused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_editor() {
        assert_eq!(EditorMode::default(), EditorMode::Editor);
    }

    #[test]
    fn is_helpers() {
        assert!(EditorMode::Editor.is_editor());
        assert!(!EditorMode::Editor.is_playing());
        assert!(!EditorMode::Editor.is_paused());
        assert!(!EditorMode::Editor.is_active());

        assert!(!EditorMode::Playing.is_editor());
        assert!(EditorMode::Playing.is_playing());
        assert!(!EditorMode::Playing.is_paused());
        assert!(EditorMode::Playing.is_active());

        assert!(!EditorMode::Paused.is_editor());
        assert!(!EditorMode::Paused.is_playing());
        assert!(EditorMode::Paused.is_paused());
        assert!(EditorMode::Paused.is_active());
    }
}
