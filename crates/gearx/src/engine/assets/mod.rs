//! Engine-level asset loading.

mod gltf_loader;
mod vertex;

pub use gltf_loader::{
    parse_gltf, GltfLoader, LoadedGltf, LoadedMaterial, LoadedMesh, ParsedGltf, ParsedMaterial,
    ParsedMesh, ParsedTexture,
};
pub use vertex::PbrVertex;
