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
