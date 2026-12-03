#![cfg(feature = "editor")]

//! E1.1 editor_e2e — integration tests for the in-engine editor state machine.
//!
//! Plan E1.1 验收: 4 e2e tests covering boot / mode flag / state transitions / quit.

use gearx::engine::editor::{app::EditorApp, mode::EditorMode};

#[test]
fn editor_app_starts_in_editor_mode() {
    let app = EditorApp::new();
    assert_eq!(app.mode(), EditorMode::Editor);
    assert!(!app.should_quit());
}

#[test]
fn play_flag_transitions_to_playing() {
    // 模拟 main() 的 arg 解析: --play 触发 play()
    let args = [
        "gearx".to_string(),
        "--play".to_string(),
        "foo.ron".to_string(),
    ];
    let play_scene = args
        .iter()
        .position(|a| a == "--play")
        .and_then(|i| args.get(i + 1).cloned());
    assert_eq!(play_scene.as_deref(), Some("foo.ron"));

    let mut app = EditorApp::new();
    if play_scene.is_some() {
        app.play();
    }
    assert_eq!(app.mode(), EditorMode::Playing);
}

#[test]
fn no_flag_stays_in_editor() {
    let args = ["gearx".to_string()];
    let play_scene = args
        .iter()
        .position(|a| a == "--play")
        .and_then(|i| args.get(i + 1).cloned());
    assert!(play_scene.is_none());

    let mut app = EditorApp::new();
    if play_scene.is_some() {
        app.play();
    }
    assert_eq!(app.mode(), EditorMode::Editor);
}

#[test]
fn full_state_machine_roundtrip() {
    // 验证完整生命周期: Editor → Playing → Paused → Playing → Editor → quit
    let mut app = EditorApp::new();
    assert_eq!(app.mode(), EditorMode::Editor);

    app.play();
    assert_eq!(app.mode(), EditorMode::Playing);

    app.pause();
    assert_eq!(app.mode(), EditorMode::Paused);

    app.play();
    assert_eq!(app.mode(), EditorMode::Playing);

    app.stop();
    assert_eq!(app.mode(), EditorMode::Editor);

    app.quit();
    assert!(app.should_quit());
}
