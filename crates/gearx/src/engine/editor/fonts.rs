//! CJK font discovery and installation for the egui UI.
//!
//! egui's bundled fonts have no CJK glyphs, so Chinese text renders as
//! tofu boxes unless a font with those glyphs is registered. This module
//! looks for a system CJK font and appends it as a fallback family to
//! egui's proportional and monospace stacks (Latin text keeps the
//! default look).

use std::path::PathBuf;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Environment override for the UI font file (`GEARX_UI_FONT`).
pub const FONT_ENV: &str = "GEARX_UI_FONT";

/// One font file plus the face index to use (`.ttc` files hold several).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontCandidate {
    pub path: PathBuf,
    pub index: u32,
}

impl FontCandidate {
    fn new(path: PathBuf, index: u32) -> Self {
        Self { path, index }
    }
}

/// Ordered list of fonts to try, best-looking first.
///
/// The `GEARX_UI_FONT` environment variable, when set, is tried first so
/// users can point the editor at a custom font.
pub fn candidates() -> Vec<FontCandidate> {
    let mut out = Vec::new();
    if let Some(path) = std::env::var_os(FONT_ENV) {
        out.push(FontCandidate::new(PathBuf::from(path), 0));
    }
    out.extend(platform_candidates());
    out
}

#[cfg(target_os = "windows")]
fn platform_candidates() -> Vec<FontCandidate> {
    let font_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    vec![
        // Microsoft YaHei (simplified Chinese, installed with Windows).
        FontCandidate::new(font_dir.join("msyh.ttc"), 0),
        FontCandidate::new(font_dir.join("msyhbd.ttc"), 0),
        // DengXian.
        FontCandidate::new(font_dir.join("Deng.ttf"), 0),
        // SimHei.
        FontCandidate::new(font_dir.join("simhei.ttf"), 0),
        // SimSun.
        FontCandidate::new(font_dir.join("simsun.ttc"), 0),
        // Microsoft JhengHei (traditional Chinese).
        FontCandidate::new(font_dir.join("msjh.ttc"), 0),
    ]
}

#[cfg(target_os = "macos")]
fn platform_candidates() -> Vec<FontCandidate> {
    vec![
        FontCandidate::new(PathBuf::from("/System/Library/Fonts/PingFang.ttc"), 0),
        FontCandidate::new(
            PathBuf::from("/System/Library/Fonts/Hiragino Sans GB.ttc"),
            0,
        ),
        FontCandidate::new(PathBuf::from("/System/Library/Fonts/STHeiti Light.ttc"), 0),
    ]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_candidates() -> Vec<FontCandidate> {
    vec![
        FontCandidate::new(
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJKsc-Regular.otf"),
            0,
        ),
        FontCandidate::new(
            PathBuf::from("/usr/share/fonts/truetype/noto/NotoSansCJKsc-Regular.otf"),
            0,
        ),
        // Noto CJK collections: index 2 is the Simplified Chinese face.
        FontCandidate::new(
            PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
            2,
        ),
        FontCandidate::new(
            PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc"),
            0,
        ),
        FontCandidate::new(
            PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"),
            0,
        ),
    ]
}

#[cfg(not(any(target_os = "windows", target_os = "macos", unix)))]
fn platform_candidates() -> Vec<FontCandidate> {
    Vec::new()
}

/// First candidate that exists and can be read.
fn load_first_available() -> Option<(FontCandidate, Vec<u8>)> {
    for candidate in candidates() {
        if !candidate.path.is_file() {
            continue;
        }
        match std::fs::read(&candidate.path) {
            Ok(bytes) if !bytes.is_empty() => return Some((candidate, bytes)),
            Ok(_) => continue,
            Err(_) => continue,
        }
    }
    None
}

/// Register the first available CJK font with `ctx`.
///
/// Returns the font file that was used, or `None` when no CJK font could
/// be found (Chinese text will then render as boxes).
pub fn install(ctx: &egui::Context) -> Option<PathBuf> {
    let (candidate, bytes) = load_first_available()?;
    let mut definitions = FontDefinitions::default();
    let mut data = FontData::from_owned(bytes);
    data.index = candidate.index;
    definitions
        .font_data
        .insert("cjk_fallback".to_owned(), Arc::new(data));

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        definitions
            .families
            .entry(family)
            .or_default()
            .push("cjk_fallback".to_owned());
    }
    ctx.set_fonts(definitions);
    Some(candidate.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_candidates_are_available() {
        // Desktop targets must offer at least one CJK font candidate so
        // Chinese text can render instead of tofu boxes.
        if cfg!(any(target_os = "windows", target_os = "macos", unix)) {
            assert!(!platform_candidates().is_empty());
        }
    }

    #[test]
    fn candidates_includes_platform_fonts() {
        assert!(candidates().len() >= platform_candidates().len());
    }
}
