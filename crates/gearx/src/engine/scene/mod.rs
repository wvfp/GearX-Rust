//! Scene serialization (RON format).
//!
//! See [`Scene`] for the top-level type. Save / load live in the
//! sibling `save` and `load` modules.

mod load;
mod save;
mod types;

pub use load::{apply_to_world, load, load_from_string};
pub use save::{save, save_to_string};
pub use types::{ComponentEntry, EntityData, Scene, SceneError, SCENE_FORMAT_VERSION};
