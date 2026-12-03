//! Audio demo: 按 SPACE 播一次,按 L 切循环,按 M 切静音,ESC 退出。

use std::path::PathBuf;
use std::time::Instant;

use bevy_ecs::prelude::*;
use gearx::engine::audio::{audio_init_world, load_sound, AudioManager};

fn main() -> anyhow::Result<()> {
    let mut world = World::new();
    let asset = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/click.ogg");
    let id = {
        let mut schedule = Schedule::default();
        schedule.add_systems(audio_init_world);
        schedule.run(&mut world);
        let mut am = world.resource_mut::<AudioManager>();
        load_sound(&asset, &mut am)?
    };

    println!("audio-demo ready. [SPACE]=play once, [L]=loop, [M]=mute, [ESC]=quit");

    let _looping_handle: Option<gearx::engine::audio::PlayHandle> = None;
    let start = Instant::now();
    loop {
        // Lightweight stdin read for key events (cross-platform; real games
        // would route through winit's `WindowEvent::KeyboardInput`).
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() {
            break;
        }
        match line.trim() {
            " " | "p" => {
                let mut am = world.resource_mut::<AudioManager>();
                am.play(id);
                println!("[{:.2}s] play one-shot", start.elapsed().as_secs_f32());
            }
            "l" | "L" => {
                let h = {
                    let mut am = world.resource_mut::<AudioManager>();
                    am.play_looping(id)
                };
                println!(
                    "[{:.2}s] looping started (handle={})",
                    start.elapsed().as_secs_f32(),
                    h.0
                );
            }
            "m" | "M" => {
                let mut am = world.resource_mut::<AudioManager>();
                let new_state = !am.muted;
                am.set_muted(new_state);
                println!(
                    "[{:.2}s] muted={}",
                    start.elapsed().as_secs_f32(),
                    new_state
                );
            }
            "q" | "Q" | "\u{1b}" => {
                println!("bye");
                break;
            }
            _ => {}
        }
    }
    Ok(())
}
