//! PDF pages to pictures with PDFium, the PDF engine inside Chrome.
//!
//! OpenLP 3.1 renders PDFs with PyMuPDF; OpenWorship uses PDFium because it is BSD-licensed
//! (it can ship next to OpenWorship), is one ~8 MB library with no other files, renders
//! quickly on old CPUs and gets fonts and transparency right. It is loaded at run time, so
//! OpenWorship still starts without it (PDFs then say what is missing). Only the dozen C
//! functions needed to draw a page are used.
//!
//! OpenWorship never downloads PDFium: the packages put it next to the program (pdfium.dll
//! next to openworship.exe on Windows; scripts/package*.sh, scripts/package.ps1). Where it is
//! looked for: `OPENWORSHIP_PDFIUM`, next to the OpenWorship program (and inside the macOS app
//! bundle), the folder older versions downloaded it into (so those installs keep working),
//! then `PATH`.

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
const LIB_NAME: &str = "pdfium.dll";
#[cfg(target_os = "macos")]
const LIB_NAME: &str = "libpdfium.dylib";
#[cfg(all(unix, not(target_os = "macos")))]
const LIB_NAME: &str = "libpdfium.so";

type Doc = *mut c_void;
type Page = *mut c_void;
type Bitmap = *mut c_void;

/// The PDFium functions OpenWorship calls (`extern "system"` = PDFium's FPDF_CALLCONV:
/// __stdcall on 32-bit Windows, the C convention everywhere else).
struct Api {
    _lib: libloading::Library,
    load_document: unsafe extern "system" fn(*const c_char, *const c_char) -> Doc,
    get_last_error: unsafe extern "system" fn() -> c_ulong,
    get_page_count: unsafe extern "system" fn(Doc) -> c_int,
    load_page: unsafe extern "system" fn(Doc, c_int) -> Page,
    page_width: unsafe extern "system" fn(Page) -> f32,
    page_height: unsafe extern "system" fn(Page) -> f32,
    bitmap_create: unsafe extern "system" fn(c_int, c_int, c_int) -> Bitmap,
    bitmap_fill_rect: unsafe extern "system" fn(Bitmap, c_int, c_int, c_int, c_int, c_ulong) -> c_int,
    render_page: unsafe extern "system" fn(Bitmap, Page, c_int, c_int, c_int, c_int, c_int, c_int),
    bitmap_buffer: unsafe extern "system" fn(Bitmap) -> *mut c_void,
    bitmap_stride: unsafe extern "system" fn(Bitmap) -> c_int,
    bitmap_destroy: unsafe extern "system" fn(Bitmap),
    close_page: unsafe extern "system" fn(Page),
    close_document: unsafe extern "system" fn(Doc),
}

// PDFium is not thread-safe: every call goes through the one `Mutex<Option<Arc<Api>>>` below
// and rendering holds `RENDER` for the whole document.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: Mutex<Option<Arc<Api>>> = Mutex::new(None);
static RENDER: Mutex<()> = Mutex::new(());
/// Why the PDFium that was found could not be loaded (a damaged or wrong-architecture copy).
static LOAD_ERROR: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
pub struct PdfiumStatus {
    pub available: bool,
    pub path: Option<String>,
    /// The file the OpenWorship package puts next to the program ("pdfium.dll" on Windows), for
    /// the "PDF support not found" message.
    pub expected_files: &'static str,
    /// Why the PDFium found could not be loaded, if it couldn't.
    pub error: Option<String>,
}

/// Folder where older versions of OpenWorship downloaded PDFium to. Nothing is downloaded any
/// more, but a copy there is still used.
fn managed_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("OpenWorship").join("pdfium"))
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("OPENWORSHIP_PDFIUM") {
        out.push(PathBuf::from(p));
    }
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(exe_dir.join(LIB_NAME));
        if let Some(contents) = exe_dir.parent() {
            out.push(contents.join("Frameworks").join(LIB_NAME));
            out.push(contents.join("Resources").join(LIB_NAME));
        }
    }
    if let Some(d) = managed_dir() {
        out.push(d.join(LIB_NAME));
    }
    if let Some(path) = std::env::var_os("PATH") {
        out.extend(std::env::split_paths(&path).map(|dir| dir.join(LIB_NAME)));
    }
    out
}

fn find_library() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

fn load(path: &Path) -> Result<Api> {
    // SAFETY: loading a library runs its initialisers; PDFium's are plain C++ statics. The
    // symbols are looked up with the exact signatures from fpdfview.h, and the function
    // pointers are only used while `_lib` (kept in the same struct) is loaded.
    unsafe {
        let lib = libloading::Library::new(path).with_context(|| format!("loading {}", path.display()))?;
        fn get<T: Copy>(lib: &libloading::Library, path: &Path, name: &str) -> Result<T> {
            let sym = unsafe { lib.get::<T>(format!("{name}\0").as_bytes()) }
                .with_context(|| format!("{} has no {name}", path.display()))?;
            Ok(*sym)
        }
        macro_rules! sym {
            ($name:literal) => {
                get(&lib, path, $name)?
            };
        }
        let init: unsafe extern "system" fn() = sym!("FPDF_InitLibrary");
        let api = Api {
            load_document: sym!("FPDF_LoadDocument"),
            get_last_error: sym!("FPDF_GetLastError"),
            get_page_count: sym!("FPDF_GetPageCount"),
            load_page: sym!("FPDF_LoadPage"),
            page_width: sym!("FPDF_GetPageWidthF"),
            page_height: sym!("FPDF_GetPageHeightF"),
            bitmap_create: sym!("FPDFBitmap_Create"),
            bitmap_fill_rect: sym!("FPDFBitmap_FillRect"),
            render_page: sym!("FPDF_RenderPageBitmap"),
            bitmap_buffer: sym!("FPDFBitmap_GetBuffer"),
            bitmap_stride: sym!("FPDFBitmap_GetStride"),
            bitmap_destroy: sym!("FPDFBitmap_Destroy"),
            close_page: sym!("FPDF_ClosePage"),
            close_document: sym!("FPDF_CloseDocument"),
            _lib: lib,
        };
        init();
        Ok(api)
    }
}

/// PDFium, loaded on first use.
fn api() -> Result<Arc<Api>> {
    let mut guard = API.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = guard.as_ref() {
        return Ok(Arc::clone(a));
    }
    let path = find_library().ok_or_else(|| {
        anyhow!("PDF support (PDFium) was not found: the OpenWorship package has {LIB_NAME} next to the program")
    })?;
    let loaded = load(&path);
    *LOAD_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = loaded.as_ref().err().map(|e| format!("{e:#}"));
    let a = Arc::new(loaded?);
    tracing::info!("Using PDFium at {}", path.display());
    *guard = Some(Arc::clone(&a));
    Ok(a)
}

pub fn status() -> PdfiumStatus {
    let path = find_library();
    PdfiumStatus {
        available: path.is_some(),
        path: path.map(|p| p.display().to_string()),
        expected_files: LIB_NAME,
        error: LOAD_ERROR.lock().unwrap_or_else(|e| e.into_inner()).clone(),
    }
}

/// How each page was drawn: its pixel size inside the `max_w` x `max_h` box.
fn fit(pw: f32, ph: f32, max_w: u32, max_h: u32) -> (c_int, c_int) {
    let (pw, ph) = (pw.max(1.0) as f64, ph.max(1.0) as f64);
    let s = (max_w as f64 / pw).min(max_h as f64 / ph);
    (((pw * s).round() as c_int).max(1), ((ph * s).round() as c_int).max(1))
}

/// A PDF with more pages than this is refused: a tiny file can list millions of pages, and each
/// page drawn is a picture on disk.
const MAX_PAGES: c_int = 2000;

/// The PDFium handles below are closed by `Drop`, exactly once, on every path out of
/// `render_pages` (an error, an early return or a panic), and always before the `Api` they
/// borrow: a bitmap and its page before the next page, every page before the document.
struct DocHandle<'a> {
    api: &'a Api,
    h: Doc,
}

impl Drop for DocHandle<'_> {
    fn drop(&mut self) {
        // SAFETY: `h` is a non-null document from FPDF_LoadDocument, closed only here.
        unsafe { (self.api.close_document)(self.h) }
    }
}

struct PageHandle<'a> {
    api: &'a Api,
    h: Page,
}

impl Drop for PageHandle<'_> {
    fn drop(&mut self) {
        // SAFETY: `h` is a non-null page from FPDF_LoadPage, closed only here, while its
        // document is still open (the document handle outlives every page handle).
        unsafe { (self.api.close_page)(self.h) }
    }
}

struct BitmapHandle<'a> {
    api: &'a Api,
    h: Bitmap,
}

impl Drop for BitmapHandle<'_> {
    fn drop(&mut self) {
        // SAFETY: `h` is a non-null bitmap from FPDFBitmap_Create, destroyed only here.
        unsafe { (self.api.bitmap_destroy)(self.h) }
    }
}

/// Draw every page of `pdf` into `out_dir` as `page-001.jpg`, `page-002.jpg`, ... fitted inside
/// `max_w` x `max_h` pixels on white. Returns the files in page order. One page is in memory at
/// a time (about 14 MB at 1920x1080).
pub fn render_pages(pdf: &Path, out_dir: &Path, max_w: u32, max_h: u32) -> Result<Vec<PathBuf>> {
    let api = api()?;
    let api: &Api = &api;
    let _one_at_a_time = RENDER.lock().unwrap_or_else(|e| e.into_inner());
    std::fs::create_dir_all(out_dir)?;
    // FPDF_LoadDocument takes a UTF-8 path on every platform.
    let c_path = CString::new(pdf.to_string_lossy().as_bytes()).context("path contains a NUL byte")?;
    // SAFETY: `c_path` is a valid NUL-terminated string for the duration of the call; no password.
    let doc = unsafe { (api.load_document)(c_path.as_ptr(), std::ptr::null()) };
    if doc.is_null() {
        // SAFETY: plain query of PDFium's last error.
        let code = unsafe { (api.get_last_error)() };
        return Err(anyhow!(match code {
            2 => "the PDF file could not be opened".to_string(),
            3 => "the file is not a valid PDF".to_string(),
            4 => "the PDF is password protected".to_string(),
            5 => "the PDF's security settings are not supported".to_string(),
            c => format!("PDFium could not open the PDF (error {c})"),
        }));
    }
    let doc = DocHandle { api, h: doc };
    // SAFETY: `doc.h` is an open document.
    let count = unsafe { (api.get_page_count)(doc.h) }.max(0);
    if count > MAX_PAGES {
        return Err(anyhow!("the PDF has {count} pages; at most {MAX_PAGES} can be shown"));
    }
    let mut files = Vec::new();
    for i in 0..count {
        // SAFETY: `doc.h` is open and 0 <= i < page count.
        let page = unsafe { (api.load_page)(doc.h, i) };
        if page.is_null() {
            return Err(anyhow!("page {} could not be read", i + 1));
        }
        let page = PageHandle { api, h: page };
        // SAFETY: `page.h` is an open page.
        let (pw, ph) = unsafe { ((api.page_width)(page.h), (api.page_height)(page.h)) };
        let (w, h) = fit(pw, ph, max_w, max_h);
        // SAFETY: plain allocation; null on failure (checked).
        let bmp = unsafe { (api.bitmap_create)(w, h, 0) };
        if bmp.is_null() {
            return Err(anyhow!("out of memory drawing page {}", i + 1));
        }
        let bmp = BitmapHandle { api, h: bmp };
        // SAFETY: `bmp.h` is a w x h bitmap and `page.h` an open page; the rectangle is the
        // whole bitmap.
        unsafe {
            (api.bitmap_fill_rect)(bmp.h, 0, 0, w, h, 0xFFFF_FFFF);
            // FPDF_ANNOT: draw annotations (form fields, stamps) as a PDF viewer does.
            (api.render_page)(bmp.h, page.h, 0, 0, w, h, 0, 0x01);
        }
        let rgb = bitmap_rgb(api, &bmp, w, h).with_context(|| format!("page {}", i + 1))?;
        drop(bmp);
        drop(page);
        let out = out_dir.join(format!("page-{:03}.jpg", i + 1));
        let img = image::RgbImage::from_raw(w as u32, h as u32, rgb).context("bitmap size")?;
        let tmp = out.with_extension("jpg.tmp");
        let saved = (|| -> Result<()> {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 92).encode_image(&img)?;
            drop(f);
            std::fs::rename(&tmp, &out)?;
            Ok(())
        })();
        if let Err(e) = saved {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        files.push(out);
    }
    Ok(files)
}

/// The bitmap's pixels as RGB. PDFium bitmaps are BGRx, `stride` bytes per row; the buffer and
/// stride are checked before the memory is read.
fn bitmap_rgb(api: &Api, bmp: &BitmapHandle, w: c_int, h: c_int) -> Result<Vec<u8>> {
    let (w, h) = (usize::try_from(w)?, usize::try_from(h)?);
    // SAFETY: `bmp.h` is a live bitmap.
    let (ptr, stride) = unsafe { ((api.bitmap_buffer)(bmp.h) as *const u8, (api.bitmap_stride)(bmp.h)) };
    let row = w.checked_mul(4).ok_or_else(|| anyhow!("bitmap too wide"))?;
    let stride = usize::try_from(stride).ok().filter(|s| *s >= row).ok_or_else(|| anyhow!("PDFium returned a bitmap with stride {stride}"))?;
    if ptr.is_null() {
        return Err(anyhow!("PDFium returned a bitmap without pixels"));
    }
    let len = stride.checked_mul(h).ok_or_else(|| anyhow!("bitmap too big"))?;
    // SAFETY: PDFium owns `len` = stride * height readable bytes at `ptr` while the bitmap is
    // alive (it is borrowed for this whole function), and the slice is only read.
    let buf = unsafe { std::slice::from_raw_parts(ptr, len) };
    let mut rgb = Vec::with_capacity(w * h * 3);
    for line in buf.chunks_exact(stride) {
        for px in line[..row].chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    Ok(rgb)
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
    }

    /// Bad and odd PDFs give errors (or small pictures), never a crash, with real PDFium:
    /// OPENWORSHIP_PDFIUM=/path/libpdfium.dylib OW_TEST_PDF_DIR=/dir/with/pdfs cargo test pdf::tests::odd_pdfs -- --ignored
    /// The folder holds ok.pdf, corrupt.pdf, encrypted.pdf (user password), zero-pages.pdf,
    /// huge-page.pdf (an enormous MediaBox), nan-page.pdf (an empty MediaBox) and
    /// many-pages.pdf (5000 pages).
    #[test]
    #[ignore]
    fn odd_pdfs() {
        let dir = PathBuf::from(std::env::var("OW_TEST_PDF_DIR").expect("OW_TEST_PDF_DIR"));
        let out = tempfile::tempdir().unwrap();
        let run = |name: &str| render_pages(&dir.join(name), &out.path().join(name), 1920, 1080);
        assert_eq!(run("ok.pdf").unwrap().len(), 1);
        assert!(run("corrupt.pdf").unwrap_err().to_string().contains("not a valid PDF"));
        assert!(run("encrypted.pdf").unwrap_err().to_string().contains("password"));
        assert!(run("zero-pages.pdf").unwrap().is_empty());
        for name in ["huge-page.pdf", "nan-page.pdf"] {
            let pages = run(name).unwrap();
            let (w, h) = image::image_dimensions(&pages[0]).unwrap();
            assert!((1..=1920).contains(&w) && (1..=1080).contains(&h), "{name}: {w}x{h}");
        }
        assert!(run("many-pages.pdf").unwrap_err().to_string().contains("5000 pages"));
        // Still works after all that (no handle left open, the lock not poisoned).
        assert_eq!(run("ok.pdf").unwrap().len(), 1);
    }

    /// Renders a real PDF when PDFium and a test file are available:
    /// OPENWORSHIP_PDFIUM=/path/libpdfium.dylib OW_TEST_PDF=/path/x.pdf cargo test pdf::tests::renders -- --ignored
    #[test]
    #[ignore]
    fn renders() {
        let pdf = PathBuf::from(std::env::var("OW_TEST_PDF").expect("OW_TEST_PDF"));
        let dir = tempfile::tempdir().unwrap();
        let pages = render_pages(&pdf, dir.path(), 1920, 1080).unwrap();
        assert!(!pages.is_empty());
        for p in &pages {
            let (w, h) = image::image_dimensions(p).unwrap();
            assert!(w <= 1920 && h <= 1080 && (w == 1920 || h == 1080), "{w}x{h}");
        }
    }
}
