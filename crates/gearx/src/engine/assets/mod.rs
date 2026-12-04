//! Engine-level asset loading.

mod project;
mod server;

pub use project::ProjectConfig;
pub use server::{AssetData, AssetEvent, AssetId, AssetKind, AssetServer, AssetState, ImageAsset};
