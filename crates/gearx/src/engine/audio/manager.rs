//! `AudioManager` resource — kira wrapper with id allocation + cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use super::handle::SoundId;

/// Handle returned by `play` / `play_looping` / `play_at`. Wraps kira's
/// internal sound handle so the type stays visible without `feature = "audio"`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayHandle(pub u64);

/// Stored sound data. Behind `cfg` so the type compiles without the feature.
#[derive(Clone, Debug)]
pub struct SoundData {
    pub name: String,
    #[cfg(feature = "audio")]
    pub data: Arc<kira::sound::static_sound::StaticSoundData>,
    #[cfg(not(feature = "audio"))]
    pub data: Arc<()>,
}

/// Resource holding the kira audio manager plus a sound cache and id allocators.
///
/// v0.1 stores kira's manager as `Option<kira::AudioManager>` — lazily
/// initialised on first `play()` to keep construction cheap (kira init
/// may fail on systems without an audio device).
#[derive(Resource)]
pub struct AudioManager {
    /// Loaded sounds, keyed by `SoundId`.
    pub sounds: HashMap<SoundId, SoundData>,
    /// Reverse index used by hot reload: path → allocated id.
    pub paths: HashMap<PathBuf, SoundId>,
    /// 0 → kira internal sound id 0, etc. Populated lazily.
    pub next_sound_id: u32,
    /// 0 → kira internal play id 0, etc. Populated lazily.
    pub next_play_id: u64,
    /// 0.0 = silent, 1.0 = full.
    pub master_volume: f32,
    pub muted: bool,

    /// Lazily-initialised kira manager. None until the first `play()`.
    #[cfg(feature = "audio")]
    pub inner: Option<kira::AudioManager>,

    /// Live kira play handles (v0.1: tracked but not actively managed).
    #[cfg(feature = "audio")]
    pub live: HashMap<PlayHandle, kira::sound::PlaybackState>,
}

impl AudioManager {
    /// Construct an empty manager. The kira instance is created lazily
    /// on first `play()` to keep construction cheap.
    pub fn new() -> Self {
        Self {
            sounds: HashMap::new(),
            paths: HashMap::new(),
            next_sound_id: 0,
            // 0 is the "dummy / muted" handle value, so start the real
            // counter at 1 — see `play_internal`.
            next_play_id: 1,
            master_volume: 1.0,
            muted: false,
            #[cfg(feature = "audio")]
            inner: None,
            #[cfg(feature = "audio")]
            live: HashMap::new(),
        }
    }

    /// Play a sound once. Returns a `PlayHandle` usable for stop / query.
    /// v0.1: 2D playback only; `pos` parameter is reserved for v0.2 spatial.
    #[cfg(feature = "audio")]
    pub fn play(&mut self, sound: SoundId) -> PlayHandle {
        self.play_internal(sound, false, glam::Vec3::ZERO)
    }

    /// Play a sound looping forever.
    #[cfg(feature = "audio")]
    pub fn play_looping(&mut self, sound: SoundId) -> PlayHandle {
        self.play_internal(sound, true, glam::Vec3::ZERO)
    }

    /// Reserved for v0.2 — currently identical to `play()`.
    #[cfg(feature = "audio")]
    pub fn play_at(&mut self, sound: SoundId, _pos: glam::Vec3) -> PlayHandle {
        self.play_internal(sound, false, _pos)
    }

    #[cfg(feature = "audio")]
    fn play_internal(&mut self, sound: SoundId, looping: bool, _pos: glam::Vec3) -> PlayHandle {
        if self.muted {
            return PlayHandle(0); // dummy handle, no-op
        }
        let inner = self.inner.get_or_insert_with(|| {
            kira::AudioManager::new(kira::AudioManagerSettings::default())
                .expect("kira::AudioManager init failed")
        });
        let sd = match self.sounds.get(&sound) {
            Some(s) => s.data.clone(),
            None => return PlayHandle(0),
        };
        let handle = PlayHandle(self.next_play_id);
        self.next_play_id += 1;
        let sd = if looping {
            sd.loop_region(0.0..)
        } else {
            Arc::unwrap_or_clone(sd)
        };
        if inner.play(sd).is_ok() {
            self.live
                .insert(handle, kira::sound::PlaybackState::Playing);
        }
        handle
    }

    /// Stop a sound. No-op if the handle is invalid.
    pub fn stop(&mut self, _handle: PlayHandle) {
        #[cfg(feature = "audio")]
        {
            self.live.remove(&_handle);
            // kira's own stop is implicit when the SoundData is dropped,
            // but we want explicit control. v0.1 keeps it implicit.
        }
    }

    /// Clamp `v` to `[0.0, 1.0]` and forward to kira's main track.
    pub fn set_master_volume(&mut self, v: f32) {
        self.master_volume = v.clamp(0.0, 1.0);
        #[cfg(feature = "audio")]
        if let Some(inner) = &mut self.inner {
            // kira takes Decibels; map 0..1 to -60..0 dB (silent at 0).
            let db = if self.master_volume <= 0.0 {
                -60.0_f32
            } else {
                20.0 * (self.master_volume).log10()
            };
            inner.main_track().set_volume(db, kira::Tween::default());
        }
    }

    pub fn set_muted(&mut self, m: bool) {
        self.muted = m;
    }

    /// Re-decode the sound previously loaded from `path`, keeping its
    /// `SoundId`. Returns `None` when the path was never loaded or the
    /// file cannot be decoded again.
    pub fn reload_sound(&mut self, path: &Path) -> Option<SoundId> {
        let id = *self.paths.get(path)?;
        #[cfg(feature = "audio")]
        {
            let data = kira::sound::static_sound::StaticSoundData::from_file(path).ok()?;
            let sound = self.sounds.get_mut(&id)?;
            sound.name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            sound.data = Arc::new(data);
        }
        Some(id)
    }
}

impl Default for AudioManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(feature = "audio"))]
    #[test]
    fn reload_sound_keeps_id_for_loaded_stub() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("beep.ogg");
        std::fs::write(&path, b"not real audio").unwrap();

        let mut manager = AudioManager::new();
        let id = crate::engine::audio::load_sound(&path, &mut manager).unwrap();
        assert_eq!(manager.reload_sound(&path), Some(id));
        assert_eq!(manager.paths.get(&path), Some(&id));
        assert!(manager.sounds.contains_key(&id));
    }

    #[test]
    fn reload_unknown_path_is_none() {
        let mut manager = AudioManager::new();
        assert!(manager
            .reload_sound(Path::new("never-loaded.ogg"))
            .is_none());
    }
}
