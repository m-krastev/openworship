//! PDF pages to pictures using each operating system's built-in PDF renderer — no bundled
//! third-party PDF library or licence notice needed:
//!
//! - **Windows 10+ (including LTSC):** WinRT `Windows.Data.Pdf.PdfDocument` (built into Windows,
//!   writes JPEG directly via WIC).
//! - **macOS:** Apple `CoreGraphics` (`CGPDFDocument` + `CGBitmapContext`, built into macOS).
//! - **Linux:** system `pdftoppm` (`poppler-utils`).

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static RENDER: Mutex<()> = Mutex::new(());

/// A PDF with more pages than this is refused: a tiny file can list millions of pages, and each
/// page drawn is a picture on disk.
const MAX_PAGES: usize = 2000;

#[derive(Debug, Clone, Serialize)]
pub struct PdfStatus {
    pub available: bool,
    pub backend: &'static str,
    pub path: Option<String>,
    /// What to install if PDF rendering is not available (Linux `pdftoppm`).
    pub expected_files: &'static str,
    pub error: Option<String>,
}

/// How each page is drawn: its pixel size inside the `max_w` x `max_h` box.
fn fit(pw: f32, ph: f32, max_w: u32, max_h: u32) -> (u32, u32) {
    let pw = if pw.is_finite() && pw > 0.0 { pw as f64 } else { 1.0 };
    let ph = if ph.is_finite() && ph > 0.0 { ph as f64 } else { 1.0 };
    let s = (max_w as f64 / pw).min(max_h as f64 / ph);
    let w = (pw * s).round().clamp(1.0, max_w.max(1) as f64) as u32;
    let h = (ph * s).round().clamp(1.0, max_h.max(1) as f64) as u32;
    (w, h)
}

#[cfg(not(windows))]
fn write_jpeg_atomic(out: &Path, img: &image::RgbImage) -> Result<()> {
    let tmp = out.with_extension("jpg.tmp");
    let saved = (|| -> Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 92).encode_image(img)?;
        drop(f);
        std::fs::rename(&tmp, out)?;
        Ok(())
    })();
    if let Err(e) = saved {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
fn write_bytes_atomic(out: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = out.with_extension("jpg.tmp");
    let saved = (|| -> Result<()> {
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, out)?;
        Ok(())
    })();
    if let Err(e) = saved {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

pub fn status() -> PdfStatus {
    backend::status()
}

/// Draw every page of `pdf` into `out_dir` as `page-001.jpg`, `page-002.jpg`, ... fitted inside
/// `max_w` x `max_h` pixels on white. Returns the files in page order. One page is in memory at
/// a time.
pub fn render_pages(pdf: &Path, out_dir: &Path, max_w: u32, max_h: u32) -> Result<Vec<PathBuf>> {
    if !pdf.is_file() {
        return Err(anyhow!("the PDF file could not be opened"));
    }
    let _one_at_a_time = RENDER.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(out_dir)?;
    backend::render_pages(pdf, out_dir, max_w, max_h)
}

// ---------------------------------------------------------------------------
// macOS: CoreGraphics (CGPDFDocument + CGBitmapContext)
// ---------------------------------------------------------------------------
#[cfg(target_os = "macos")]
mod backend {
    use super::*;
    use std::ffi::{c_int, c_void};
    use std::os::unix::ffi::OsStrExt;

    type CFAllocatorRef = *const c_void;
    type CFURLRef = *const c_void;
    type CGPDFDocumentRef = *mut c_void;
    type CGPDFPageRef = *mut c_void;
    type CGColorSpaceRef = *mut c_void;
    type CGContextRef = *mut c_void;

    const K_CGPDF_MEDIA_BOX: c_int = 0;
    const K_CGPDF_CROP_BOX: c_int = 1;
    const K_CGIMAGE_ALPHA_PREMULTIPLIED_LAST: u32 = 1;
    const K_CGINTERPOLATION_HIGH: c_int = 3;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CGAffineTransform {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        tx: f64,
        ty: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: CFAllocatorRef,
            buffer: *const u8,
            buf_len: isize,
            is_directory: bool,
        ) -> CFURLRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPDFDocumentCreateWithURL(url: CFURLRef) -> CGPDFDocumentRef;
        fn CGPDFDocumentRelease(doc: CGPDFDocumentRef);
        fn CGPDFDocumentIsEncrypted(doc: CGPDFDocumentRef) -> bool;
        fn CGPDFDocumentIsUnlocked(doc: CGPDFDocumentRef) -> bool;
        fn CGPDFDocumentGetNumberOfPages(doc: CGPDFDocumentRef) -> usize;
        fn CGPDFDocumentGetPage(doc: CGPDFDocumentRef, page_number: usize) -> CGPDFPageRef;
        fn CGPDFPageGetBoxRect(page: CGPDFPageRef, box_kind: c_int) -> CGRect;
        fn CGPDFPageGetRotationAngle(page: CGPDFPageRef) -> c_int;
        fn CGPDFPageGetDrawingTransform(
            page: CGPDFPageRef,
            box_kind: c_int,
            rect: CGRect,
            rotate: c_int,
            preserve_aspect_ratio: bool,
        ) -> CGAffineTransform;
        fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
        fn CGColorSpaceRelease(space: CGColorSpaceRef);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: CGColorSpaceRef,
            bitmap_info: u32,
        ) -> CGContextRef;
        fn CGContextRelease(ctx: CGContextRef);
        fn CGContextSetRGBFillColor(ctx: CGContextRef, r: f64, g: f64, b: f64, a: f64);
        fn CGContextFillRect(ctx: CGContextRef, rect: CGRect);
        fn CGContextConcatCTM(ctx: CGContextRef, transform: CGAffineTransform);
        fn CGContextSetInterpolationQuality(ctx: CGContextRef, quality: c_int);
        fn CGContextDrawPDFPage(ctx: CGContextRef, page: CGPDFPageRef);
    }

    struct CfUrl(CFURLRef);
    impl Drop for CfUrl {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    struct PdfDoc(CGPDFDocumentRef);
    impl Drop for PdfDoc {
        fn drop(&mut self) {
            unsafe { CGPDFDocumentRelease(self.0) };
        }
    }

    struct ColorSpace(CGColorSpaceRef);
    impl Drop for ColorSpace {
        fn drop(&mut self) {
            unsafe { CGColorSpaceRelease(self.0) };
        }
    }

    struct BitmapContext(CGContextRef);
    impl Drop for BitmapContext {
        fn drop(&mut self) {
            unsafe { CGContextRelease(self.0) };
        }
    }

    pub fn status() -> PdfStatus {
        PdfStatus {
            available: true,
            backend: "CoreGraphics",
            path: None,
            expected_files: "",
            error: None,
        }
    }

    pub fn render_pages(pdf: &Path, out_dir: &Path, max_w: u32, max_h: u32) -> Result<Vec<PathBuf>> {
        let abs = std::path::absolute(pdf)?;
        let bytes = abs.as_os_str().as_bytes();
        let url = unsafe {
            CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, false)
        };
        if url.is_null() {
            return Err(anyhow!("the PDF file could not be opened"));
        }
        let _url = CfUrl(url);

        let doc_ptr = unsafe { CGPDFDocumentCreateWithURL(url) };
        if doc_ptr.is_null() {
            return Err(anyhow!("the file is not a valid PDF"));
        }
        let doc = PdfDoc(doc_ptr);

        if unsafe { CGPDFDocumentIsEncrypted(doc.0) && !CGPDFDocumentIsUnlocked(doc.0) } {
            return Err(anyhow!("the PDF is password protected"));
        }

        let count = unsafe { CGPDFDocumentGetNumberOfPages(doc.0) };
        if count > MAX_PAGES {
            return Err(anyhow!("the PDF has {count} pages; at most {MAX_PAGES} can be shown"));
        }

        let cs_ptr = unsafe { CGColorSpaceCreateDeviceRGB() };
        if cs_ptr.is_null() {
            return Err(anyhow!("could not create RGB color space"));
        }
        let cs = ColorSpace(cs_ptr);

        let mut files = Vec::with_capacity(count);
        for i in 1..=count {
            let page = unsafe { CGPDFDocumentGetPage(doc.0, i) };
            if page.is_null() {
                return Err(anyhow!("page {i} could not be read"));
            }

            let mut box_kind = K_CGPDF_CROP_BOX;
            let mut rect = unsafe { CGPDFPageGetBoxRect(page, box_kind) };
            if !rect.size.width.is_finite()
                || !rect.size.height.is_finite()
                || rect.size.width <= 0.0
                || rect.size.height <= 0.0
            {
                box_kind = K_CGPDF_MEDIA_BOX;
                rect = unsafe { CGPDFPageGetBoxRect(page, box_kind) };
            }
            let rot = unsafe { CGPDFPageGetRotationAngle(page) }.rem_euclid(360);
            let (eff_w, eff_h) = if rot == 90 || rot == 270 {
                (rect.size.height, rect.size.width)
            } else {
                (rect.size.width, rect.size.height)
            };
            let (w, h) = fit(eff_w as f32, eff_h as f32, max_w, max_h);

            let stride = (w as usize) * 4;
            let mut rgba = vec![255u8; stride * (h as usize)];
            let ctx_ptr = unsafe {
                CGBitmapContextCreate(
                    rgba.as_mut_ptr() as *mut c_void,
                    w as usize,
                    h as usize,
                    8,
                    stride,
                    cs.0,
                    K_CGIMAGE_ALPHA_PREMULTIPLIED_LAST,
                )
            };
            if ctx_ptr.is_null() {
                return Err(anyhow!("out of memory drawing page {i}"));
            }
            {
                let ctx = BitmapContext(ctx_ptr);
                let target = CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize { width: w as f64, height: h as f64 },
                };
                unsafe {
                    CGContextSetRGBFillColor(ctx.0, 1.0, 1.0, 1.0, 1.0);
                    CGContextFillRect(ctx.0, target);
                    // The page's own transform only ever makes it smaller, never larger: here it
                    // turns and places the page at its own size, and the scale fills the picture.
                    let (pw, ph) = (eff_w.max(1.0), eff_h.max(1.0));
                    let scale = CGAffineTransform { a: w as f64 / pw, b: 0.0, c: 0.0, d: h as f64 / ph, tx: 0.0, ty: 0.0 };
                    CGContextConcatCTM(ctx.0, scale);
                    let own = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: pw, height: ph } };
                    CGContextConcatCTM(ctx.0, CGPDFPageGetDrawingTransform(page, box_kind, own, 0, true));
                    CGContextSetInterpolationQuality(ctx.0, K_CGINTERPOLATION_HIGH);
                    CGContextDrawPDFPage(ctx.0, page);
                }
            }

            let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
            for px in rgba.chunks_exact(4) {
                rgb.extend_from_slice(&[px[0], px[1], px[2]]);
            }
            let img = image::RgbImage::from_raw(w, h, rgb).context("bitmap size")?;
            let out = out_dir.join(format!("page-{i:03}.jpg"));
            write_jpeg_atomic(&out, &img).with_context(|| format!("page {i}"))?;
            files.push(out);
        }
        Ok(files)
    }
}

// ---------------------------------------------------------------------------
// Windows 10+: built-in WinRT Windows.Data.Pdf
// ---------------------------------------------------------------------------
#[cfg(windows)]
mod backend {
    use super::*;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapEncoder;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    use windows::UI::Color;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    use windows::core::HSTRING;

    struct WinRtGuard(bool);
    impl WinRtGuard {
        fn init() -> Result<Self> {
            let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            match hr {
                Ok(()) => Ok(Self(true)),
                Err(e) if e.code() == RPC_E_CHANGED_MODE => Ok(Self(false)),
                Err(e) => Err(anyhow!("could not initialize Windows PDF support: {e}")),
            }
        }
    }
    impl Drop for WinRtGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }

    pub fn status() -> PdfStatus {
        PdfStatus {
            available: true,
            backend: "Windows.Data.Pdf",
            path: None,
            expected_files: "",
            error: None,
        }
    }

    pub fn render_pages(pdf: &Path, out_dir: &Path, max_w: u32, max_h: u32) -> Result<Vec<PathBuf>> {
        let _rt = WinRtGuard::init()?;
        let abs = std::path::absolute(pdf)?;
        // StorageFile::GetFileFromPathAsync wants a standard Windows path without the \\?\ prefix.
        let path_str = abs.to_string_lossy();
        let clean_path = path_str.strip_prefix(r"\\?\").unwrap_or(&path_str);

        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(clean_path))
            .map_err(|e| anyhow!("the PDF file could not be opened: {e}"))?
            .get()
            .map_err(|e| anyhow!("the PDF file could not be opened: {e}"))?;

        let doc = PdfDocument::LoadFromFileAsync(&file)
            .map_err(|e| anyhow!("the file is not a valid PDF: {e}"))?
            .get()
            .map_err(|e| {
                // ERROR_INVALID_PASSWORD (0x80070056) / E_ACCESSDENIED (0x80070005)
                let code = e.code().0 as u32;
                if code == 0x8007_0056 || code == 0x8007_0005 {
                    anyhow!("the PDF is password protected")
                } else {
                    anyhow!("the file is not a valid PDF ({e})")
                }
            })?;

        let count = doc.PageCount()? as usize;
        if count > MAX_PAGES {
            return Err(anyhow!("the PDF has {count} pages; at most {MAX_PAGES} can be shown"));
        }

        let jpeg_id = BitmapEncoder::JpegEncoderId()?;
        let mut files = Vec::with_capacity(count);

        for i in 0..count {
            let page = doc.GetPage(i as u32).with_context(|| format!("page {} could not be read", i + 1))?;
            let size = page.Size()?;
            let (w, h) = fit(size.Width, size.Height, max_w, max_h);

            let opts = PdfPageRenderOptions::new()?;
            opts.SetDestinationWidth(w)?;
            opts.SetDestinationHeight(h)?;
            opts.SetBackgroundColor(Color { A: 255, R: 255, G: 255, B: 255 })?;
            opts.SetBitmapEncoderId(jpeg_id)?;

            let stream = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&stream, &opts)?
                .get()
                .with_context(|| format!("rendering page {}", i + 1))?;

            let len = usize::try_from(stream.Size()?)?;
            let input = stream.GetInputStreamAt(0)?;
            let reader = DataReader::CreateDataReader(&input)?;
            reader.LoadAsync(len as u32)?.get()?;
            let mut bytes = vec![0u8; len];
            reader.ReadBytes(&mut bytes)?;

            let out = out_dir.join(format!("page-{:03}.jpg", i + 1));
            write_bytes_atomic(&out, &bytes).with_context(|| format!("page {}", i + 1))?;
            files.push(out);
        }

        Ok(files)
    }
}

// ---------------------------------------------------------------------------
// Linux: system pdftoppm (poppler-utils)
// ---------------------------------------------------------------------------
#[cfg(all(unix, not(target_os = "macos")))]
mod backend {
    use super::*;
    use std::process::Command;

    fn find_bin(env_var: &str, name: &str) -> Option<PathBuf> {
        let mut c = Vec::new();
        if let Some(p) = std::env::var_os(env_var) {
            c.push(PathBuf::from(p));
        }
        c.push(PathBuf::from("/usr/bin").join(name));
        c.push(PathBuf::from("/usr/local/bin").join(name));
        if let Some(path) = std::env::var_os("PATH") {
            c.extend(std::env::split_paths(&path).map(|d| d.join(name)));
        }
        c.into_iter().find(|p| p.is_file())
    }

    pub fn status() -> PdfStatus {
        let path = find_bin("OPENWORSHIP_PDFTOPPM", "pdftoppm");
        PdfStatus {
            available: path.is_some(),
            backend: "pdftoppm",
            path: path.map(|p| p.display().to_string()),
            expected_files: "pdftoppm (poppler-utils)",
            error: None,
        }
    }

    pub fn render_pages(pdf: &Path, out_dir: &Path, max_w: u32, max_h: u32) -> Result<Vec<PathBuf>> {
        let pdftoppm = find_bin("OPENWORSHIP_PDFTOPPM", "pdftoppm")
            .ok_or_else(|| anyhow!("PDF support (pdftoppm from poppler-utils) was not found"))?;

        if let Some(pdfinfo) = find_bin("OPENWORSHIP_PDFINFO", "pdfinfo") {
            let info = Command::new(pdfinfo).arg(pdf).output()?;
            if !info.status.success() {
                let err = String::from_utf8_lossy(&info.stderr).to_lowercase();
                if err.contains("password") {
                    return Err(anyhow!("the PDF is password protected"));
                }
                return Err(anyhow!("the file is not a valid PDF"));
            }
            for line in String::from_utf8_lossy(&info.stdout).lines() {
                if let Some(rest) = line.strip_prefix("Pages:") {
                    if let Ok(count) = rest.trim().parse::<usize>() {
                        if count > MAX_PAGES {
                            return Err(anyhow!("the PDF has {count} pages; at most {MAX_PAGES} can be shown"));
                        }
                    }
                }
            }
        }

        let tmp_dir = out_dir.join(format!(".render-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir)?;
        let prefix = tmp_dir.join("p");
        let output = Command::new(pdftoppm)
            .args(["-jpeg", "-jpegopt", "quality=92", "-scale-to", &max_w.max(max_h).to_string()])
            .arg(pdf)
            .arg(&prefix)
            .output();

        let res = (|| -> Result<Vec<PathBuf>> {
            let output = output?;
            if !output.status.success() {
                let err = String::from_utf8_lossy(&output.stderr);
                if err.to_lowercase().contains("password") {
                    return Err(anyhow!("the PDF is password protected"));
                }
                return Err(anyhow!("the file is not a valid PDF: {}", err.trim()));
            }
            let mut produced: Vec<PathBuf> = std::fs::read_dir(&tmp_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("jpg"))
                .collect();
            produced.sort();
            if produced.len() > MAX_PAGES {
                return Err(anyhow!("the PDF has {} pages; at most {MAX_PAGES} can be shown", produced.len()));
            }
            let mut files = Vec::with_capacity(produced.len());
            for (idx, src) in produced.into_iter().enumerate() {
                let out = out_dir.join(format!("page-{:03}.jpg", idx + 1));
                let (w, h) = image::image_dimensions(&src)?;
                if w > max_w || h > max_h {
                    let (tw, th) = fit(w as f32, h as f32, max_w, max_h);
                    let img = image::open(&src)?.resize_exact(tw, th, image::imageops::FilterType::Lanczos3).to_rgb8();
                    write_jpeg_atomic(&out, &img)?;
                } else {
                    std::fs::rename(&src, &out)?;
                }
                files.push(out);
            }
            Ok(files)
        })();
        let _ = std::fs::remove_dir_all(&tmp_dir);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_pages() {
        // A 4:3 slide (720x540 pt) and an A4 page inside 1920x1080.
        assert_eq!(fit(720.0, 540.0, 1920, 1080), (1440, 1080));
        assert_eq!(fit(595.0, 842.0, 1920, 1080), (763, 1080));
        assert_eq!(fit(960.0, 540.0, 1920, 1080), (1920, 1080));
        assert_eq!(fit(f32::NAN, 0.0, 1920, 1080), (1080, 1080));
    }

    #[test]
    fn renders_minimal_pdf() {
        // Minimal valid 1-page 720x540 (4:3) PDF with a blue rectangle.
        let pdf_bytes = b"%PDF-1.4\n\
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 720 540] /Contents 4 0 R >> endobj\n\
4 0 obj << /Length 26 >> stream\n0 0 1 rg 0 0 720 540 re f\nendstream endobj\n\
xref\n0 5\n\
0000000000 65535 f \n\
0000000009 00000 n \n\
0000000058 00000 n \n\
0000000115 00000 n \n\
0000000198 00000 n \n\
trailer << /Size 5 /Root 1 0 R >>\nstartxref\n274\n%%EOF\n";
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("test.pdf");
        std::fs::write(&pdf, pdf_bytes).unwrap();
        let out = dir.path().join("out");
        let pages = render_pages(&pdf, &out, 1920, 1080).unwrap();
        assert_eq!(pages.len(), 1);
        // The page fills the whole picture, though it is smaller than it (720x540 pt).
        let img = image::open(&pages[0]).unwrap().to_rgb8();
        assert_eq!(img.dimensions(), (1440, 1080));
        for (x, y) in [(5, 5), (1434, 5), (5, 1074), (1434, 1074), (720, 540)] {
            let p = img.get_pixel(x, y).0;
            assert!(p[0] < 40 && p[1] < 40 && p[2] > 215, "{x},{y} is {p:?}, not blue");
        }
    }

    #[test]
    fn rejects_corrupt_and_missing_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope.pdf");
        assert!(render_pages(&missing, dir.path(), 1920, 1080).is_err());

        let corrupt = dir.path().join("bad.pdf");
        std::fs::write(&corrupt, b"not a pdf at all").unwrap();
        assert!(render_pages(&corrupt, dir.path(), 1920, 1080).is_err());
    }
}
