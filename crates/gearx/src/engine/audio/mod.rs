//! 2D audio integration (kira-backed, feature `audio`).
//!
//! The *types* (SoundId, AudioManager, PlayHandle) are always visible;
//! the *kira API* is only available behind `cfg(feature = "audio")`.

mod handle;
mod loader;
mod manager;
mod systems;

pub use handle::SoundId;
pub use loader::load_sound;
pub use manager::{AudioManager, PlayHandle};
pub use systems::audio_init_world;
