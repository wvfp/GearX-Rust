//! Scene serialization types.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::engine::ecs::components::SpriteComponent;
use crate::engine::ecs::{
    AabbComponent, AccelerationComponent, CameraComponent, LifetimeComponent, NameComponent,
    TransformComponent, VelocityComponent,
};

/// Current on-disk format version. Bump when the schema changes in a
/// breaking way; minor additions should be backward-compatible.
/// v3 dropped the 3D `Mesh` component (v2 files are migrated on load).
pub const SCENE_FORMAT_VERSION: u32 = 3;

/// A serialized snapshot of an `ecs::World`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scene {
    /// Schema version. v0.1 always writes `1`.
    pub version: u32,
    /// Human-readable scene name (e.g. "main", "level_01").
    pub name: String,
    /// All entities in spawn order.
    pub entities: Vec<EntityData>,
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: SCENE_FORMAT_VERSION,
            name: name.into(),
            entities: Vec::new(),
        }
    }
}

/// One entity's worth of components. The `components` vec preserves
/// insertion order; v0.1 does not require a specific order on read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct EntityData {
    pub components: Vec<ComponentEntry>,
}

/// Tagged union of all serializable components. RON's `#[serde(tag = "type", content = "value")]`
/// gives us a clean `ComponentEntry::Transform(...)` form like
/// `(type: "Transform", value: (translation: ...))`.
/// Legacy v2 3D mesh payload.
///
/// Kept only so scenes written before v3 can still be deserialized; the
/// `v2 → v3` migrator drops these entries. Saving never produces this
/// component.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LegacyMesh {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub vertex_buffer_handle: Option<u64>,
    pub index_buffer_handle: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "value")]
pub enum ComponentEntry {
    Transform(TransformComponent),
    Velocity(VelocityComponent),
    Acceleration(AccelerationComponent),
    Lifetime(LifetimeComponent),
    Aabb(AabbComponent),
    Name(NameComponent),
    /// Legacy 3D mesh from v2 scenes; removed by the v2 → v3 migrator.
    Mesh(LegacyMesh),
    Camera(CameraComponent),
    Sprite(SpriteComponent),
}

#[derive(Debug, Error)]
pub enum SceneError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("ron decode: {0}")]
    RonDecode(#[from] ron::de::SpannedError),
    #[error("ron encode: {0}")]
    RonEncode(String),
    #[error("scene version {found} is not supported (max supported: {max})")]
    UnsupportedVersion { found: u32, max: u32 },
}

impl From<ron::Error> for SceneError {
    fn from(e: ron::Error) -> Self {
        SceneError::RonEncode(e.to_string())
    }
}
