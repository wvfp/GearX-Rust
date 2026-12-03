//! Build a minimal triangle glb in memory for tests.
//!
//! Format spec: https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#binary-gltf-layout
//!
//! The glb contains: 1 mesh, 1 primitive, 1 material, 1 base color texture
//! (4x4 red RGBA8), 1 node, 1 scene. The primitive has POSITION + NORMAL +
//! TEXCOORD_0 attributes and u16 indices.
//!
//! We hand-craft the JSON chunk (string literal) and the BIN chunk
//! (precomputed byte array) to avoid depending on `gltf_json` typed
//! API which has shifted across versions.

use serde_json::json;

/// Build a minimal valid triangle glb.
pub fn build_triangle_glb() -> Vec<u8> {
    // ====== Binary chunk (BIN) ======
    // Layout (4-byte aligned throughout):
    //   Section      | bytes | offset
    //   --------------|-------|-------
    //   positions    |  36   |   0
    //   normals      |  36   |  36
    //   uvs          |  24   |  72
    //   pad          |   8   |  96   (so indices start at 104 = 4-aligned)
    //   indices u16  |   6   | 104
    //   pad          |   2   | 110
    //   image PNG    |  ?    | 112
    //   total        |  ?    |
    let mut bin = Vec::with_capacity(256);
    let positions: [[f32; 3]; 3] = [[-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.0, 0.5, 0.0]];
    let normals: [[f32; 3]; 3] = [[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]];
    let uvs: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]];
    for p in &positions {
        for f in p {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    for n in &normals {
        for f in n {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    for uv in &uvs {
        for f in uv {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    bin.extend_from_slice(&[0u8; 8]); // 96..104 pad
    let indices: [u16; 3] = [0, 1, 2];
    for i in &indices {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    bin.extend_from_slice(&[0u8; 2]); // 110..112 pad

    // 4x4 red RGBA → real PNG via image crate
    let mut img = image::RgbaImage::new(4, 4);
    for p in img.pixels_mut() {
        *p = image::Rgba([255, 0, 0, 255]);
    }
    let mut png_buf: Vec<u8> = Vec::new();
    {
        use image::ImageEncoder;
        let encoder = image::codecs::png::PngEncoder::new(&mut png_buf);
        encoder
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .expect("encode png");
    }
    let png_offset_in_bin = bin.len() as u64;
    let png_length = png_buf.len() as u64;
    // pad PNG to 4-byte alignment
    let png_pad = ((4 - (png_buf.len() % 4)) % 4) as u64;
    bin.extend_from_slice(&png_buf);
    bin.extend(std::iter::repeat_n(0u8, png_pad as usize));

    // ====== JSON chunk ======
    let json_value = json!({
        "asset": { "version": "2.0", "generator": "gearx-test-fixture" },
        "buffers": [
            { "byteLength": bin.len() }
        ],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0,   "byteLength": 36, "byteStride": 12, "target": 34962 },
            { "buffer": 0, "byteOffset": 36,  "byteLength": 36, "byteStride": 12, "target": 34962 },
            { "buffer": 0, "byteOffset": 72,  "byteLength": 24, "byteStride": 8,  "target": 34962 },
            { "buffer": 0, "byteOffset": 104, "byteLength": 6,                  "target": 34963 },
            { "buffer": 0, "byteOffset": png_offset_in_bin, "byteLength": png_length }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [-0.5, -0.5, 0.0], "max": [0.5, 0.5, 0.5] },
            { "bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0.0, 0.0, 1.0], "max": [0.0, 0.0, 1.0] },
            { "bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC2", "min": [0.0, 0.0], "max": [1.0, 1.0] },
            { "bufferView": 3, "componentType": 5123, "count": 3, "type": "SCALAR", "min": [0], "max": [2] }
        ],
        "images": [
            { "bufferView": 4, "mimeType": "image/png" }
        ],
        "samplers": [
            { "magFilter": 9729, "minFilter": 9729 }
        ],
        "textures": [
            { "sampler": 0, "source": 0 }
        ],
        "materials": [
            {
                "name": "triangle-mat",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                    "baseColorTexture": { "index": 0, "texCoord": 0 },
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.5
                }
            }
        ],
        "meshes": [
            {
                "name": "triangle-mesh",
                "primitives": [
                    {
                        "attributes": {
                            "POSITION": 0,
                            "NORMAL": 1,
                            "TEXCOORD_0": 2
                        },
                        "indices": 3,
                        "material": 0
                    }
                ]
            }
        ],
        "nodes": [
            { "mesh": 0 }
        ],
        "scenes": [
            { "nodes": [0] }
        ],
        "scene": 0
    });
    let json_bytes = serde_json::to_vec(&json_value).expect("serialize glb json");

    // ====== glb container ======
    let json_padded_len = (json_bytes.len() + 3) & !3;
    let json_pad = json_padded_len - json_bytes.len();
    let bin_padded_len = (bin.len() + 3) & !3;
    let bin_pad = bin_padded_len - bin.len();
    let total = 12 + 8 + json_padded_len + 8 + bin_padded_len;

    let mut out = Vec::with_capacity(total);
    // Header
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    // JSON chunk
    out.extend_from_slice(&(json_padded_len as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    out.extend(std::iter::repeat_n(b' ', json_pad));
    // BIN chunk
    out.extend_from_slice(&(bin_padded_len as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // "BIN\0"
    out.extend_from_slice(&bin);
    out.extend(std::iter::repeat_n(0u8, bin_pad));
    out
}
