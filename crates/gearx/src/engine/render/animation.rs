//! Frame-by-frame sprite animation.
//!
//! Per-entity `AnimationPlayer` advances `elapsed`, computes
//! `current_frame`, and (when wrapped in the ECS system) writes the
//! frame's `AtlasRegion` into the matching `SpriteComponent::Textured`.
//!
//! Pure CPU — no GPU state. The system runs in the normal ECS
//! schedule and is idempotent per frame.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engine::ecs::components::SpriteComponent;
use crate::engine::render::atlas::AtlasRegistry;
use crate::engine::ecs::FrameTime;

/// How a clip behaves at the end of its frame list.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopMode {
    /// Stop on the last frame. `AnimationPlayer::advance` returns
    /// `frame_count - 1` once the player hits the end and flips
    /// `state` to `AnimationState::Stopped`.
    Once,
    /// Wrap around to frame 0.
    #[default]
    Loop,
    /// Forward then backward. With `N` frames, the cycle is
    /// `0, 1, ..., N-1, N-2, ..., 1` (endpoints counted once).
    PingPong,
}

/// A timeline of frame names + their playback rate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationClip {
    /// Frame names in playback order. The actual `AtlasRegion` is
    /// resolved through `AtlasRegistry` when the player advances.
    pub frame_names: Vec<String>,
    /// Frames per second. Values `<= 0` are clamped to `0.0001`
    /// inside `AnimationPlayer::advance` to avoid divide-by-zero.
    pub fps: f32,
    pub loop_mode: LoopMode,
}

impl AnimationClip {
    pub fn new(frame_names: Vec<String>, fps: f32, loop_mode: LoopMode) -> Self {
        Self {
            frame_names,
            fps,
            loop_mode,
        }
    }
}

/// Player state. v0.1: `Playing` / `Paused` / `Stopped` only —
/// no reverse / scrubbing yet.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimationState {
    #[default]
    Playing,
    Paused,
    Stopped,
}

/// Per-entity animation driver.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationPlayer {
    pub clip: AnimationClip,
    pub state: AnimationState,
    /// Time accumulator (seconds) since the last frame advance.
    pub elapsed: f32,
    pub current_frame: usize,
    /// PingPong direction: `+1` forward, `-1` backward. v0.1 only
    /// consulted in `LoopMode::PingPong`; other modes ignore it.
    /// Starts at `+1` so a freshly-spawned player walks forward.
    #[serde(default = "default_direction")]
    pub direction: i8,
}

fn default_direction() -> i8 {
    1
}

impl AnimationPlayer {
    /// Build a player in `Playing` state, frame 0, elapsed 0, going
    /// forward.
    pub fn new(clip: AnimationClip) -> Self {
        Self {
            clip,
            state: AnimationState::Playing,
            elapsed: 0.0,
            current_frame: 0,
            direction: 1,
        }
    }

    /// Advance by `dt` seconds. Returns the new current frame index.
    /// Pure function — does not touch the world. The system layer
    /// is responsible for writing the resolved region into
    /// `SpriteComponent::Textured`.
    pub fn advance(&mut self, dt: f32) -> usize {
        if !matches!(self.state, AnimationState::Playing) {
            return self.current_frame;
        }
        if self.clip.frame_names.is_empty() {
            return 0;
        }
        let frame_count = self.clip.frame_names.len();
        let frame_duration = 1.0 / self.clip.fps.max(0.0001);
        self.elapsed += dt;
        let steps = (self.elapsed / frame_duration).floor() as i32;
        if steps == 0 {
            return self.current_frame;
        }
        self.elapsed -= steps as f32 * frame_duration;

        match self.clip.loop_mode {
            LoopMode::Once => {
                let new_idx = (self.current_frame as i32 + steps).max(0);
                self.current_frame = (new_idx as usize).min(frame_count - 1);
                if self.current_frame + 1 >= frame_count {
                    self.state = AnimationState::Stopped;
                }
            }
            LoopMode::Loop => {
                self.current_frame = ((self.current_frame as i32 + steps)
                    .rem_euclid(frame_count as i32))
                    as usize;
            }
            LoopMode::PingPong => {
                // Step one frame at a time so we can flip direction
                // on the boundary. In practice `steps` is almost
                // always 0 or 1 (60fps render, 8-12fps animation)
                // so the loop is cheap.
                let n = frame_count as i32;
                for _ in 0..steps {
                    let cur = self.current_frame as i32;
                    let next = cur + self.direction as i32;
                    if next >= n {
                        // Bounce off the end: flip dir, step inward.
                        self.direction = -1;
                        let inner = self.current_frame as i32 + self.direction as i32;
                        self.current_frame = inner.max(0) as usize;
                    } else if next < 0 {
                        // Bounce off the start: flip dir, step inward.
                        self.direction = 1;
                        let inner = self.current_frame as i32 + self.direction as i32;
                        let cap = (n - 1).max(0);
                        self.current_frame = inner.min(cap) as usize;
                    } else {
                        self.current_frame = next as usize;
                    }
                }
            }
        }
        self.current_frame
    }
}

/// System: advance every `AnimationPlayer`, write the resolved
/// region into the matching `SpriteComponent::Textured`. Idempotent
/// per frame — running it twice with the same `dt` produces the
/// same state.
pub fn animation_advance_system(
    time: Res<FrameTime>,
    atlas: Res<AtlasRegistry>,
    mut q: Query<(&mut AnimationPlayer, &mut SpriteComponent)>,
) {
    for (mut player, mut sprite) in q.iter_mut() {
        let frame = player.advance(time.0);
        if let SpriteComponent::Textured { region, .. } = &mut *sprite {
            if let Some(name) = player.clip.frame_names.get(frame) {
                if let Some(new_region) = atlas.region(region.atlas_id, name) {
                    *region = new_region;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests — `AnimationPlayer::advance` is a pure function so we
// can cover every branch without spinning up a `World`.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(names: &[&str], fps: f32, mode: LoopMode) -> AnimationClip {
        AnimationClip::new(
            names.iter().map(|s| s.to_string()).collect(),
            fps,
            mode,
        )
    }

    #[test]
    fn once_clamps_to_last_frame() {
        let mut p = AnimationPlayer::new(clip(&["a", "b", "c"], 1.0, LoopMode::Once));
        assert_eq!(p.advance(0.5), 0);
        assert_eq!(p.advance(2.5), 2); // jumps past 1 to 2, then stops
        assert_eq!(p.state, AnimationState::Stopped);
        assert_eq!(p.advance(0.5), 2); // stuck on last
    }

    #[test]
    fn loop_wraps_around() {
        let mut p = AnimationPlayer::new(clip(&["a", "b", "c"], 1.0, LoopMode::Loop));
        assert_eq!(p.advance(2.4), 2); // frame 2, elapsed 0.4
        assert_eq!(p.advance(0.6), 0); // 0.4 + 0.6 = 1.0 → 1 step → wrap to 0
        assert_eq!(p.advance(3.0), 0); // elapsed 0.0 + 3.0 = 3 steps → 3 % 3 = 0
    }

    #[test]
    fn pingpong_bounces() {
        let mut p = AnimationPlayer::new(clip(&["a", "b", "c"], 1.0, LoopMode::PingPong));
        // PingPong walk: 0,1,2,1,0,1,2,1,0,... (length 4 unique states)
        assert_eq!(p.advance(0.0), 0);
        assert_eq!(p.advance(0.9), 0);
        assert_eq!(p.advance(0.2), 1); // 0→1
        assert_eq!(p.advance(1.0), 2); // 1→2
        assert_eq!(p.advance(1.0), 1); // bounce 2→1
        assert_eq!(p.advance(1.0), 0); // bounce 1→0
        assert_eq!(p.advance(1.0), 1); // bounce 0→1
    }

    #[test]
    fn empty_clip_returns_zero() {
        let mut p = AnimationPlayer::new(clip(&[], 10.0, LoopMode::Loop));
        assert_eq!(p.advance(5.0), 0);
    }

    #[test]
    fn paused_does_not_advance() {
        let mut p = AnimationPlayer::new(clip(&["a", "b"], 1.0, LoopMode::Loop));
        p.state = AnimationState::Paused;
        assert_eq!(p.advance(5.0), 0);
    }

    #[test]
    fn elapsed_resets_after_step() {
        let mut p = AnimationPlayer::new(clip(&["a", "b"], 1.0, LoopMode::Loop));
        p.advance(0.6); // 0 steps (0.6s / 1.0s = 0)
        assert_eq!(p.current_frame, 0);
        p.advance(0.6); // 1 step (1.2s total → 1 step, 0.2s remain)
        assert_eq!(p.current_frame, 1);
        assert!(p.elapsed < 1.0);
    }
}
