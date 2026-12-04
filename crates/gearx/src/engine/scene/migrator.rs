//! Scene format version migration.
//!
//! v1 scenes have no extra fields; v2 bumped the version only; v3
//! removed the 3D `Mesh` component. [`migrate_to_current`] keeps
//! older files loadable and refuses pre-v1 or future scenes with a
//! clear error.

use super::types::{ComponentEntry, Scene};

/// Current schema version written by [`super::save`]. Older files
/// migrate upward to it.
pub const CURRENT_SCHEMA_VERSION: u32 = 3;

/// One step in the migration chain.
pub trait SceneMigrator {
    /// The schema version this migrator accepts as input.
    #[allow(dead_code)] // exposed for external / future callers
    fn source_version(&self) -> u32;
    /// The schema version this migrator produces.
    fn target_version(&self) -> u32;
    /// Apply the migration. Errors propagate up to
    /// [`migrate_to_current`].
    fn migrate(&self, scene: Scene) -> anyhow::Result<Scene>;
}

/// v1 → v2: just bumps the version field. v0.1 doesn't yet have any
/// v2-only fields; this migrator exists so the chain is wired and
/// [`migrate_to_current`] refuses pre-v1 scenes.
pub struct Migrator1To2;

impl SceneMigrator for Migrator1To2 {
    fn source_version(&self) -> u32 {
        1
    }
    fn target_version(&self) -> u32 {
        2
    }
    fn migrate(&self, mut scene: Scene) -> anyhow::Result<Scene> {
        // v0.1: just bump version. Future migrations modify fields.
        scene.version = self.target_version();
        Ok(scene)
    }
}

/// v2 → v3: drops the removed 3D `Mesh` component from every entity.
pub struct Migrator2To3;

impl SceneMigrator for Migrator2To3 {
    fn source_version(&self) -> u32 {
        2
    }
    fn target_version(&self) -> u32 {
        3
    }
    fn migrate(&self, mut scene: Scene) -> anyhow::Result<Scene> {
        for entity in &mut scene.entities {
            entity
                .components
                .retain(|component| !matches!(component, ComponentEntry::Mesh(_)));
        }
        scene.version = self.target_version();
        Ok(scene)
    }
}

/// Migrate a `Scene` to the current schema version. Walks the chain
/// `v1 → v2 → v3`. Returns an error if no migrator exists for the
/// source version, or the file is from a newer engine build, or the
/// version is below the oldest supported one.
pub fn migrate_to_current(scene: Scene) -> anyhow::Result<Scene> {
    let mut current = scene;
    let mut v = current.version;
    if v == 1 {
        current = Migrator1To2.migrate(current)?;
        v = 2;
    }
    if v == 2 {
        current = Migrator2To3.migrate(current)?;
        v = 3;
    }
    if v > CURRENT_SCHEMA_VERSION {
        anyhow::bail!(
            "scene schema version {} is newer than engine supports ({})",
            v,
            CURRENT_SCHEMA_VERSION
        );
    }
    // `v == 0` (or anything outside the chain that didn't trip the
    // upper bound) means the file predates the oldest migrator we
    // know about.
    if v != CURRENT_SCHEMA_VERSION {
        anyhow::bail!(
            "scene schema version {} has no migrator (current: {})",
            v,
            CURRENT_SCHEMA_VERSION
        );
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_migrates_to_current() {
        let v1 = Scene {
            version: 1,
            name: "old".into(),
            entities: vec![],
        };
        let out = migrate_to_current(v1).expect("v1 should migrate");
        assert_eq!(out.version, CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn v2_mesh_components_are_dropped() {
        use super::super::types::{EntityData, LegacyMesh};

        let v2 = Scene {
            version: 2,
            name: "legacy3d".into(),
            entities: vec![EntityData {
                components: vec![
                    ComponentEntry::Mesh(LegacyMesh {
                        vertices: vec![[0.0, 0.0, 0.0]],
                        indices: vec![0],
                        vertex_buffer_handle: Some(7),
                        index_buffer_handle: None,
                    }),
                    ComponentEntry::Name(crate::engine::ecs::NameComponent("hero".into())),
                ],
            }],
        };

        let out = migrate_to_current(v2).expect("v2 should migrate");
        assert_eq!(out.version, 3);
        assert_eq!(out.entities.len(), 1);
        assert_eq!(out.entities[0].components.len(), 1);
        assert!(!out.entities[0]
            .components
            .iter()
            .any(|component| matches!(component, ComponentEntry::Mesh(_))));
    }

    #[test]
    fn current_version_passes_through() {
        let v2 = Scene {
            version: CURRENT_SCHEMA_VERSION,
            name: "now".into(),
            entities: vec![],
        };
        let out = migrate_to_current(v2.clone()).expect("current version is a no-op");
        assert_eq!(out, v2);
    }

    #[test]
    fn future_version_errors() {
        let future = Scene {
            version: CURRENT_SCHEMA_VERSION + 1,
            name: "future".into(),
            entities: vec![],
        };
        assert!(migrate_to_current(future).is_err());
    }

    #[test]
    fn version_zero_errors() {
        let v0 = Scene {
            version: 0,
            name: "ancient".into(),
            entities: vec![],
        };
        assert!(migrate_to_current(v0).is_err());
    }
}
