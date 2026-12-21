//! PDF pages to pictures with PDFium, the PDF engine inside Chrome.
//!
//! OpenLP 3.1 renders PDFs with PyMuPDF; OpenWorship uses PDFium because it is BSD-licensed
//! (it can ship next to OpenWorship), is one ~8 MB library with no other files, renders
//! quickly on old CPUs and gets fonts and transparency right. It is loaded at run time, so
//! OpenWorship still starts without it (PDFs then say so, with a button to download it). Only
//! the dozen C functions needed to draw a page are used.
//!
//! Where PDFium is looked for: `OPENWORSHIP_PDFIUM`, next to the OpenWorship program (the
//! packages put it there), then the copy OpenWorship downloads into its app-data folder.

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The pdfium-binaries release OpenWorship downloads (https://github.com/bblanchon/pdfium-binaries),
/// pinned with GitHub's SHA-256 digests. Keep in step with scripts/package.*.
const PDFIUM_RELEASE: &str = "chromium/8218";
const PDFIUM_DOWNLOADS: &[(&str, &str, &str, &str)] = &[
    // (os, arch, asset, sha256)
    ("windows", "x86_64", "pdfium-win-x64.tgz", "b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec"),
    ("windows", "x86", "pdfium-win-x86.tgz", "eb885c39a8eb766e0e6d5a1281b377650bb46498c258cea7c1d7e5a116792d75"),
    ("windows", "aarch64", "pdfium-win-arm64.tgz", "72514821b33ee659bbd7715ccfdd8764130045255a3220bf3081b2181d9a16de"),
    ("macos", "aarch64", "pdfium-mac-arm64.tgz", "2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f"),
    ("macos", "x86_64", "pdfium-mac-x64.tgz", "29112f4f2ea351b8285ca62dacbcbd825f184f914cbe8486b1de4a4c85013082"),
    ("linux", "x86_64", "pdfium-linux-x64.tgz", "56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b"),
];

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
static DOWNLOAD: Mutex<DownloadState> = Mutex::new(DownloadState { running: false, error: None });

struct DownloadState {
    running: bool,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PdfiumStatus {
    pub available: bool,
    pub path: Option<String>,
    /// PDFium can be downloaded from inside OpenWorship on this platform.
    pub downloadable: bool,
    pub downloading: bool,
    pub error: Option<String>,
}

fn download_asset() -> Option<(&'static str, &'static str)> {
    PDFIUM_DOWNLOADS
        .iter()
        .find(|(os, arch, _, _)| *os == std::env::consts::OS && *arch == std::env::consts::ARCH)
        .map(|(_, _, a, s)| (*a, *s))
}

/// Folder where OpenWorship keeps the PDFium it downloads.
pub fn managed_dir() -> Option<PathBuf> {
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

/// PDFium, loaded on first use (and again after a download).
fn api() -> Result<Arc<Api>> {
    let mut guard = API.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = guard.as_ref() {
        return Ok(Arc::clone(a));
    }
    let path = find_library().ok_or_else(|| anyhow!("PDF support (PDFium) is not installed"))?;
    let a = Arc::new(load(&path)?);
    tracing::info!("Using PDFium at {}", path.display());
    *guard = Some(Arc::clone(&a));
    Ok(a)
}

pub fn status() -> PdfiumStatus {
    let dl = DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
    let path = find_library();
    PdfiumStatus {
        available: path.is_some(),
        path: path.map(|p| p.display().to_string()),
        downloadable: download_asset().is_some(),
        downloading: dl.running,
        error: dl.error.clone(),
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

/// Download PDFium into OpenWorship's app-data folder (pinned release, checked by SHA-256).
pub async fn download() -> Result<PdfiumStatus> {
    let (asset, sha) = download_asset().ok_or_else(|| anyhow!("no PDFium download for this platform"))?;
    {
        let mut dl = DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
        if dl.running {
            return Ok(status());
        }
        dl.running = true;
        dl.error = None;
    }
    let result = download_inner(asset, sha).await;
    {
        let mut dl = DOWNLOAD.lock().unwrap_or_else(|e| e.into_inner());
        dl.running = false;
        dl.error = result.as_ref().err().map(|e| format!("{e:#}"));
    }
    result.map(|_| status())
}

async fn download_inner(asset: &str, sha: &str) -> Result<PathBuf> {
    use sha2::{Digest, Sha256};
    let url = format!("https://github.com/bblanchon/pdfium-binaries/releases/download/{PDFIUM_RELEASE}/{asset}");
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(600)).build()?;
    let resp = client.get(&url).send().await.with_context(|| format!("GET {url}"))?;
    if !resp.status().is_success() {
        return Err(anyhow!("{url} answered {}", resp.status()));
    }
    let bytes = resp.bytes().await?;
    let got = format!("{:x}", Sha256::digest(&bytes));
    if got != sha {
        return Err(anyhow!("PDFium download {asset} has checksum {got}, expected {sha}"));
    }
    let dir = managed_dir().ok_or_else(|| anyhow!("no app-data folder"))?;
    tokio::task::spawn_blocking(move || {
        let lib = extract_from_tgz(&bytes, LIB_NAME)?.ok_or_else(|| anyhow!("the download has no {LIB_NAME}"))?;
        std::fs::create_dir_all(&dir)?;
        let out = dir.join(LIB_NAME);
        let tmp = dir.join(format!("{LIB_NAME}.part"));
        std::fs::write(&tmp, lib)?;
        std::fs::rename(&tmp, &out)?;
        if let Some(lic) = extract_from_tgz(&bytes, "LICENSE")? {
            let _ = std::fs::write(dir.join("PDFIUM-LICENSE.txt"), lic);
        }
        // Check it really loads on this computer.
        drop(api()?);
        Ok(out)
    })
    .await?
}

/// Read one file (matched by its last path component) out of a .tgz. Plain ustar/GNU tar is
/// all pdfium-binaries uses; this avoids depending on a `tar` program (Windows 7 has none).
fn extract_from_tgz(tgz: &[u8], file_name: &str) -> Result<Option<Vec<u8>>> {
    use std::io::Read;
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(tgz).read_to_end(&mut tar)?;
    let mut pos = 0;
    let mut long_name: Option<String> = None;
    while pos + 512 <= tar.len() {
        let h = &tar[pos..pos + 512];
        if h.iter().all(|&b| b == 0) {
            break;
        }
        let field = |a: usize, b: usize| String::from_utf8_lossy(&h[a..b]).trim_end_matches('\0').to_string();
        let size = u64::from_str_radix(field(124, 136).trim(), 8).unwrap_or(0) as usize;
        let kind = h[156];
        let data_start = pos + 512;
        let data_end = (data_start + size).min(tar.len());
        let name = match long_name.take() {
            Some(n) => n,
            None => {
                let prefix = field(345, 500);
                let n = field(0, 100);
                if prefix.is_empty() { n } else { format!("{prefix}/{n}") }
            }
        };
        if kind == b'L' {
            long_name = Some(String::from_utf8_lossy(&tar[data_start..data_end]).trim_end_matches('\0').to_string());
        } else if (kind == b'0' || kind == 0) && name.rsplit('/').next() == Some(file_name) {
            return Ok(Some(tar[data_start..data_end].to_vec()));
        }
        pos = data_start + size.div_ceil(512) * 512;
    }
    Ok(None)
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

    #[test]
    fn reads_tgz() {
        use std::io::Write;
        // Build a tiny tar with one file in a folder, then gzip it.
        let mut tar = vec![0u8; 512];
        let name = b"lib/libpdfium.dylib";
        tar[..name.len()].copy_from_slice(name);
        tar[124..135].copy_from_slice(b"00000000005");
        tar[156] = b'0';
        tar.extend_from_slice(b"hello");
        tar.resize(1024, 0);
        tar.extend_from_slice(&[0u8; 1024]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar).unwrap();
        let tgz = gz.finish().unwrap();
        assert_eq!(extract_from_tgz(&tgz, "libpdfium.dylib").unwrap().as_deref(), Some(&b"hello"[..]));
        assert_eq!(extract_from_tgz(&tgz, "pdfium.dll").unwrap(), None);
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
