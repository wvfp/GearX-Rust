//! Path canonicalization and sandbox check.

use std::path::{Path, PathBuf};

/// Resolve `path` to a canonical absolute path (after `dunce` on Windows).
pub fn canonicalize_for_sandbox(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    dunce::canonicalize(path.as_ref())
}

/// Returns true if `child` resolves to a path inside `root` (canonical comparison).
pub fn is_within_sandbox(root: impl AsRef<Path>, child: impl AsRef<Path>) -> std::io::Result<bool> {
    let root = canonicalize_for_sandbox(root)?;
    let child = canonicalize_for_sandbox(child)?;
    Ok(child.starts_with(&root))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn canonicalize_works() {
        let dir = std::env::temp_dir();
        let c = canonicalize_for_sandbox(&dir).unwrap();
        assert!(c.is_absolute());
    }

    #[test]
    fn sandbox_includes_self() {
        let dir = std::env::temp_dir();
        let f = dir.join("gearx_sandbox_test.txt");
        fs::write(&f, "x").unwrap();
        assert!(is_within_sandbox(&dir, &f).unwrap());
        let _ = fs::remove_file(&f);
    }
}
