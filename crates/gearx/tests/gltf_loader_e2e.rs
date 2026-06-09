//! End-to-end test of the glTF asset parser.
//!
//! We construct a minimal valid glb in-memory using `gltf_json`, feed
//! it through `parse_gltf`, and verify the resulting ParsedGltf.

use gearx::engine::assets::parse_gltf;

mod fixture;
use fixture::build_triangle_glb;

#[test]
fn parses_minimal_triangle_glb() {
    let glb = build_triangle_glb();
    let parsed = parse_gltf("triangle", &glb).expect("parse");
    assert_eq!(parsed.meshes.len(), 1, "expected 1 mesh");
    assert_eq!(parsed.meshes[0].vertices.len(), 3, "expected 3 vertices");
    assert_eq!(parsed.meshes[0].indices.len(), 3, "expected 3 indices");
    assert_eq!(parsed.materials.len(), 1, "expected 1 material");
}

#[test]
fn base_color_texture_bytes_are_valid_png() {
    let glb = build_triangle_glb();
    let parsed = parse_gltf("triangle", &glb).expect("parse");
    assert_eq!(parsed.textures.len(), 1, "expected 1 texture");
    assert_eq!(parsed.textures[0].mime, "image/png");
    let img = image::load_from_memory(&parsed.textures[0].bytes)
        .expect("image::load_from_memory on texture bytes");
    assert_eq!(img.width(), 4);
    assert_eq!(img.height(), 4);
}

#[test]
fn material_references_texture_by_index() {
    let glb = build_triangle_glb();
    let parsed = parse_gltf("triangle", &glb).expect("parse");
    assert_eq!(parsed.materials.len(), 1);
    let mat = &parsed.materials[0];
    assert_eq!(mat.base_color_texture_index, Some(0));
    assert_eq!(mat.metallic_factor, 0.0);
    assert_eq!(mat.roughness_factor, 0.5);
}

#[test]
fn mesh_has_material_index() {
    let glb = build_triangle_glb();
    let parsed = parse_gltf("triangle", &glb).expect("parse");
    assert_eq!(parsed.meshes.len(), 1);
    assert_eq!(parsed.meshes[0].material_index, Some(0));
    assert_eq!(parsed.meshes[0].vertices.len(), 3);
    assert_eq!(parsed.meshes[0].indices, vec![0, 1, 2]);
}
