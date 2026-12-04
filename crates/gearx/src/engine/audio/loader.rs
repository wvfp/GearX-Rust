//! Sound loading: OGG/WAV → `StaticSoundData` registered in `AudioManager`.

use std::sync::Arc;

#[cfg(not(feature = "audio"))]
use anyhow::Result;
#[cfg(feature = "audio")]
use anyhow::{Context, Result};

use crate::engine::audio::handle::SoundId;
use crate::engine::audio::manager::{AudioManager, SoundData};

/// Load a sound from `path` and register it in `manager`. Returns the
/// allocated `SoundId`. Path resolution: caller passes an absolute path
/// (v0.1; v0.2 will accept relative paths from `assets/audio/`).
#[cfg(feature = "audio")]
pub fn load_sound(path: &std::path::Path, manager: &mut AudioManager) -> Result<SoundId> {
    let sound_data = Arc::new(
        kira::sound::static_sound::StaticSoundData::from_file(path)
            .with_context(|| format!("failed to load sound: {}", path.display()))?,
    );
    let id = SoundId(manager.next_sound_id);
    manager.next_sound_id += 1;
    manager.paths.insert(path.to_path_buf(), id);
    manager.sounds.insert(
        id,
        SoundData {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            data: sound_data,
        },
    );
    Ok(id)
}

/// Stub when audio is off — returns a dummy id so test code can still
/// exercise the ECS plumbing without bringing up kira.
#[cfg(not(feature = "audio"))]
pub fn load_sound(path: &std::path::Path, manager: &mut AudioManager) -> Result<SoundId> {
    let id = SoundId(manager.next_sound_id);
    manager.next_sound_id += 1;
    manager.paths.insert(path.to_path_buf(), id);
    manager.sounds.insert(
        id,
        SoundData {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            data: Arc::new(()),
        },
    );
    Ok(id)
}
