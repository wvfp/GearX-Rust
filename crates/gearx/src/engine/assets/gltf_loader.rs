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
    let (gltf_doc, buffers, _images) = gltf::import_slice(bytes)
        .map_err(|e| anyhow!("gltf import failed: {e}"))?;

    let mut textures = Vec::new();
    for img in gltf_doc.images() {
        let (bytes, mime) = match img.source() {
            gltf::image::Source::Uri { uri, .. } => {
                // gltf crate's import_slice already inlines data URIs, so
                // a URI here would be a separate file (we don't support
                // external .bin or .png refs in v0.1).
                return Err(anyhow!("external image URI `{uri}` not supported"));
            }
            gltf::image::Source::View { view, mime_type } => {
                let buf = &buffers[view.buffer().index()];
                let start = view.offset();
                let end = start + view.length();
                let bytes = buf[start..end].to_vec();
                (bytes, mime_type.to_string())
            }
        };
        textures.push(ParsedTexture { mime, bytes });
    }

    let mut materials = Vec::new();
    for mat in gltf_doc.materials() {
        let pbr = mat.pbr_metallic_roughness();
        let base_color = pbr.base_color_factor();
        let base_color_factor = [
            base_color[0],
            base_color[1],
            base_color[2],
            base_color[3],
        ];
        let base_color_texture_index = pbr
            .base_color_texture()
            .map(|info| info.texture().index());
        materials.push(ParsedMaterial {
            name: mat.name().unwrap_or("").to_string(),
            base_color_factor,
            metallic_factor: pbr.metallic_factor(),
            roughness_factor: pbr.roughness_factor(),
            base_color_texture_index,
        });
    }

    let mut meshes = Vec::new();
    for mesh in gltf_doc.meshes() {
        let mesh_name = mesh.name().unwrap_or("").to_string();
        for prim in mesh.primitives() {
            let reader = prim.reader(|buf| Some(&buffers[buf.index()]));

            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .ok_or_else(|| anyhow!("primitive has no POSITION attribute"))?
                .collect();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .ok_or_else(|| anyhow!("primitive has no NORMAL attribute"))?
                .collect();
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .ok_or_else(|| anyhow!("primitive has no TEXCOORD_0 attribute"))?
                .into_f32()
                .collect();

            if positions.len() != normals.len() || positions.len() != uvs.len() {
                return Err(anyhow!(
                    "attribute length mismatch: pos={} norm={} uv={}",
                    positions.len(),
                    normals.len(),
                    uvs.len()
                ));
            }

            let vertices: Vec<PbrVertex> = positions
                .into_iter()
                .zip(normals)
                .zip(uvs)
                .map(|((p, n), u)| PbrVertex {
                    position: p,
                    normal: n,
                    uv: u,
                })
                .collect();

            let indices: Vec<u32> = reader
                .read_indices()
                .ok_or_else(|| anyhow!("primitive has no indices"))?
                .into_u32()
                .collect();

            meshes.push(ParsedMesh {
                name: mesh_name.clone(),
                vertices,
                indices,
                material_index: prim.material().index(),
            });
        }
    }

    Ok(ParsedGltf {
        name: name.to_string(),
        meshes,
        materials,
        textures,
    })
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
