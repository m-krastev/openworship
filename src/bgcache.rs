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
use std::sync::{Condvar, Mutex};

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
    sized_for(original, requested, if requested > WIDTHS[0] { Need::Shown } else { Need::Card })
}

/// How soon a copy is needed, the soonest last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    Later,
    Card,
    Shown,
}

/// One background at a time, and the one that is on the screen before those of the console's cards
/// and those made ahead, however long they have waited.
struct Turn(());
static TURNS: Mutex<(bool, [usize; 3])> = Mutex::new((false, [0; 3]));
static TURN_ENDED: Condvar = Condvar::new();

impl Turn {
    fn wait(need: Need) -> Turn {
        let mut t = TURNS.lock().unwrap_or_else(|e| e.into_inner());
        t.1[need as usize] += 1;
        while t.0 || t.1[need as usize + 1..].iter().any(|&n| n > 0) {
            t = TURN_ENDED.wait(t).unwrap_or_else(|e| e.into_inner());
        }
        t.1[need as usize] -= 1;
        t.0 = true;
        Turn(())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TURNS.lock().unwrap_or_else(|e| e.into_inner()).0 = false;
        TURN_ENDED.notify_all();
    }
}

fn sized_for(original: &Path, requested: u32, need: Need) -> PathBuf {
    match sized_inner(original, requested, need) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("Could not resize {}: {e:#}", original.display());
            original.to_path_buf()
        }
    }
}

fn sized_inner(original: &Path, requested: u32, need: Need) -> Result<PathBuf> {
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
    let key = |w: u32| -> String {
        let mut h = Sha256::new();
        h.update(original.to_string_lossy().as_bytes());
        h.update(meta.len().to_le_bytes());
        h.update(mtime.to_le_bytes());
        h.update(w.to_le_bytes());
        // "o": made with EXIF orientation applied (copies made before were not).
        h.update(b"o");
        h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect()
    };

    let dir = cache_dir();
    let cached = |w: u32| ["jpg", "png"].iter().map(|ext| dir.join(format!("{}.{ext}", key(w)))).find(|p| p.exists());
    if let Some(p) = cached(target_w) {
        return Ok(p);
    }
    // One big decode at a time (shared with pictures): Preview and Live asking for the same new
    // background at once decode it once, the second finds the first one's copy.
    let _turn = Turn::wait(need);
    if let Some(p) = cached(target_w) {
        return Ok(p);
    }
    let _slot = crate::pictures::decode_slot(u32::MAX);
    if let Some(p) = cached(target_w) {
        return Ok(p);
    }

    // Reading the photo is what takes long (seconds on an old laptop): every size is made from the
    // one reading, each from the bigger one before it.
    let mut img = crate::pictures::decode_oriented(original)?;
    std::fs::create_dir_all(&dir)?;
    let mut made = None;
    for &w in WIDTHS.iter().rev() {
        let (sw, sh) = img.dimensions();
        let (bw, bh) = needed_box(w);
        if (bw as f64 / iw as f64).max(bh as f64 / ih as f64) >= 0.8 {
            continue; // the original serves this size
        }
        let s = (bw as f64 / sw as f64).max(bh as f64 / sh as f64);
        let (nw, nh) = (((sw as f64 * s).ceil() as u32).max(1), ((sh as f64 * s).ceil() as u32).max(1));
        img = img.resize_exact(nw, nh, FilterType::Triangle);
        let copy = match cached(w) {
            Some(p) => Ok(p),
            None => store(&img, &dir, &key(w)).or_else(|e| cached(w).ok_or(e)),
        };
        match copy {
            Ok(p) if w == target_w => made = Some(p),
            Ok(_) => {}
            Err(e) if w == target_w => return Err(e),
            Err(e) => tracing::warn!("Could not keep a copy of {}: {e:#}", original.display()),
        }
    }
    tracing::info!("Background {} ({iw}x{ih}) scaled down", original.display());
    made.context("no copy of this size")
}

/// Write one copy; its name appears only when it is whole.
fn store(img: &DynamicImage, dir: &Path, key: &str) -> Result<PathBuf> {
    let png = has_transparency(img);
    let out = dir.join(format!("{key}.{}", if png { "png" } else { "jpg" }));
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
        if png {
            img.write_to(&mut f, image::ImageFormat::Png)?;
        } else {
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 90).encode_image(&img.to_rgb8())?;
        }
        std::io::Write::flush(&mut f)?;
        Ok(())
    })();
    // (On Windows a copy that is being read can't be replaced: the caller then uses that one.)
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, &out).map_err(Into::into)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(out)
}

/// The backgrounds of the service, made ahead in the order of the service, one after another on a
/// thread of their own: nobody waits for one when its song goes live. Not while `busy` (a video
/// plays, which needs the old laptop's two cores).
pub fn prepare(pictures: Vec<PathBuf>, busy: impl Fn() -> bool + Send + 'static) {
    #[derive(Default)]
    struct Ahead {
        last: Vec<Original>,
        left: std::collections::VecDeque<Original>,
        working: bool,
        tidied: bool,
    }
    // With its time: another picture may come under the same name (a theme that is imported again).
    type Original = (PathBuf, Option<std::time::SystemTime>);
    let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let originals: Vec<Original> = pictures.into_iter().map(|p| (p.clone(), time(&p))).collect();
    static AHEAD: Mutex<Option<Ahead>> = Mutex::new(None);
    let lock = || AHEAD.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut guard = lock();
        let ahead = guard.get_or_insert_default();
        if ahead.last == originals {
            return;
        }
        ahead.left = originals.iter().filter(|p| !ahead.last.contains(p)).chain(ahead.left.iter().filter(|p| originals.contains(p))).cloned().collect();
        ahead.last = originals;
        if ahead.working || ahead.left.is_empty() {
            return;
        }
        ahead.working = true;
    }
    std::thread::spawn(move || {
        if !std::mem::replace(&mut lock().get_or_insert_default().tidied, true) {
            tidy(&cache_dir(), MOST_KEPT);
        }
        loop {
            while busy() {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            let next = {
                let mut guard = lock();
                let ahead = guard.get_or_insert_default();
                let next = ahead.left.pop_front();
                ahead.working = next.is_some();
                next
            };
            let Some((p, _)) = next else { return };
            // One reading makes them all. (Each is asked for: an earlier version made only the cards'.)
            for w in WIDTHS.into_iter().rev() {
                if let Err(e) = sized_inner(&p, w, Need::Later) {
                    tracing::warn!("Could not prepare {}: {e:#}", p.display());
                    break;
                }
            }
        }
    });
}

/// How much the copies may take up on the disk.
const MOST_KEPT: u64 = 500 << 20;

/// The oldest copies go when there are too many; one that is needed again is made again.
fn tidy(dir: &Path, most: u64) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    let mut copies: Vec<_> = files.flatten().filter_map(|f| f.metadata().ok().filter(|m| m.is_file()).map(|m| (m.modified().ok(), m.len(), f.path()))).collect();
    copies.sort_by(|a, b| b.0.cmp(&a.0));
    let mut kept = 0;
    for (_, size, path) in copies {
        kept += size;
        if kept > most {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn has_transparency(img: &DynamicImage) -> bool {
    img.color().has_alpha() && img.pixels().any(|(_, _, p)| p.0[3] < 255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_background_on_the_screen_goes_first() {
        let order = std::sync::Arc::new(Mutex::new(Vec::new()));
        let first = Turn::wait(Need::Shown);
        let waiting: Vec<_> = [Need::Later, Need::Card, Need::Shown]
            .map(|need| {
                let order = std::sync::Arc::clone(&order);
                let t = std::thread::spawn(move || {
                    let _turn = Turn::wait(need);
                    order.lock().unwrap().push(need as usize);
                });
                std::thread::sleep(std::time::Duration::from_millis(30));
                t
            })
            .into_iter()
            .collect();
        drop(first);
        waiting.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(*order.lock().unwrap(), [2, 1, 0]);
    }

    #[test]
    fn the_oldest_copies_go_when_there_are_too_many() {
        let dir = tempfile::tempdir().unwrap();
        for (i, name) in ["old", "middle", "new"].into_iter().enumerate() {
            let f = std::fs::File::create(dir.path().join(name)).unwrap();
            f.set_len(100).unwrap();
            f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(i as u64)).unwrap();
        }
        tidy(dir.path(), 300);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
        tidy(dir.path(), 250);
        let mut left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|f| f.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, ["middle", "new"]);
    }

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
        // The one reading made the other sizes too.
        let turn = Turn::wait(Need::Shown);
        assert_eq!(image::image_dimensions(sized(&big, 1920)).unwrap(), (2160, 1080));
        assert_eq!(image::image_dimensions(sized(&big, 320)).unwrap(), (360, 180));
        drop(turn);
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
