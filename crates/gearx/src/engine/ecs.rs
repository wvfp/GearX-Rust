//! ECS components and systems.
//!
//! Re-exports from the `components` and `systems` submodules. Existing
//! engine code (e.g. `TransformComponent`, `FrameTime`, `rotation_system`)
//! stays at this top level for backward compatibility.

use bevy_ecs::prelude::*;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

pub mod components;
pub mod systems;

// ===== Re-exports of types that were originally in this file =====

pub use components::{
    AabbComponent, AccelerationComponent, LifetimeComponent, NameComponent, VelocityComponent,
};

#[derive(Resource)]
pub struct FrameTime(pub f32);

#[cfg_attr(feature = "editor", derive(bevy_reflect::Reflect))]
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransformComponent {
    // glam 0.33 is not the version bevy_reflect implements `Reflect` for,
    // so these fields are edited through typed setters (see editor inspector).
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub translation: Vec3,
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub rotation: Quat,
    #[cfg_attr(feature = "editor", reflect(ignore))]
    pub scale: Vec3,
}

impl Default for TransformComponent {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl TransformComponent {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraComponent {
    pub camera_type: CameraType,
    /// Aspect ratio (width / height). M2.6: updated automatically
    /// by `GearXEngine`'s resize handler so 2D orthographic cameras
    /// can re-derive their left/right bounds and 3D perspective
    /// cameras can re-derive their projection matrix.
    #[serde(default = "default_aspect")]
    pub aspect: f32,
}

fn default_aspect() -> f32 {
    1280.0 / 720.0
}

impl Default for CameraComponent {
    fn default() -> Self {
        Self {
            camera_type: CameraType::Perspective(PerspectiveParams {
                fov: 60.0_f32.to_radians(),
                near: 0.01,
                far: 100.0,
            }),
            aspect: default_aspect(),
        }
    }
}

impl CameraComponent {
    /// Update the aspect ratio. Call this from the resize handler.
    /// v0.1: stores the value; consumers read `component.aspect` to
    /// build the projection. v0.2 may also re-derive orthographic
    /// left/right here if the ortho params carry a `size` instead of
    /// explicit bounds.
    pub fn set_aspect(&mut self, aspect: f32) {
        self.aspect = aspect.max(0.0001);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CameraType {
    Perspective(PerspectiveParams),
    Orthographic(OrthographicParams),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerspectiveParams {
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrthographicParams {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshComponent {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub vertex_buffer_handle: Option<u64>,
    pub index_buffer_handle: Option<u64>,
}

// ===== Existing demo system (kept here) =====

pub fn rotation_system(time: Res<FrameTime>, mut query: Query<&mut TransformComponent>) {
    for mut transform in query.iter_mut() {
        let angle = time.0 * 0.5;
        transform.rotation = Quat::from_rotation_z(angle) * transform.rotation;
    }
}
