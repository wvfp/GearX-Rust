use bevy_ecs::prelude::*;
use glam::{Mat4, Quat, Vec3};

#[derive(Resource)]
pub struct FrameTime(pub f32);

#[derive(Component, Clone, Debug)]
pub struct TransformComponent {
    pub translation: Vec3,
    pub rotation: Quat,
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

#[derive(Component, Clone, Debug)]
pub struct CameraComponent {
    pub camera_type: CameraType,
}

impl Default for CameraComponent {
    fn default() -> Self {
        Self {
            camera_type: CameraType::Perspective(PerspectiveParams {
                fov: 60.0_f32.to_radians(),
                near: 0.01,
                far: 100.0,
            }),
        }
    }
}

#[derive(Clone, Debug)]
pub enum CameraType {
    Perspective(PerspectiveParams),
    Orthographic(OrthographicParams),
}

#[derive(Clone, Debug)]
pub struct PerspectiveParams {
    pub fov: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Debug)]
pub struct OrthographicParams {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Component, Clone, Debug)]
pub struct MeshComponent {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub vertex_buffer_handle: Option<u64>,
    pub index_buffer_handle: Option<u64>,
}

impl Default for MeshComponent {
    fn default() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
            vertex_buffer_handle: None,
            index_buffer_handle: None,
        }
    }
}

pub fn rotation_system(time: Res<FrameTime>, mut query: Query<&mut TransformComponent>) {
    for mut transform in query.iter_mut() {
        let angle = time.0 * 0.5;
        transform.rotation = Quat::from_rotation_z(angle) * transform.rotation;
    }
}