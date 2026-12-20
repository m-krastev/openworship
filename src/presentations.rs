//! Presentations (OpenLP's Presentations plugin), shown the lean way: every document becomes
//! one picture per page, made once and cached, and then behaves exactly like an image item.
//!
//! - PDF: drawn by PDFium (`pdf.rs`) at 1920x1080 at most.
//! - PowerPoint (.pptx/.ppt/.pps/.ppsx) and Impress (.odp): first converted to PDF by the office
//!   program installed on this computer: Microsoft PowerPoint (Windows, through its COM
//!   automation, as OpenLP's PowerPoint controller drives it) or LibreOffice (`soffice
//!   --headless --convert-to pdf`, any system). OpenLP instead runs those programs live, with
//!   their animations; here a deck plays as still pages.
//!
//! Pages live in `<cache>/OpenWorship/presentations/<sha256 of the file>/`: a changed file gets
//! new pages, an unchanged one is never drawn twice.

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use crate::model::{ServiceItem, ServiceItemKind};

/// Documents the Presentations library accepts.
pub const EXTENSIONS: &[&str] = &["pdf", "pptx", "ppt", "pps", "ppsx", "pptm", "odp"];

/// Page pictures are made to fit this box once; smaller sizes come from the picture cache.
const PAGE_W: u32 = 1920;
const PAGE_H: u32 = 1080;

static CONVERT: Mutex<()> = Mutex::new(());

pub fn is_presentation(p: &Path) -> bool {
    ext_of(p).is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
}

fn ext_of(p: &Path) -> Option<String> {
    p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase())
}

pub fn cache_root() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("OpenWorship")
        .join("presentations")
}

/// What this computer can show, for the Presentations tab.
#[derive(Debug, Clone, Serialize)]
pub struct Capabilities {
    pub pdfium: crate::pdf::PdfiumStatus,
    /// LibreOffice's `soffice`, if found.
    pub libreoffice: Option<String>,
    /// Microsoft PowerPoint is registered for automation (Windows).
    pub powerpoint: bool,
}

pub fn capabilities() -> Capabilities {
    Capabilities {
        pdfium: crate::pdf::status(),
        libreoffice: find_soffice().map(|p| p.display().to_string()),
        powerpoint: powerpoint_installed(),
    }
}

/// The cached pages of `doc` if it was drawn before (no work done).
pub fn cached_pages(hash: &str) -> Option<Vec<PathBuf>> {
    let dir = cache_root().join(hash);
    let count: usize = std::fs::read_to_string(dir.join("pages.txt")).ok()?.trim().parse().ok()?;
    let pages: Vec<PathBuf> = (1..=count).map(|i| dir.join(format!("page-{i:03}.jpg"))).collect();
    pages.iter().all(|p| p.is_file()).then_some(pages)
}

/// The page pictures for `doc`, drawing them (and converting the document first) if needed.
/// Slow the first time (seconds for a PDF, longer for a PowerPoint conversion): call it off
/// the async workers.
pub fn pages(doc: &Path) -> Result<Vec<PathBuf>> {
    if !doc.is_file() {
        return Err(anyhow!("{} no longer exists", doc.display()));
    }
    let hash = crate::db::media::sha256_file(doc)?;
    if let Some(p) = cached_pages(&hash) {
        return Ok(p);
    }
    let _one_at_a_time = CONVERT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = cached_pages(&hash) {
        return Ok(p);
    }
    let dir = cache_root().join(&hash);
    std::fs::create_dir_all(&dir)?;
    let pdf = match ext_of(doc).as_deref() {
        Some("pdf") => doc.to_path_buf(),
        Some(_) => {
            let out = dir.join("document.pdf");
            if !out.is_file() {
                convert_to_pdf(doc, &out)?;
            }
            out
        }
        None => return Err(anyhow!("unknown document type")),
    };
    let files = crate::pdf::render_pages(&pdf, &dir, PAGE_W, PAGE_H)?;
    if files.is_empty() {
        return Err(anyhow!("the document has no pages"));
    }
    std::fs::write(dir.join("pages.txt"), files.len().to_string())?;
    tracing::info!("Presentation {} drawn as {} pages", doc.display(), files.len());
    Ok(files)
}

/// A service item showing `doc` page by page.
pub fn service_item(doc: &Path, pages: &[PathBuf]) -> ServiceItem {
    let title = doc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Pages have no text of their own: the slide lists show the page picture and number.
    crate::pictures::picture_item(ServiceItemKind::Presentation, &title, pages.iter().map(|p| (p.clone(), String::new())).collect(), Some(doc))
}

fn is_powerpoint_file(doc: &Path) -> bool {
    matches!(ext_of(doc).as_deref(), Some("pptx" | "ppt" | "pps" | "ppsx" | "pptm"))
}

/// Convert an office document to PDF with whichever program is here. PowerPoint files try
/// PowerPoint first (exact rendering), then LibreOffice; Impress files the other way round.
fn convert_to_pdf(doc: &Path, out: &Path) -> Result<()> {
    let mut errors = Vec::new();
    let order: [fn(&Path, &Path) -> Result<()>; 2] =
        if is_powerpoint_file(doc) { [convert_powerpoint, convert_libreoffice] } else { [convert_libreoffice, convert_powerpoint] };
    for f in order {
        match f(doc, out) {
            Ok(()) if out.is_file() => return Ok(()),
            Ok(()) => errors.push("no PDF was written".to_string()),
            Err(e) => errors.push(format!("{e:#}")),
        }
    }
    Err(anyhow!("could not convert {}: {}", doc.display(), errors.join("; ")))
}

fn find_soffice() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("OPENWORSHIP_SOFFICE") {
        c.push(PathBuf::from(p));
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(pf) = std::env::var_os(var) {
                c.push(PathBuf::from(pf).join("LibreOffice").join("program").join("soffice.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        c.push(PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice"));
    } else {
        c.push(PathBuf::from("/usr/bin/soffice"));
        c.push(PathBuf::from("/usr/bin/libreoffice"));
        c.push(PathBuf::from("/usr/local/bin/soffice"));
        c.push(PathBuf::from("/snap/bin/libreoffice"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            c.push(dir.join(if cfg!(windows) { "soffice.exe" } else { "soffice" }));
        }
    }
    c.into_iter().find(|p| p.is_file())
}

/// `file:///C:/x%20y/` for LibreOffice's -env:UserInstallation.
fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let enc: String = s
        .split('/')
        .map(|seg| urlencoding::encode(seg).into_owned())
        .collect::<Vec<_>>()
        .join("/")
        .replace("%3A", ":");
    if enc.starts_with('/') { format!("file://{enc}") } else { format!("file:///{enc}") }
}

fn convert_libreoffice(doc: &Path, out: &Path) -> Result<()> {
    let soffice = find_soffice().ok_or_else(|| anyhow!("LibreOffice is not installed"))?;
    let out_dir = out.parent().context("output folder")?;
    // A profile of our own: a LibreOffice the user has open would otherwise swallow the job.
    let profile = cache_root().join("libreoffice-profile");
    let mut cmd = Command::new(&soffice);
    cmd.arg(format!("-env:UserInstallation={}", file_url(&profile)))
        .args(["--headless", "--invisible", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
        .arg(out_dir)
        .arg(doc);
    hide_window(&mut cmd);
    let output = run_with_timeout(cmd, std::time::Duration::from_secs(300))?;
    let produced = out_dir.join(format!("{}.pdf", doc.file_stem().unwrap_or_default().to_string_lossy()));
    if produced.is_file() {
        if produced != out {
            std::fs::rename(&produced, out)?;
        }
        return Ok(());
    }
    Err(anyhow!("LibreOffice did not convert it: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

#[cfg(windows)]
fn powerpoint_installed() -> bool {
    let mut cmd = Command::new("reg");
    cmd.args(["query", r"HKCR\PowerPoint.Application\CLSID"]);
    hide_window(&mut cmd);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

#[cfg(not(windows))]
fn powerpoint_installed() -> bool {
    // PowerPoint for Mac can only be driven by opening its window: not used.
    false
}

#[cfg(windows)]
fn convert_powerpoint(doc: &Path, out: &Path) -> Result<()> {
    if !powerpoint_installed() {
        return Err(anyhow!("PowerPoint is not installed"));
    }
    let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
    // Open read-only without a window, save as PDF (ppSaveAsPDF = 32), and quit PowerPoint only
    // if it wasn't already showing the operator's own presentations.
    let script = format!(
        "$ErrorActionPreference = 'Stop'\n\
         $pp = New-Object -ComObject PowerPoint.Application\n\
         $had = $pp.Presentations.Count\n\
         try {{\n\
           $p = $pp.Presentations.Open('{}', -1, 0, 0)\n\
           $p.SaveAs('{}', 32)\n\
           $p.Close()\n\
         }} finally {{\n\
           if ($had -eq 0 -and $pp.Presentations.Count -eq 0) {{ $pp.Quit() }}\n\
         }}",
        q(doc),
        q(out)
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    hide_window(&mut cmd);
    let output = run_with_timeout(cmd, std::time::Duration::from_secs(300))?;
    if out.is_file() {
        Ok(())
    } else {
        Err(anyhow!("PowerPoint did not convert it: {}", String::from_utf8_lossy(&output.stderr).trim()))
    }
}

#[cfg(not(windows))]
fn convert_powerpoint(_doc: &Path, _out: &Path) -> Result<()> {
    Err(anyhow!("PowerPoint conversion is only available on Windows"))
}

fn hide_window(_cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        _cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

fn run_with_timeout(mut cmd: Command, limit: std::time::Duration) -> Result<std::process::Output> {
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let start = std::time::Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(anyhow!("the conversion took too long and was stopped"));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// OpenLP's own thumbnails for a presentation (`Data/presentations/thumbnails/<sha256>/`), used
/// as the list icon when OpenWorship hasn't drawn the document (e.g. the file is on another PC).
pub fn openlp_icon(data_dir: &Path, hash: &str) -> Option<PathBuf> {
    let dir = data_dir.join("presentations").join("thumbnails").join(hash);
    ["icon.png", "slide1.png"].iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls() {
        assert_eq!(file_url(Path::new("/tmp/a b")), "file:///tmp/a%20b");
        assert_eq!(file_url(Path::new(r"C:\Users\x y\p")), "file:///C:/Users/x%20y/p");
        assert!(is_presentation(Path::new("x.PPTX")));
        assert!(!is_presentation(Path::new("x.key")));
    }
}
