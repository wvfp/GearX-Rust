//! Android backend placeholder (R7).
//!
//! Planned entry points: the `android-activity` app glue, a Vulkan
//! surface created from `ANativeWindow`, touch input translation, and
//! asset lookup inside the APK (see D7 `FileSystem` trait).
//!
//! Nothing is wired yet, so callers get a clear error instead of a
//! link-time surprise.

/// Android is not supported yet.
pub const SUPPORTED: bool = false;

/// Fail with a descriptive message until the backend lands.
pub fn bootstrap() -> anyhow::Result<()> {
    anyhow::bail!("android platform backend is not implemented yet (R7)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_reports_unsupported() {
        let supported = SUPPORTED;
        assert!(!supported);
        assert!(bootstrap().is_err());
    }
}
