// 2D sprite shader (v0.2, instanced + textured).
//
// Bind group 0:
//   binding 0 -> camera   (view + projection)
//   binding 1 -> atlas    (texture_2d, white 1x1 fallback for solids)
//   binding 2 -> sampler
//
// Vertex buffer 0: unit-quad corner, vec2 in [-0.5, 0.5].
// Vertex buffer 1 (instances): model + uv_rect + color + flip.
// One draw call covers an entire atlas bucket.

struct CameraUniforms {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var atlas_texture: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;

struct VertexInput {
    @location(0) quad_pos: vec2<f32>,
    // Instance attributes.
    @location(1) model_0: vec4<f32>,
    @location(2) model_1: vec4<f32>,
    @location(3) model_2: vec4<f32>,
    @location(4) model_3: vec4<f32>,
    @location(5) uv_rect: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) flip: vec2<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let model = mat4x4<f32>(input.model_0, input.model_1, input.model_2, input.model_3);
    let world_pos = model * vec4<f32>(input.quad_pos, 0.0, 1.0);
    output.position = camera.projection * camera.view * world_pos;

    // Map [-0.5, 0.5] -> [0, 1], then mirror if requested.
    var t = input.quad_pos + vec2<f32>(0.5, 0.5);
    t = select(t, vec2<f32>(1.0, 1.0) - t, input.flip < vec2<f32>(0.0, 0.0));
    output.uv = mix(input.uv_rect.xy, input.uv_rect.zw, t);
    output.color = input.color;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(atlas_texture, atlas_sampler, input.uv);
    let color = tex * input.color;
    if (color.a <= 0.0001) {
        discard;
    }
    return color;
}
