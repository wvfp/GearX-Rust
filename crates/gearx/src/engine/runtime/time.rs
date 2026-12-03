//! Frame clock owned by the runtime.

use std::time::Instant;

use bevy_ecs::prelude::Resource;

/// Engine-wide clock. `delta_time` is the wall-clock delta of the last
/// frame; `fixed_delta_time` is the timestep used by `FixedUpdate`.
#[derive(Resource, Debug)]
pub struct EngineTime {
    pub delta_time: f32,
    pub elapsed_time: f32,
    pub frame_count: u64,
    pub fps: f32,
    pub fixed_delta_time: f32,
    /// How many `FixedUpdate` steps ran during the last frame.
    pub fixed_steps_this_frame: u32,
    frame_start: Instant,
    fps_timer: Instant,
    fps_frame_count: u64,
}

impl Default for EngineTime {
    fn default() -> Self {
        Self::new(1.0 / 60.0)
    }
}

impl EngineTime {
    pub fn new(fixed_delta_time: f32) -> Self {
        let now = Instant::now();
        Self {
            delta_time: 0.0,
            elapsed_time: 0.0,
            frame_count: 0,
            fps: 0.0,
            fixed_delta_time,
            fixed_steps_this_frame: 0,
            frame_start: now,
            fps_timer: now,
            fps_frame_count: 0,
        }
    }

    /// Measure wall-clock delta since the previous call and advance the clock.
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now.duration_since(self.frame_start).as_secs_f32();
        self.frame_start = now;
        self.advance(dt);
        dt
    }

    /// Advance the clock with an explicit delta (deterministic / headless).
    pub fn advance(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.delta_time = dt;
        self.elapsed_time += dt;
        self.frame_count += 1;
        self.fps_frame_count += 1;

        let now = Instant::now();
        if now.duration_since(self.fps_timer) >= std::time::Duration::from_secs(1) {
            self.fps = self.fps_frame_count as f32;
            self.fps_frame_count = 0;
            self.fps_timer = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advance_accumulates_elapsed_and_frames() {
        let mut t = EngineTime::new(1.0 / 60.0);
        t.advance(0.25);
        t.advance(0.5);
        assert_eq!(t.frame_count, 2);
        assert!((t.elapsed_time - 0.75).abs() < 1e-6);
        assert_eq!(t.delta_time, 0.5);
    }

    #[test]
    fn negative_delta_is_clamped() {
        let mut t = EngineTime::new(1.0 / 60.0);
        t.advance(-1.0);
        assert_eq!(t.delta_time, 0.0);
        assert_eq!(t.elapsed_time, 0.0);
    }
}
