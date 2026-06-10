//! Common game-logic systems.

mod aabb;
mod acceleration;
mod lifetime;
mod velocity;

pub use aabb::aabb_update_system;
pub use acceleration::acceleration_system;
pub use lifetime::lifetime_system;
pub use velocity::velocity_system;
