//! Right-sized pictures for image and presentation slides.
//!
//! The same idea as `bgcache` (theme backgrounds), for pictures shown as slides: a camera photo
//! is 12+ megapixels, and a browser decodes all of it even to paint a 100-pixel thumbnail. Here
//! a picture is scaled down once to one of a few fixed widths and kept in the user's cache
//! folder; lists, slide thumbnails, previews and the projector each ask for the width they
//! draw. Pictures are fitted inside a 16:9 box (OpenLP shows images whole, never cropped).
//! The original file is never touched.

use anyhow::{Context, Result};
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageReader, imageops::FilterType};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::model::{SectionType, ServiceItem, ServiceItemKind, Slide};

/// List thumbnails, slide thumbnails, console previews, a 1024/1280 projector, a 1080p one.
pub const WIDTHS: [u32; 5] = [160, 320, 960, 1280, 1920];

/// Picture files the Images library accepts (what the `image` crate here can read).
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "gif", "bmp", "webp"];

pub fn is_picture(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// The smallest fixed width that is at least `requested` (the biggest one for anything larger).
pub fn bucket(requested: u32) -> u32 {
    WIDTHS.iter().copied().find(|&w| w >= requested).unwrap_or(WIDTHS[WIDTHS.len() - 1])
}

fn box_for(width: u32) -> (u32, u32) {
    (width, (width * 9).div_ceil(16))
}

/// OpenWorship's cache folder for scaled pictures.
pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("OpenWorship")
        .join("pictures")
}

/// A short name for a picture as it is now (its path, size and date), for `?v=` in its address:
/// another picture, or the same file changed, gets another one.
pub fn version_of(path: &Path) -> String {
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().as_bytes());
    if let Ok(meta) = std::fs::metadata(path) {
        h.update(meta.len().to_le_bytes());
        if let Some(t) = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
            h.update(t.as_secs().to_le_bytes());
        }
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

// One big decode at a time for the projector/previews and one for thumbnails, so an old
// two-core laptop stays responsive and a list full of thumbnails never delays the projector.
static LARGE: Mutex<()> = Mutex::new(());
static SMALL: Mutex<()> = Mutex::new(());

/// The decode slot for a copy `target` pixels wide (theme backgrounds use the same two).
pub fn decode_slot(target: u32) -> std::sync::MutexGuard<'static, ()> {
    if target <= 320 { SMALL.lock() } else { LARGE.lock() }.unwrap_or_else(|e| e.into_inner())
}

/// The file to serve for `original` drawn `requested` pixels wide: the original when it is
/// already about that size, otherwise a cached smaller copy (made now if needed).
pub fn sized(original: &Path, requested: u32) -> Result<PathBuf> {
    let target = bucket(requested);
    let (iw, ih) = ImageReader::open(original)?
        .with_guessed_format()?
        .into_dimensions()
        .context("unreadable picture")?;
    let (bw, bh) = box_for(target);
    let scale = (bw as f64 / iw as f64).min(bh as f64 / ih as f64);
    if scale >= 0.8 {
        // Already small enough (within 25%): no copy needed.
        return Ok(original.to_path_buf());
    }
    let meta = std::fs::metadata(original)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let key_for = |w: u32| -> String {
        let mut h = Sha256::new();
        h.update(original.to_string_lossy().as_bytes());
        h.update(meta.len().to_le_bytes());
        h.update(mtime.to_le_bytes());
        h.update(w.to_le_bytes());
        h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect()
    };
    let dir = cache_dir();
    let cached = |w: u32| -> Option<PathBuf> {
        let key = key_for(w);
        ["jpg", "png"].iter().map(|ext| dir.join(format!("{key}.{ext}"))).find(|p| p.exists())
    };
    if let Some(p) = cached(target) {
        return Ok(p);
    }
    let _slot = decode_slot(target);
    // Another request may have made it while this one waited.
    if let Some(p) = cached(target) {
        return Ok(p);
    }
    // Scale from a bigger copy made earlier when there is one: far cheaper than the original.
    let source = WIDTHS.iter().filter(|&&w| w > target).find_map(|&w| cached(w));
    let img = match &source {
        Some(p) => ImageReader::open(p)?.with_guessed_format()?.decode()?,
        None => decode_oriented(original)?,
    };
    let (sw, sh) = img.dimensions();
    let s = (bw as f64 / sw as f64).min(bh as f64 / sh as f64).min(1.0);
    let (nw, nh) = (((sw as f64 * s).round() as u32).max(1), ((sh as f64 * s).round() as u32).max(1));
    let small = if (nw, nh) == (sw, sh) { img.clone() } else { img.resize_exact(nw, nh, FilterType::Triangle) };
    std::fs::create_dir_all(&dir)?;
    let key = key_for(target);
    let transparent = has_transparency(&small);
    let ext = if transparent { "png" } else { "jpg" };
    let out = dir.join(format!("{key}.{ext}"));
    let tmp = dir.join(format!("{key}.{}.tmp", std::process::id()));
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        if transparent {
            small.write_to(&mut f, image::ImageFormat::Png)?;
        } else {
            let quality = if target <= 320 { 80 } else { 88 };
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality)
                .encode_image(&DynamicImage::ImageRgb8(small.to_rgb8()))?;
        }
    }
    std::fs::rename(&tmp, &out)?;
    tracing::debug!("Picture {} ({iw}x{ih}) scaled to {nw}x{nh} for {target}px", original.display());
    Ok(out)
}

/// Decode a picture the way a browser shows it: phone photos are stored sideways with an EXIF
/// note saying how to turn them.
pub fn decode_oriented(path: &Path) -> Result<DynamicImage> {
    let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn has_transparency(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.pixels().any(|(_, _, p)| p.0[3] < 255)
}

/// A small thumbnail the way OpenLP makes them (`create_thumb`: 88 pixels high), encoded in the
/// format its file extension says, for service files OpenLP reads. Made from the cached
/// 320-wide copy, so even a huge photo costs one decode at most.
pub fn openlp_thumbnail(original: &Path, height: u32) -> Result<Vec<u8>> {
    let src = sized(original, 320).unwrap_or_else(|_| original.to_path_buf());
    let img = if src == original { decode_oriented(original)? } else { ImageReader::open(&src)?.with_guessed_format()?.decode()? };
    let (w, h) = img.dimensions();
    let nw = ((w as f64 * height as f64 / h.max(1) as f64).round() as u32).max(1);
    let thumb = img.resize_exact(nw, height, FilterType::Triangle);
    let ext = original.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut buf = std::io::Cursor::new(Vec::new());
    match ext.as_str() {
        "png" => thumb.write_to(&mut buf, image::ImageFormat::Png)?,
        "bmp" => DynamicImage::ImageRgb8(thumb.to_rgb8()).write_to(&mut buf, image::ImageFormat::Bmp)?,
        "gif" => DynamicImage::ImageRgba8(thumb.to_rgba8()).write_to(&mut buf, image::ImageFormat::Gif)?,
        // JPEG for .jpg and anything we can't encode (Qt reads a file by its content).
        _ => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85)
            .encode_image(&DynamicImage::ImageRgb8(thumb.to_rgb8()))?,
    }
    Ok(buf.into_inner())
}

/// Where pictures and documents that came inside service files are kept: OpenWorship's own
/// folder (never OpenLP's Data folder), named by content hash like OpenLP does.
pub fn service_files_dir() -> PathBuf {
    service_dir("service-files")
}

/// A folder in OpenWorship's app data, or in the one a trial run is given; unit tests never write
/// into the real one.
pub(crate) fn service_dir(name: &str) -> PathBuf {
    if cfg!(test) && std::env::var_os("OPENWORSHIP_APP_DATA_DIR").is_none() {
        return std::env::temp_dir().join("openworship-tests").join(name);
    }
    crate::auth::app_data_dir().unwrap_or_else(|| std::env::temp_dir().join("OpenWorship")).join(name)
}

/// A service item with one picture per slide (Images and Presentations).
pub fn picture_item(kind: ServiceItemKind, title: &str, pictures: Vec<(PathBuf, String)>, document: Option<&Path>) -> ServiceItem {
    let id = uuid::Uuid::new_v4().to_string();
    let slides = pictures
        .into_iter()
        .enumerate()
        .map(|(i, (path, name))| Slide {
            id: format!("{id}-{i}"),
            tag: (i + 1).to_string(),
            openlp_key: None,
            section_type: SectionType::Other,
            text: name.clone(),
            raw_text: name,
            footer: None,
            verse_ref: None,
            bible_meta: None,
            second_text: None,
            image: Some(path.to_string_lossy().into_owned()),
        })
        .collect();
    ServiceItem {
        id,
        kind,
        title: title.to_string(),
        subtitle: None,
        slides,
        notes: String::new(),
        theme_name: None,
        source_id: None,
        authors: None,
        copyright: None,
        ccli_number: None,
        media_path: document.map(|d| d.to_string_lossy().into_owned()),
        macro_id: None,
        background_audio: Vec::new(),
        auto_play: Default::default(),
        play: Default::default(),
        web: None,
        own_words: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_pictures_in_fixed_widths() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.jpg");
        image::RgbImage::from_pixel(4000, 3000, image::Rgb([200, 20, 30])).save(&big).unwrap();
        // 4:3 inside a 960x540 box -> 720x540.
        let p = sized(&big, 900).unwrap();
        assert_ne!(p, big);
        assert_eq!(image::image_dimensions(&p).unwrap(), (720, 540));
        assert_eq!(sized(&big, 950).unwrap(), p, "second request comes from the cache");
        // A thumbnail is made from the cached copy: 160x90 box -> 120x90.
        let t = sized(&big, 100).unwrap();
        assert_eq!(image::image_dimensions(&t).unwrap(), (120, 90));
        // Requests above the biggest width get the biggest width, never the original.
        let huge = sized(&big, 5000).unwrap();
        assert_eq!(image::image_dimensions(&huge).unwrap(), (1440, 1080));
        // Small pictures are served as they are.
        let small = dir.path().join("small.png");
        image::RgbImage::from_pixel(300, 200, image::Rgb([1, 2, 3])).save(&small).unwrap();
        assert_eq!(sized(&small, 320).unwrap(), small);
        // OpenLP-style thumbnail: 88 high, same format as the file.
        let th = openlp_thumbnail(&big, 88).unwrap();
        let img = image::load_from_memory(&th).unwrap();
        assert_eq!(img.dimensions(), (117, 88));
        assert_eq!(image::guess_format(&th).unwrap(), image::ImageFormat::Jpeg);
        for f in [p, t, huge] {
            let _ = std::fs::remove_file(f);
        }
    }

    #[test]
    fn buckets() {
        assert_eq!(bucket(1), 160);
        assert_eq!(bucket(161), 320);
        assert_eq!(bucket(1024), 1280);
        assert_eq!(bucket(4000), 1920);
    }

    #[test]
    fn picture_items() {
        let it = picture_item(
            ServiceItemKind::Image,
            "Images",
            vec![(PathBuf::from("/p/a.jpg"), "a.jpg".into()), (PathBuf::from("/p/b.png"), "b.png".into())],
            None,
        );
        assert_eq!(it.slides.len(), 2);
        assert_eq!(it.slides[1].tag, "2");
        assert_eq!(it.slides[1].image.as_deref(), Some("/p/b.png"));
        assert_eq!(it.slides[0].text, "a.jpg");
    }
}
