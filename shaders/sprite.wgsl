// 2D sprite shader (v0.1, solid-colour).
//
// Bind group 0:
//   binding 0 → camera (view + projection, world-space → clip-space)
//   binding 1 → sprite  (model + color, world-space quad + tint)
//
// Vertex input @location(0) is the unit-quad corner [-0.5, 0.5].
// Each sprite issues its own draw call and rewrites binding 1
// before the draw — a v0.2 batcher will move to instanced draws.

struct CameraUniforms {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
};

struct SpriteUniforms {
    model: mat4x4<f32>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<uniform> sprite: SpriteUniforms;

struct VertexInput {
    @location(0) quad_pos: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let world_pos = sprite.model * vec4<f32>(input.quad_pos, 0.0, 1.0);
    output.position = camera.projection * camera.view * world_pos;
    output.color = sprite.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
