pub mod animation;
pub mod atlas;
pub mod backend;
pub mod batcher;
pub mod buffer;
pub mod pipeline;
pub mod sprite_pipeline;
pub mod sprite_system;
pub mod texture;

pub use animation::{animation_advance_system, AnimationClip, AnimationPlayer, AnimationState, LoopMode};
pub use atlas::{AtlasGpu, AtlasId, AtlasRegion, AtlasRegistry};
pub use backend::RenderBackend;
pub use batcher::{SpriteBuckets, SOLID_BUCKET};
pub use buffer::{GpuBuffer, UniformBuffer, VertexBuffer, IndexBuffer};
pub use pipeline::{PipelineBuilder, BindGroupBuilder};
pub use sprite_pipeline::SpritePipeline;
pub use sprite_system::{collect_sprites, render_sprites, SpriteInstance};
pub use texture::{Texture, DepthTexture};
