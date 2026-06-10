//! Opaque handle to a loaded sound.

use serde::{Deserialize, Serialize};

/// Identifier for a sound loaded into `AudioManager::sounds`. Allocated
/// by `load_sound()`; never reused for the lifetime of the manager.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SoundId(pub u32);
