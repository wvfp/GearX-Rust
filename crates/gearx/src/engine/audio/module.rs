//! `AudioModule` — installs the audio manager resource.

use std::sync::OnceLock;

use smallvec::SmallVec;

use crate::engine::kernel::module::{HostEnv, Module, ModuleError, ModuleId_const, ModuleManifest};
use crate::engine::runtime::RuntimeBuilder;

use super::manager::AudioManager;

pub struct AudioModule;

static MANIFEST: OnceLock<ModuleManifest> = OnceLock::new();

impl Module for AudioModule {
    fn manifest(&self) -> &ModuleManifest {
        MANIFEST.get_or_init(|| ModuleManifest {
            id: ModuleId_const("gearx/audio"),
            version: "0.1.0".parse().expect("valid version"),
            tools: SmallVec::new(),
            permissions: SmallVec::new(),
            depends_on: SmallVec::new(),
        })
    }

    fn install(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        Ok(())
    }

    fn uninstall(&self, _env: &mut HostEnv<'_>) -> Result<(), ModuleError> {
        Ok(())
    }

    fn register(&self, builder: &mut RuntimeBuilder<'_>) {
        // Cheap: the kira device is still created lazily on first play.
        builder.insert_resource(AudioManager::new());
    }
}
