pub mod animation;
pub mod atlas;
pub mod backend;
pub mod batcher;
pub mod buffer;
#[cfg(feature = "agent-module")]
mod module;
pub mod pipeline;
pub mod sprite_pipeline;
pub mod sprite_system;
pub mod texture;

pub use animation::{
    animation_advance_system, AnimationClip, AnimationPlayer, AnimationState, LoopMode,
};
pub use atlas::{AtlasGpu, AtlasId, AtlasRegion, AtlasRegistry};
pub use backend::{RenderBackend, ViewportTarget};
pub use batcher::{build_batches, GpuSpriteInstance, SpriteBatch, SpriteBuckets, SOLID_BUCKET};
pub use buffer::{GpuBuffer, IndexBuffer, UniformBuffer, VertexBuffer};
#[cfg(feature = "agent-module")]
pub use module::Render2dModule;
pub use pipeline::{BindGroupBuilder, PipelineBuilder};
pub use sprite_pipeline::SpritePipeline;
pub use sprite_system::{collect_sprites, render_sprites, SpriteInstance};
pub use texture::{DepthTexture, Texture};
