use anyhow::{anyhow, Result};
use std::path::Path;

use crate::engine::assets::PbrVertex;
use crate::engine::render::Texture;

// ============== Parsed (CPU, no GPU) ==============

#[derive(Debug, Clone)]
pub struct ParsedMesh {
    pub name: String,
    pub vertices: Vec<PbrVertex>,
    pub indices: Vec<u32>,
    pub material_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ParsedMaterial {
    pub name: String,
    pub base_color_factor: [f32; 4],
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub base_color_texture_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ParsedTexture {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
pub struct ParsedGltf {
    pub name: String,
    pub meshes: Vec<ParsedMesh>,
    pub materials: Vec<ParsedMaterial>,
    pub textures: Vec<ParsedTexture>,
}

// ============== Loaded (GPU) ==============

#[derive(Debug, Clone)]
pub struct LoadedMesh {
    pub name: String,
    pub vertices: Vec<PbrVertex>,
    pub indices: Vec<u32>,
    pub material_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct LoadedMaterial {
    pub name: String,
    pub base_color_factor: [f32; 4],
    pub metallic_factor: f32,
    pub roughness_factor: f32,
    pub base_color_texture_index: Option<usize>,
}

pub struct LoadedGltf {
    pub name: String,
    pub meshes: Vec<LoadedMesh>,
    pub materials: Vec<LoadedMaterial>,
    pub textures: Vec<Texture>,
}

impl std::fmt::Debug for LoadedGltf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedGltf")
            .field("name", &self.name)
            .field("meshes", &self.meshes)
            .field("materials", &self.materials)
            .field("textures", &self.textures.len())
            .finish()
    }
}

// ============== Loader (entry points) ==============

pub fn parse_gltf(name: &str, bytes: &[u8]) -> Result<ParsedGltf> {
    let _ = (name, bytes);
    Err(anyhow!("not implemented"))
}

pub struct GltfLoader<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
}

impl<'a> GltfLoader<'a> {
    pub fn new(device: &'a wgpu::Device, queue: &'a wgpu::Queue) -> Self {
        Self { device, queue }
    }

    pub fn load(&self, path: impl AsRef<Path>) -> Result<LoadedGltf> {
        let bytes = std::fs::read(path.as_ref())?;
        let name = path
            .as_ref()
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gltf")
            .to_string();
        self.load_from_slice(&name, &bytes)
    }

    pub fn load_from_slice(&self, name: &str, bytes: &[u8]) -> Result<LoadedGltf> {
        let parsed = parse_gltf(name, bytes)?;
        self.build(parsed)
    }

    fn build(&self, parsed: ParsedGltf) -> Result<LoadedGltf> {
        let mut textures: Vec<Texture> = Vec::with_capacity(parsed.textures.len());
        for t in parsed.textures {
            textures.push(Texture::from_bytes(
                self.device,
                self.queue,
                &parsed.name,
                &t.bytes,
            )?);
        }
        Ok(LoadedGltf {
            name: parsed.name,
            meshes: parsed
                .meshes
                .into_iter()
                .map(|m| LoadedMesh {
                    name: m.name,
                    vertices: m.vertices,
                    indices: m.indices,
                    material_index: m.material_index,
                })
                .collect(),
            materials: parsed
                .materials
                .into_iter()
                .map(|m| LoadedMaterial {
                    name: m.name,
                    base_color_factor: m.base_color_factor,
                    metallic_factor: m.metallic_factor,
                    roughness_factor: m.roughness_factor,
                    base_color_texture_index: m.base_color_texture_index,
                })
                .collect(),
            textures,
        })
    }
}
