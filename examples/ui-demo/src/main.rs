//! UI demo: a static main menu with 1 panel + 1 title label + 2
//! buttons (Start / Quit). Each button's `on_click` callback drives
//! the [`AppStateMachine`]. v0.1 prints the menu structure and
//! fires every click to demonstrate state transitions; v0.1b adds
//! the real GPU render.

use bevy_ecs::prelude::*;
use glam::Vec2;

use gearx::engine::content::text::{TextAlign, TextComponent};
use gearx::engine::ui::{AppStateMachine, UiAnchor, UiButton, UiLabel, UiPanel, UiTheme};

fn main() -> anyhow::Result<()> {
    let mut world = World::new();
    world.insert_resource(UiTheme::default());
    world.insert_resource(AppStateMachine::default());
    println!(
        "ui-demo: starting at state = {:?}",
        world.resource::<AppStateMachine>().current
    );

    // Background panel.
    world.spawn(UiPanel {
        anchor: UiAnchor::Center,
        size: Vec2::new(400.0, 300.0),
        background: [0.1, 0.1, 0.15, 0.85],
        children: vec![],
    });

    // Title.
    let mut title_text = TextComponent::new("GearX Demo");
    title_text.align = TextAlign::Center;
    title_text.size_px = 32.0;
    world.spawn(UiLabel {
        text: title_text,
        anchor: UiAnchor::TopCenter,
        size: Vec2::new(300.0, 50.0),
    });

    // Start button.
    let mut start_text = TextComponent::new("Start");
    start_text.align = TextAlign::Center;
    world.spawn(UiButton {
        text: start_text,
        anchor: UiAnchor::Center,
        size: Vec2::new(160.0, 40.0),
        on_click: Box::new(|w: &mut World| {
            let mut sm = w.resource_mut::<AppStateMachine>();
            let new = sm.transition("click_start");
            println!(
                "  [Start clicked] state = {:?} (event returned {:?})",
                sm.current, new
            );
        }),
    });

    // Quit button.
    let mut quit_text = TextComponent::new("Quit");
    quit_text.align = TextAlign::Center;
    world.spawn(UiButton {
        text: quit_text,
        anchor: UiAnchor::BottomCenter,
        size: Vec2::new(160.0, 40.0),
        on_click: Box::new(|w: &mut World| {
            let mut sm = w.resource_mut::<AppStateMachine>();
            // "click_quit" is not in the default transition graph, so
            // this is a no-op — exactly what the plan expected.
            let new = sm.transition("click_quit");
            println!(
                "  [Quit clicked] state = {:?} (event returned {:?})",
                sm.current, new
            );
        }),
    });

    // Boot the state machine: Loading → MainMenu.
    let _ = world
        .resource_mut::<AppStateMachine>()
        .transition("init_done");
    println!(
        "ui-demo: booted to state = {:?}",
        world.resource::<AppStateMachine>().current
    );

    // Iterate the buttons and fire each click once, demonstrating the
    // callback chain. We swap callbacks out (mem::replace) so the
    // borrow on `world` is released before invoking the closure.
    let btn_entities: Vec<_> = world
        .iter_entities()
        .filter(|e| e.get::<UiButton>().is_some())
        .map(|e| e.id())
        .collect();
    println!("ui-demo: spawned 1 panel + 1 label + 2 buttons; simulating clicks:");
    for e in &btn_entities {
        let mut cb = {
            let mut em = world.entity_mut(*e);
            let mut btn = em.get_mut::<UiButton>().unwrap();
            std::mem::replace(&mut btn.on_click, Box::new(|_: &mut World| {}))
        };
        cb(&mut world);
        let mut em = world.entity_mut(*e);
        let mut btn = em.get_mut::<UiButton>().unwrap();
        let _ = std::mem::replace(&mut btn.on_click, cb);
    }

    println!(
        "ui-demo: final state = {:?}",
        world.resource::<AppStateMachine>().current
    );
    Ok(())
}
