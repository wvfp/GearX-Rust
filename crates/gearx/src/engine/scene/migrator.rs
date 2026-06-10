//! Scene format version migration.
//!
//! v0.1 of the engine writes scenes with `version = 1` (legacy). The
//! post-M2.6 schema bumps this to 2 — but the on-disk format is
//! unchanged; the migrator exists purely so the chain is wired and
//! [`migrate_to_current`] refuses pre-v1 or future scenes with a
//! clear error.
//!
//! v0.2 may add v2→v3 if the schema changes (e.g. add `prefab_uuid`).

use super::types::Scene;

/// Bumped to 2 by the M2.6 integration milestone. New versions of the
/// scene struct will write this constant; older files migrate upward
/// to it.
pub const CURRENT_SCHEMA_VERSION: u32 = 2;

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

/// Migrate a `Scene` to the current schema version. Walks the chain
/// `v1 → v2 → ... → CURRENT_SCHEMA_VERSION`. Returns an error if no
/// migrator exists for the source version, or the file is from a
/// newer engine build, or the version is below the oldest supported
/// one.
pub fn migrate_to_current(scene: Scene) -> anyhow::Result<Scene> {
    let mut current = scene;
    let mut v = current.version;
    // v0.1 has only one migrator; v0.2 may chain multiple.
    if v == 1 {
        current = Migrator1To2.migrate(current)?;
        v = 2;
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
    fn v1_migrates_to_v2() {
        let v1 = Scene {
            version: 1,
            name: "old".into(),
            entities: vec![],
        };
        let v2 = migrate_to_current(v1).expect("v1 should migrate");
        assert_eq!(v2.version, CURRENT_SCHEMA_VERSION);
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
