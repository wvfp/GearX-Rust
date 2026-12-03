//! Cross-platform "user app data dir" resolver.
//! Win: %APPDATA%/gearx | macOS: ~/Library/Application Support/gearx |
//! Linux: $XDG_DATA_HOME/gearx or ~/.local/share/gearx |
//! Android: /data/data/<pkg>/files (set by android_runtime module via env var)

use std::path::PathBuf;

pub fn app_data_dir() -> std::io::Result<PathBuf> {
    if let Ok(p) = std::env::var("GEARX_DATA_DIR") {
        return Ok(PathBuf::from(p));
    }
    #[cfg(target_os = "android")]
    {
        if let Ok(p) = std::env::var("GEARX_ANDROID_FILES_DIR") {
            return Ok(PathBuf::from(p));
        }
    }
    let base = if cfg!(target_os = "windows") {
        PathBuf::from(std::env::var("APPDATA").map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::NotFound, format!("APPDATA: {e}"))
        })?)
    } else if cfg!(target_os = "macos") {
        let home = std::env::var("HOME")
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::NotFound, format!("HOME: {e}")))?;
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
    } else {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            PathBuf::from(xdg)
        } else {
            let home = std::env::var("HOME").map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::NotFound, format!("HOME: {e}"))
            })?;
            PathBuf::from(home).join(".local").join("share")
        }
    };
    Ok(base.join("gearx"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_var_override_wins() {
        std::env::set_var("GEARX_DATA_DIR", "/tmp/gearx_test");
        let d = app_data_dir().unwrap();
        std::env::remove_var("GEARX_DATA_DIR");
        assert_eq!(d, PathBuf::from("/tmp/gearx_test"));
    }
}
