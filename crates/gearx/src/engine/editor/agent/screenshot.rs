//! R5 — viewport screenshot helpers (pure, no wgpu types).
//!
//! `wgpu` requires every texture-to-buffer copy to use a 256-byte row
//! alignment. These helpers strip the padding and normalise the pixel
//! layout to RGBA8 so the caller can hand the bytes to `image`.

use std::path::{Path, PathBuf};

/// 256-byte row alignment required by `copy_texture_to_buffer`.
pub const COPY_ROW_ALIGNMENT: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelLayout {
    Rgba8,
    Bgra8,
}

/// Row size in bytes, rounded up to the copy alignment.
pub fn padded_row_bytes(width: u32, bytes_per_pixel: u32) -> u32 {
    let row = width.saturating_mul(bytes_per_pixel);
    if row == 0 {
        return 0;
    }
    row.div_ceil(COPY_ROW_ALIGNMENT) * COPY_ROW_ALIGNMENT
}

/// Strip row padding and convert to tightly packed RGBA8.
pub fn unpad_convert(
    src: &[u8],
    width: u32,
    height: u32,
    padded_row: u32,
    layout: PixelLayout,
) -> Vec<u8> {
    let width = width as usize;
    let height = height as usize;
    let padded_row = padded_row as usize;
    let mut out = Vec::with_capacity(width * height * 4);
    if width == 0 || height == 0 || padded_row == 0 {
        return out;
    }
    for row in 0..height {
        let start = row * padded_row;
        let end = start + width * 4;
        if end > src.len() {
            break;
        }
        for pixel in src[start..end].chunks_exact(4) {
            match layout {
                PixelLayout::Rgba8 => out.extend_from_slice(pixel),
                PixelLayout::Bgra8 => {
                    out.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]])
                }
            }
        }
    }
    out
}

/// Resolve the destination path. Relative requests are placed under `dir`;
/// the default is `dir/shot_{seq:04}.png`.
pub fn resolve_path(dir: &Path, requested: Option<&Path>, seq: u64) -> PathBuf {
    match requested {
        Some(path) if path.is_absolute() => path.to_path_buf(),
        Some(path) => dir.join(path),
        None => dir.join(format!("shot_{seq:04}.png")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_alignment_rounds_up_to_256() {
        assert_eq!(padded_row_bytes(1, 4), 256);
        assert_eq!(padded_row_bytes(64, 4), 256);
        assert_eq!(padded_row_bytes(65, 4), 512);
        assert_eq!(padded_row_bytes(128, 4), 512);
        assert_eq!(padded_row_bytes(129, 4), 768);
        assert_eq!(padded_row_bytes(257, 4), 1280);
        assert_eq!(padded_row_bytes(0, 4), 0);
    }

    #[test]
    fn unpadding_drops_trailing_bytes_per_row() {
        let mut src = vec![0u8; 512];
        // Row 0, two RGBA pixels.
        src[0..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        // Row 1, two RGBA pixels.
        src[256..264].copy_from_slice(&[9, 10, 11, 12, 13, 14, 15, 16]);

        let out = unpad_convert(&src, 2, 2, 256, PixelLayout::Rgba8);
        assert_eq!(out.len(), 16);
        assert_eq!(out[0..8], [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(out[8..16], [9, 10, 11, 12, 13, 14, 15, 16]);
    }

    #[test]
    fn bgra_is_swapped_to_rgba() {
        let mut src = vec![0u8; 256];
        src[0..8].copy_from_slice(&[30, 20, 10, 255, 60, 50, 40, 128]);
        let out = unpad_convert(&src, 2, 1, 256, PixelLayout::Bgra8);
        assert_eq!(out, vec![10, 20, 30, 255, 40, 50, 60, 128]);
    }

    #[test]
    fn resolve_path_uses_default_counter() {
        let dir = Path::new("screenshots");
        assert_eq!(
            resolve_path(dir, None, 3),
            PathBuf::from("screenshots").join("shot_0003.png")
        );
        assert_eq!(
            resolve_path(dir, Some(Path::new("manual.png")), 3),
            PathBuf::from("screenshots").join("manual.png")
        );
        let absolute = std::env::temp_dir().join("abs.png");
        assert_eq!(resolve_path(dir, Some(&absolute), 0), absolute);
    }
}
