//! R7 — platform detection and backend entry points.
//!
//! All `target_os` branching outside `kernel/platform` belongs here.
//! The desktop runtime and editor compile only on desktop targets;
//! [`android`] is the placeholder for the Android backend.

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub mod desktop;

pub mod android;

/// Platform family the engine is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    Windows,
    MacOs,
    Linux,
    Android,
    Other,
}

impl PlatformKind {
    /// Stable, lowercase name for logs and UI.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::MacOs => "macos",
            Self::Linux => "linux",
            Self::Android => "android",
            Self::Other => "other",
        }
    }

    /// Whether this is a platform with a desktop windowing backend.
    pub const fn is_desktop(self) -> bool {
        matches!(self, Self::Windows | Self::MacOs | Self::Linux)
    }
}

/// Detect the host platform at compile time.
pub const fn current() -> PlatformKind {
    if cfg!(target_os = "windows") {
        PlatformKind::Windows
    } else if cfg!(target_os = "macos") {
        PlatformKind::MacOs
    } else if cfg!(target_os = "linux") {
        PlatformKind::Linux
    } else if cfg!(target_os = "android") {
        PlatformKind::Android
    } else {
        PlatformKind::Other
    }
}

/// Shorthand for `current().is_desktop()`.
pub const fn is_desktop() -> bool {
    current().is_desktop()
}

/// Shorthand for `current() == PlatformKind::Android`.
pub const fn is_android() -> bool {
    matches!(current(), PlatformKind::Android)
}

/// The editor UI is desktop-only (R7 / D7).
pub const fn supports_editor() -> bool {
    is_desktop()
}

/// Lowercase platform name for diagnostics.
pub const fn name() -> &'static str {
    current().as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_matches_compile_target() {
        if cfg!(target_os = "windows") {
            assert_eq!(current(), PlatformKind::Windows);
        } else if cfg!(target_os = "macos") {
            assert_eq!(current(), PlatformKind::MacOs);
        } else if cfg!(target_os = "linux") {
            assert_eq!(current(), PlatformKind::Linux);
        } else if cfg!(target_os = "android") {
            assert_eq!(current(), PlatformKind::Android);
        } else {
            assert_eq!(current(), PlatformKind::Other);
        }
    }

    #[test]
    fn editor_is_desktop_only() {
        assert_eq!(supports_editor(), is_desktop());
        assert!(!supports_editor() || name() != "android");
    }

    #[test]
    fn android_is_not_desktop() {
        assert!(!PlatformKind::Android.is_desktop());
    }

    #[test]
    fn name_matches_current_kind() {
        assert_eq!(name(), current().as_str());
        assert!(!name().is_empty());
    }
}
