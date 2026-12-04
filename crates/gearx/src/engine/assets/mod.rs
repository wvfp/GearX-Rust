//! Engine-level asset loading.

mod gltf_loader;
mod project;
mod server;
mod vertex;

pub use gltf_loader::{
    parse_gltf, GltfLoader, LoadedGltf, LoadedMaterial, LoadedMesh, ParsedGltf, ParsedMaterial,
    ParsedMesh, ParsedTexture,
};
pub use project::ProjectConfig;
pub use server::{AssetData, AssetEvent, AssetId, AssetKind, AssetServer, AssetState, ImageAsset};
pub use vertex::PbrVertex;
