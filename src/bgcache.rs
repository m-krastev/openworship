//! Right-sized theme backgrounds.
//!
//! OpenLP themes often carry camera-size photos (this church's default theme is a 4152x2400 PNG,
//! one is 4896x3264). A browser decodes the whole picture even when it paints it into a
//! 350-pixel preview, so the console paid ~100 MB for two previews, and an old laptop pays a
//! visible pause every time such a theme goes live. Here the picture is scaled down once to the
//! width the page asks for (rounded up to a few fixed sizes) and kept in the user's cache folder.
//! The theme's own file is never touched.

use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, ImageReader, imageops::FilterType};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Three fixed sizes: the console's slide-grid cards (320), its previews (960 stays sharp on
/// high-density screens) and a 1080p projector. A request is rounded up to one of them;
/// anything bigger gets the original.
const WIDTHS: [u32; 3] = [320, 960, 1920];

/// Slides are 16:9; a background is drawn to cover that box.
fn needed_box(width: u32) -> (u32, u32) {
    (width, (width * 9).div_ceil(16))
}

pub fn bucket(requested: u32) -> Option<u32> {
    WIDTHS.iter().copied().find(|&w| w >= requested)
}

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("OpenWorship")
        .join("backgrounds")
}

/// The file to serve for `original` drawn `requested` pixels wide: the original itself when it
/// is already small enough (or isn't a still image we can read), otherwise a cached smaller copy.
pub fn sized(original: &Path, requested: u32) -> PathBuf {
    match sized_inner(original, requested) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("Could not resize {}: {e:#}", original.display());
            original.to_path_buf()
        }
    }
}

fn sized_inner(original: &Path, requested: u32) -> Result<PathBuf> {
    let Some(target_w) = bucket(requested) else {
        return Ok(original.to_path_buf());
    };
    // Reading the header is cheap; only decode when the picture is really too big.
    let (iw, ih) = ImageReader::open(original)?
        .with_guessed_format()?
        .into_dimensions()
        .context("unreadable image")?;
    let (bw, bh) = needed_box(target_w);
    let scale = (bw as f64 / iw as f64).max(bh as f64 / ih as f64);
    if scale >= 0.8 {
        // Within 25% of the needed size: not worth a second copy.
        return Ok(original.to_path_buf());
    }
    let meta = std::fs::metadata(original)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(original.to_string_lossy().as_bytes());
    h.update(meta.len().to_le_bytes());
    h.update(mtime.to_le_bytes());
    h.update(target_w.to_le_bytes());
    let key: String = h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect();

    let dir = cache_dir();
    for ext in ["jpg", "png"] {
        let p = dir.join(format!("{key}.{ext}"));
        if p.exists() {
            return Ok(p);
        }
    }

    let img = ImageReader::open(original)?.with_guessed_format()?.decode()?;
    let (nw, nh) = (
        ((iw as f64 * scale).ceil() as u32).max(1),
        ((ih as f64 * scale).ceil() as u32).max(1),
    );
    let small = img.resize_exact(nw, nh, FilterType::Triangle);
    std::fs::create_dir_all(&dir)?;
    let (ext, small) = if has_transparency(&img) {
        ("png", small)
    } else {
        ("jpg", DynamicImage::ImageRgb8(small.to_rgb8()))
    };
    let out = dir.join(format!("{key}.{ext}"));
    let tmp = dir.join(format!("{key}.{}.tmp", std::process::id()));
    match ext {
        "png" => small.save_with_format(&tmp, image::ImageFormat::Png)?,
        _ => {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&small)?;
        }
    }
    std::fs::rename(&tmp, &out)?;
    tracing::info!(
        "Background {} ({iw}x{ih}) scaled to {nw}x{nh} for {target_w}px",
        original.display()
    );
    Ok(out)
}

fn has_transparency(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.pixels().any(|(_, _, p)| p.0[3] < 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_big_pictures_and_leaves_small_ones() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.png");
        image::RgbImage::from_pixel(4000, 2000, image::Rgb([10, 20, 30]))
            .save(&big)
            .unwrap();
        let small = dir.path().join("small.png");
        image::RgbImage::from_pixel(600, 300, image::Rgb([10, 20, 30]))
            .save(&small)
            .unwrap();

        // 960 wide -> covers 960x540; a 2:1 picture needs height 540 -> 1080x540.
        let p = sized(&big, 900);
        assert_ne!(p, big);
        let (w, h) = image::image_dimensions(&p).unwrap();
        assert_eq!((w, h), (1080, 540));
        assert_eq!(p.extension().unwrap(), "jpg");
        // Same request again comes from the cache.
        assert_eq!(sized(&big, 950), p);
        // Slide-grid cards get a small still: 320 wide -> covers 320x180 -> 360x180.
        let card = sized(&big, 300);
        assert_eq!(image::image_dimensions(&card).unwrap(), (360, 180));
        let _ = std::fs::remove_file(card);
        // Too-small pictures and very large requests are served as they are.
        assert_eq!(sized(&small, 480), small);
        assert_eq!(sized(&big, 2500), big);
        let _ = std::fs::remove_file(p);
    }
}
