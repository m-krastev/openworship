//! Right-sized theme backgrounds.
//!
//! OpenLP themes often carry camera-size photos (this church's default theme is a 4152x2400 PNG,
//! one is 4896x3264). A browser decodes the whole picture even when it paints it into a
//! 350-pixel preview, so the console paid ~100 MB for two previews, and an old laptop pays a
//! visible pause every time such a theme goes live. Here the picture is scaled down once to the
//! width the page asks for (rounded up to a few fixed sizes) and kept in the user's cache folder.
//! The theme's own file is never touched.

use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, ImageReader, imageops::FilterType, metadata::Orientation};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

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
    // Reading the header is cheap; only decode when the picture is really too big. A photo
    // stored sideways (EXIF orientation) is measured the way it is shown.
    let (iw, ih) = {
        let mut decoder = ImageReader::open(original)?.with_guessed_format()?.into_decoder().context("unreadable image")?;
        let (w, h) = image::ImageDecoder::dimensions(&decoder);
        match image::ImageDecoder::orientation(&mut decoder).unwrap_or(Orientation::NoTransforms) {
            Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH => (h, w),
            _ => (w, h),
        }
    };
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
    // "o": made with EXIF orientation applied (copies made before were not).
    h.update(b"o");
    let key: String = h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect();

    let dir = cache_dir();
    let cached = || ["jpg", "png"].iter().map(|ext| dir.join(format!("{key}.{ext}"))).find(|p| p.exists());
    if let Some(p) = cached() {
        return Ok(p);
    }
    // One big decode at a time (shared with pictures): Preview and Live asking for the same new
    // background at once decode it once, the second finds the first one's copy.
    let _slot = crate::pictures::decode_slot(target_w);
    if let Some(p) = cached() {
        return Ok(p);
    }

    let img = crate::pictures::decode_oriented(original)?;
    let (sw, sh) = img.dimensions();
    let s = (bw as f64 / sw as f64).max(bh as f64 / sh as f64);
    let (nw, nh) = (((sw as f64 * s).ceil() as u32).max(1), ((sh as f64 * s).ceil() as u32).max(1));
    let small = img.resize_exact(nw, nh, FilterType::Triangle);
    drop(img);
    std::fs::create_dir_all(&dir)?;
    let (ext, small) = if has_transparency(&small) {
        ("png", small)
    } else {
        ("jpg", DynamicImage::ImageRgb8(small.to_rgb8()))
    };
    let out = dir.join(format!("{key}.{ext}"));
    // A temp file of this request's own (created new, never shared), renamed into place whole.
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let (tmp, file) = loop {
        let tmp = dir.join(format!("{key}.{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let written = (|| -> Result<()> {
        let mut f = std::io::BufWriter::new(file);
        match ext {
            "png" => small.write_to(&mut f, image::ImageFormat::Png)?,
            _ => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&small)?,
        }
        std::io::Write::flush(&mut f)?;
        Ok(())
    })();
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &out).map_err(Into::into)) {
        let _ = std::fs::remove_file(&tmp);
        // Another OpenWorship (or this one on Windows, where a file being read can't be
        // replaced) may have put the same copy there meanwhile.
        if let Some(p) = cached() {
            return Ok(p);
        }
        return Err(e);
    }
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

    /// A phone photo stored sideways with an EXIF note: the copy is turned the way it is shown.
    #[test]
    fn exif_orientation_is_applied() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("photo.jpg");
        // Stored 2000x4000 (portrait), left half red; EXIF orientation 6 = turn 90 degrees clockwise.
        let img = image::RgbImage::from_fn(2000, 4000, |x, _| if x < 1000 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let tiff: Vec<u8> = [&b"MM\0\x2a\0\0\0\x08\0\x01"[..], &[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0], &[0, 0, 0, 0]].concat();
        {
            use image::ImageEncoder;
            let mut f = std::fs::File::create(&photo).unwrap();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 80);
            enc.set_exif_metadata(tiff).unwrap();
            enc.write_image(img.as_raw(), 2000, 4000, image::ExtendedColorType::Rgb8).unwrap();
        }
        let p = sized(&photo, 900);
        assert_ne!(p, photo);
        let copy = image::open(&p).unwrap().to_rgb8();
        // Shown as 4000x2000 -> covers 960x540 at 1080x540; the red half is now on top.
        assert_eq!(copy.dimensions(), (1080, 540));
        assert!(copy.get_pixel(540, 50).0[0] > 200, "red on top");
        assert!(copy.get_pixel(540, 490).0[2] > 200, "blue below");
        let _ = std::fs::remove_file(p);
    }

    /// Preview and Live asking at once for the same new background: one copy, whole, and no
    /// temp files left.
    #[test]
    fn simultaneous_requests_share_one_copy() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("theme.png");
        image::RgbaImage::from_fn(3000, 1700, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255]))
            .save(&big)
            .unwrap();
        let got: Vec<PathBuf> = std::thread::scope(|s| {
            let hs: Vec<_> = (0..4).map(|_| s.spawn(|| sized(&big, 1900))).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert!(got.iter().all(|p| p == &got[0] && p != &big), "{got:?}");
        // Opaque (alpha all 255, checked on the small copy): a JPEG.
        assert_eq!(got[0].extension().unwrap(), "jpg");
        assert_eq!(image::image_dimensions(&got[0]).unwrap(), (1920, 1088));
        let stem = got[0].file_stem().unwrap().to_string_lossy().to_string();
        let leftovers: Vec<_> = std::fs::read_dir(cache_dir())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&stem) && e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_file(&got[0]);
    }
}
