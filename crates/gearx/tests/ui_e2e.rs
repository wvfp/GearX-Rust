//! E2E tests for M2.5 UI framework. CPU-only.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use glam::Vec2;

use gearx::engine::content::text::{TextAlign, TextComponent};
use gearx::engine::ui::{
    compute_anchored_rect, AppState, AppStateMachine, Rect, UiAnchor, UiButton, UiTheme,
};

#[test]
fn anchor_center_places_at_screen_middle() {
    let r = compute_anchored_rect(UiAnchor::Center, Vec2::new(100.0, 50.0), (800.0, 600.0));
    assert_eq!(r.x, 350.0);
    assert_eq!(r.y, 275.0);
    assert_eq!(r.w, 100.0);
    assert_eq!(r.h, 50.0);
}

#[test]
fn anchor_corners_lay_out_at_extremes() {
    // TopLeft: rect top-left is (0, 0), bottom-right is (size).
    let r = compute_anchored_rect(UiAnchor::TopLeft, Vec2::new(80.0, 40.0), (800.0, 600.0));
    assert_eq!(
        r.x, -40.0,
        "TopLeft anchors the *center* of the rect at (0,0)"
    );
    assert_eq!(r.y, -20.0);
    // BottomRight: anchor at (sw, sh).
    let r = compute_anchored_rect(UiAnchor::BottomRight, Vec2::new(80.0, 40.0), (800.0, 600.0));
    assert_eq!(r.x, 760.0);
    assert_eq!(r.y, 580.0);
    // TopCenter: center at (cx, 0).
    let r = compute_anchored_rect(UiAnchor::TopCenter, Vec2::new(80.0, 40.0), (800.0, 600.0));
    assert_eq!(r.x, 360.0);
    assert_eq!(r.y, -20.0);
}

#[test]
fn rect_contains_point() {
    let r = Rect {
        x: 10.0,
        y: 20.0,
        w: 100.0,
        h: 50.0,
    };
    assert!(r.contains(Vec2::new(50.0, 40.0)));
    assert!(!r.contains(Vec2::new(200.0, 40.0)));
    assert!(!r.contains(Vec2::new(50.0, 100.0)));
    // Edge inclusive.
    assert!(r.contains(Vec2::new(10.0, 20.0)));
    assert!(r.contains(Vec2::new(110.0, 70.0)));
}

#[test]
fn app_state_default_starts_at_loading() {
    let sm = AppStateMachine::default();
    assert_eq!(sm.current, AppState::Loading);
    assert!(sm.can_transition("init_done"));
    // From Loading only `init_done` is a valid transition.
    assert!(!sm.can_transition("click_start"));
}

#[test]
fn app_state_transitions_follow_graph() {
    let mut sm = AppStateMachine::default();
    assert_eq!(sm.transition("init_done"), Some(AppState::MainMenu));
    assert_eq!(sm.transition("click_start"), Some(AppState::Playing));
    assert_eq!(sm.transition("click_pause"), Some(AppState::Paused));
    assert_eq!(sm.transition("click_resume"), Some(AppState::Playing));
    assert_eq!(sm.transition("player_died"), Some(AppState::GameOver));
    assert_eq!(sm.transition("click_back"), Some(AppState::MainMenu));
    assert_eq!(
        sm.history,
        vec![
            AppState::Loading,
            AppState::MainMenu,
            AppState::Playing,
            AppState::Paused,
            AppState::Playing,
            AppState::GameOver,
        ]
    );
    // pop_history restores the most recent entry.
    assert_eq!(sm.pop_history(), Some(AppState::GameOver));
    assert_eq!(sm.current, AppState::GameOver);
}

#[test]
fn invalid_transition_returns_none() {
    let mut sm = AppStateMachine::default();
    assert_eq!(sm.transition("click_pause"), None);
    assert_eq!(sm.current, AppState::Loading, "state unchanged");
}

#[test]
fn ui_button_click_callback_executes() {
    let mut world = World::new();
    let counter = Arc::new(AtomicU32::new(0));
    let counter_in = counter.clone();
    let e = world
        .spawn(UiButton {
            text: {
                let mut t = TextComponent::new("Start");
                t.align = TextAlign::Center;
                t
            },
            anchor: UiAnchor::Center,
            size: Vec2::new(120.0, 40.0),
            on_click: Box::new(move |_w: &mut World| {
                counter_in.fetch_add(1, Ordering::SeqCst);
            }),
        })
        .id();

    // Fire the click twice. The naive `world.entity_mut(e).on_click(...)`
    // pattern fails the borrow checker because `EntityMut` holds a
    // mutable borrow of `world` for its whole lifetime, conflicting
    // with the `&mut world` argument to the callback. The workaround:
    //   1. Swap the callback out with a no-op stub, releasing the borrow.
    //   2. Call the taken callback on `&mut world`.
    //   3. Swap the original callback back in.
    for _ in 0..2 {
        let mut cb = {
            let mut em = world.entity_mut(e);
            let mut btn = em
                .get_mut::<UiButton>()
                .expect("UiButton should be present");
            std::mem::replace(&mut btn.on_click, Box::new(|_: &mut World| {}))
        };
        cb(&mut world);
        let mut em = world.entity_mut(e);
        let mut btn = em.get_mut::<UiButton>().unwrap();
        let _ = std::mem::replace(&mut btn.on_click, cb);
    }
    assert_eq!(
        counter.load(Ordering::SeqCst),
        2,
        "click should run callback twice"
    );
}

#[test]
fn ui_theme_default_is_not_panic() {
    let theme = UiTheme::default();
    // Sanity check on a few slots.
    assert_eq!(theme.background.len(), 4);
    assert!(theme.font_size_px > 0.0);
    assert!(theme.padding >= 0.0);
}
