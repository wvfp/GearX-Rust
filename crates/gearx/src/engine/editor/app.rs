//! E1.1 EditorApp — top-level state machine of the editor binary.
//!
//! Owns the current [`EditorMode`] and a quit flag. The main loop calls
//! `play() / pause() / stop() / quit()` to transition; it inspects
//! `mode()` and `should_quit()` to drive egui panels and the game loop.

use super::mode::EditorMode;

/// Top-level state of the editor binary.
///
/// Created once at boot. The main loop reads [`Self::mode`] every frame to
/// decide whether to render editor chrome (Editor) or run the game world
/// (Playing / Paused). The main loop exits when [`Self::should_quit`] is true.
#[derive(Debug, Clone)]
pub struct EditorApp {
    mode: EditorMode,
    should_quit: bool,
}

impl EditorApp {
    /// New editor app, defaulting to `Editor` mode (chrome visible, no game loop).
    pub fn new() -> Self {
        Self {
            mode: EditorMode::Editor,
            should_quit: false,
        }
    }

    /// Current mode.
    pub fn mode(&self) -> EditorMode {
        self.mode
    }

    /// Whether the main loop should exit.
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Enter `Playing` mode. No-op if not in `Editor` or `Paused` (idempotent
    /// re-entry is allowed to support resume from Paused).
    pub fn play(&mut self) {
        if !self.mode.is_playing() {
            self.mode = EditorMode::Playing;
        }
    }

    /// Enter `Paused` mode from `Playing`. No-op from `Editor` (nothing to pause).
    pub fn pause(&mut self) {
        if self.mode.is_playing() {
            self.mode = EditorMode::Paused;
        }
    }

    /// Return to `Editor` mode. No-op if already in `Editor`.
    pub fn stop(&mut self) {
        if self.mode.is_active() {
            self.mode = EditorMode::Editor;
        }
    }

    /// Mark the binary for graceful shutdown. The main loop will exit
    /// after the current frame.
    pub fn quit(&mut self) {
        self.should_quit = true;
    }
}

impl Default for EditorApp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_in_editor_mode() {
        let app = EditorApp::new();
        assert_eq!(app.mode(), EditorMode::Editor);
        assert!(!app.should_quit());
    }

    #[test]
    fn play_transitions_to_playing() {
        let mut app = EditorApp::new();
        app.play();
        assert_eq!(app.mode(), EditorMode::Playing);
    }

    #[test]
    fn pause_from_playing() {
        let mut app = EditorApp::new();
        app.play();
        app.pause();
        assert_eq!(app.mode(), EditorMode::Paused);
    }

    #[test]
    fn stop_from_playing_returns_to_editor() {
        let mut app = EditorApp::new();
        app.play();
        app.stop();
        assert_eq!(app.mode(), EditorMode::Editor);
    }

    #[test]
    fn stop_from_paused_returns_to_editor() {
        let mut app = EditorApp::new();
        app.play();
        app.pause();
        app.stop();
        assert_eq!(app.mode(), EditorMode::Editor);
    }

    #[test]
    fn play_resume_from_paused() {
        let mut app = EditorApp::new();
        app.play();
        app.pause();
        app.play();
        assert_eq!(app.mode(), EditorMode::Playing);
    }

    #[test]
    fn pause_from_editor_is_noop() {
        let mut app = EditorApp::new();
        app.pause();
        assert_eq!(app.mode(), EditorMode::Editor);
    }

    #[test]
    fn stop_from_editor_is_noop() {
        let mut app = EditorApp::new();
        app.stop();
        assert_eq!(app.mode(), EditorMode::Editor);
    }

    #[test]
    fn quit_sets_flag() {
        let mut app = EditorApp::new();
        assert!(!app.should_quit());
        app.quit();
        assert!(app.should_quit());
    }
}
