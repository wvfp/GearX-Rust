use crate::engine::math::{self, Mat4, Vec3};

pub trait Camera {
    fn view_matrix(&self) -> Mat4;
    fn projection_matrix(&self) -> Mat4;
    fn position(&self) -> Vec3;

    fn projection_view_matrix(&self) -> Mat4 {
        self.projection_matrix() * self.view_matrix()
    }
}

#[derive(Clone, Debug)]
pub struct PerspectiveCamera {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for PerspectiveCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 0.0, 3.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov: 60.0_f32.to_radians(),
            aspect: 1280.0 / 720.0,
            near: 0.01,
            far: 100.0,
        }
    }
}

impl PerspectiveCamera {
    pub fn new(position: Vec3, target: Vec3, aspect: f32) -> Self {
        Self {
            position,
            target,
            up: Vec3::Y,
            fov: 60.0_f32.to_radians(),
            aspect,
            near: 0.01,
            far: 100.0,
        }
    }

    pub fn set_aspect(&mut self, aspect: f32) {
        self.aspect = aspect;
    }
}

impl Camera for PerspectiveCamera {
    fn view_matrix(&self) -> Mat4 {
        math::look_at(self.position, self.target, self.up)
    }

    fn projection_matrix(&self) -> Mat4 {
        math::perspective(self.fov, self.aspect, self.near, self.far)
    }

    fn position(&self) -> Vec3 {
        self.position
    }
}

#[derive(Clone, Debug)]
pub struct OrthographicCamera {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for OrthographicCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 0.0, 10.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            left: -5.0,
            right: 5.0,
            bottom: -5.0,
            top: 5.0,
            near: -10.0,
            far: 10.0,
        }
    }
}

impl OrthographicCamera {
    pub fn new(position: Vec3, target: Vec3, size: f32, aspect: f32) -> Self {
        let half = size * 0.5;
        Self {
            position,
            target,
            up: Vec3::Y,
            left: -half * aspect,
            right: half * aspect,
            bottom: -half,
            top: half,
            near: -10.0,
            far: 10.0,
        }
    }
}

impl Camera for OrthographicCamera {
    fn view_matrix(&self) -> Mat4 {
        math::look_at(self.position, self.target, self.up)
    }

    fn projection_matrix(&self) -> Mat4 {
        math::orthographic(
            self.left,
            self.right,
            self.bottom,
            self.top,
            self.near,
            self.far,
        )
    }

    fn position(&self) -> Vec3 {
        self.position
    }
}
