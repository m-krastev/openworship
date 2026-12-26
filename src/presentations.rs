//! Presentations (OpenLP's Presentations plugin), shown the lean way: every document becomes
//! one picture per page, made once and cached, and then behaves exactly like an image item.
//!
//! - PDF: drawn by the OS's built-in PDF renderer (`pdf.rs`) at 1920x1080 at most.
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
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
    pub pdf: crate::pdf::PdfStatus,
    /// LibreOffice's `soffice`, if found.
    pub libreoffice: Option<String>,
    /// Microsoft PowerPoint is registered for automation (Windows).
    pub powerpoint: bool,
}

pub fn capabilities() -> Capabilities {
    Capabilities {
        pdf: crate::pdf::status(),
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
    crate::speaker_notes::keep(doc, &dir, files.len());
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

/// How long one office conversion may take before it is stopped.
const CONVERT_LIMIT: Duration = Duration::from_secs(300);

fn convert_libreoffice(doc: &Path, out: &Path) -> Result<()> {
    let soffice = find_soffice().ok_or_else(|| anyhow!("LibreOffice is not installed"))?;
    let doc = std::path::absolute(doc)?;
    let out = std::path::absolute(out)?;
    let out_dir = out.parent().context("output folder")?;
    // A fresh profile for every run: a LibreOffice the user has open would otherwise swallow
    // the job, and a stuck or crashed earlier run can't hold its lock or leave it broken.
    let profile = std::env::temp_dir().join(format!("openworship-soffice-{}", uuid::Uuid::new_v4()));
    let mut cmd = Command::new(&soffice);
    cmd.arg(format!("-env:UserInstallation={}", file_url(&profile)))
        .args(["--headless", "--invisible", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
        .arg(out_dir)
        .arg(&doc);
    hide_window(&mut cmd);
    let result = run_with_timeout(cmd, CONVERT_LIMIT, |_| {});
    let _ = std::fs::remove_dir_all(&profile);
    let output = result?;
    let produced = out_dir.join(format!("{}.pdf", doc.file_stem().unwrap_or_default().to_string_lossy()));
    if produced.is_file() {
        if produced != out {
            std::fs::rename(&produced, &out)?;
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

/// Drives PowerPoint through COM. The paths come in through environment variables, never as
/// part of the script: a file name may hold any of the quote characters PowerShell knows
/// (' and the curly ones). Opens the file read-only without a window, saves it as PDF
/// (ppSaveAsPDF = 32), and quits PowerPoint only if it wasn't already showing the operator's
/// own presentations. When PowerPoint wasn't running, the script first prints the id of the
/// PowerPoint it started, so one that hangs (on a password or repair prompt nobody can see)
/// can be stopped; a PowerPoint the operator had open is never stopped.
#[cfg_attr(not(windows), allow(dead_code))]
const POWERPOINT_SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$running = @(Get-Process POWERPNT -ErrorAction SilentlyContinue).Count -gt 0
$pp = New-Object -ComObject PowerPoint.Application
if (-not $running) {
  $proc = @(Get-Process POWERPNT -ErrorAction SilentlyContinue) | Select-Object -First 1
  if ($proc) { [Console]::Out.WriteLine('OWPID=' + $proc.Id); [Console]::Out.Flush() }
}
$had = $pp.Presentations.Count
try {
  $p = $pp.Presentations.Open($env:OW_DOC, -1, 0, 0)
  $p.SaveAs($env:OW_OUT, 32)
  $p.Close()
} finally {
  if ($had -eq 0 -and $pp.Presentations.Count -eq 0) { $pp.Quit() }
}"#;

/// The PowerPoint process id the script printed (only when it started PowerPoint itself).
#[cfg_attr(not(windows), allow(dead_code))]
fn started_powerpoint_pid(stdout: &[u8]) -> Option<u32> {
    String::from_utf8_lossy(stdout).lines().find_map(|l| l.trim().strip_prefix("OWPID=")?.trim().parse().ok())
}

#[cfg(windows)]
fn convert_powerpoint(doc: &Path, out: &Path) -> Result<()> {
    if !powerpoint_installed() {
        return Err(anyhow!("PowerPoint is not installed"));
    }
    // PowerPoint resolves relative paths against its own folder, not ours.
    let doc = std::path::absolute(doc)?;
    let out = std::path::absolute(out)?;
    let mut cmd = Command::new("powershell");
    // -STA: Office COM automation wants a single-threaded apartment (said explicitly rather
    // than relying on PowerShell's default).
    cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", POWERPOINT_SCRIPT])
        .env("OW_DOC", &doc)
        .env("OW_OUT", &out);
    hide_window(&mut cmd);
    let output = run_with_timeout(cmd, CONVERT_LIMIT, |stdout| {
        if let Some(pid) = started_powerpoint_pid(stdout) {
            tracing::warn!("PowerPoint (process {pid}) did not finish the conversion in time: stopping it");
            let mut kill = Command::new("taskkill");
            kill.args(["/PID", &pid.to_string(), "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
            hide_window(&mut kill);
            let _ = kill.status();
        }
    })?;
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

struct RunOutput {
    #[allow(dead_code)] // what the program printed; the PowerPoint path reads it while it runs
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Most output kept from a converter (the rest is read and dropped).
const KEEP_OUTPUT: usize = 64 * 1024;

/// Run `cmd` with both output pipes read while it runs (a program blocks once a pipe it writes
/// to is full, so an unread pipe would hang it until the time limit). After `limit` the program
/// and every program it started are stopped (`taskkill /T` on Windows, its process group
/// elsewhere: soffice hands the work to soffice.bin), and `on_timeout` gets what it had printed
/// to stdout, to stop anything it started outside its own process tree (PowerPoint via COM).
fn run_with_timeout(mut cmd: Command, limit: Duration, on_timeout: impl FnOnce(&[u8])) -> Result<RunOutput> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn()?;
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let collect = |pipe: Option<Box<dyn Read + Send>>| {
        let buf = Arc::new(Mutex::new(Vec::new()));
        let done = done_tx.clone();
        match pipe {
            Some(mut pipe) => {
                let buf = Arc::clone(&buf);
                std::thread::spawn(move || {
                    let mut chunk = [0u8; 8192];
                    while let Ok(n) = pipe.read(&mut chunk) {
                        if n == 0 {
                            break;
                        }
                        let mut b = buf.lock().unwrap_or_else(|e| e.into_inner());
                        let room = KEEP_OUTPUT.saturating_sub(b.len());
                        b.extend_from_slice(&chunk[..n.min(room)]);
                    }
                    let _ = done.send(());
                });
            }
            None => {
                let _ = done.send(());
            }
        }
        buf
    };
    let stdout = collect(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let stderr = collect(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let take = |b: &Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *b.lock().unwrap_or_else(|e| e.into_inner()));
    let start = std::time::Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            // The pipes close when the program ends, unless something it left running still
            // holds them: don't wait long for that.
            for _ in 0..2 {
                let _ = done_rx.recv_timeout(Duration::from_secs(2));
            }
            return Ok(RunOutput { stdout: take(&stdout), stderr: take(&stderr) });
        }
        if start.elapsed() > limit {
            kill_tree(&mut child);
            on_timeout(&take(&stdout));
            return Err(anyhow!("the conversion took too long and was stopped"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Stop `child` and everything it started.
fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let mut kill = Command::new("taskkill");
        kill.args(["/PID", &child.id().to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null());
        hide_window(&mut kill);
        let _ = kill.status();
    }
    #[cfg(unix)]
    {
        // The child leads its own process group (process_group(0) above).
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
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

    #[test]
    fn powerpoint_script_takes_paths_from_the_environment() {
        // No path is ever part of the PowerShell source: quotes in file names can't break it.
        assert!(POWERPOINT_SCRIPT.contains("Open($env:OW_DOC, -1, 0, 0)"));
        assert!(POWERPOINT_SCRIPT.contains("SaveAs($env:OW_OUT, 32)"));
        assert_eq!(started_powerpoint_pid(b"OWPID=4242\r\n"), Some(4242));
        assert_eq!(started_powerpoint_pid(b"something else\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn converter_output_is_drained() {
        // 4 MB on each pipe: with unread pipes the program would block at ~64 KB until the limit.
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "head -c 4000000 /dev/zero; head -c 4000000 /dev/zero >&2; echo done >&2"]);
        let t = std::time::Instant::now();
        let out = run_with_timeout(cmd, Duration::from_secs(20), |_| panic!("timed out")).unwrap();
        assert!(t.elapsed() < Duration::from_secs(10));
        assert_eq!(out.stdout.len(), KEEP_OUTPUT);
        assert_eq!(out.stderr.len(), KEEP_OUTPUT);
    }

    #[cfg(unix)]
    #[test]
    fn timeout_stops_the_program_and_what_it_started() {
        // Like soffice, the program hands the work to a child process and waits for it.
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 60 & echo $!; wait"]);
        let mut printed = Vec::new();
        let t = std::time::Instant::now();
        let r = run_with_timeout(cmd, Duration::from_millis(500), |out| printed = out.to_vec());
        assert!(r.is_err());
        assert!(t.elapsed() < Duration::from_secs(5));
        let pid = String::from_utf8_lossy(&printed).trim().to_string();
        assert!(!pid.is_empty(), "on_timeout gets the output so far");
        std::thread::sleep(Duration::from_millis(200));
        let alive = Command::new("kill").args(["-0", &pid]).stderr(Stdio::null()).status().unwrap().success();
        assert!(!alive, "the child's own child (pid {pid}) was stopped too");
    }

    #[cfg(unix)]
    #[test]
    fn libreoffice_gets_absolute_paths_and_its_own_profile() {
        // A stand-in soffice that records its arguments, prints a lot, and writes the PDF where
        // LibreOffice would.
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("soffice");
        let log = dir.path().join("args.txt");
        let script = r#"#!/bin/sh
printf '%s\n' "$@" > "$OW_TEST_LOG"
head -c 200000 /dev/zero
for a; do last=$a; done
while [ $# -gt 0 ]; do [ "$1" = --outdir ] && od=$2; shift; done
b=$(basename "$last")
echo pdf > "$od/${b%.*}.pdf"
"#;
        std::fs::write(&fake, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let doc = dir.path().join("Pastor\u{2019}s 'talk'.odp");
        std::fs::write(&doc, b"x").unwrap();
        let out = dir.path().join("o").join("document.pdf");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        // SAFETY: only this test reads these variables.
        unsafe {
            std::env::set_var("OPENWORSHIP_SOFFICE", &fake);
            std::env::set_var("OW_TEST_LOG", &log);
        }
        let r = convert_libreoffice(&doc, &out);
        unsafe { std::env::remove_var("OPENWORSHIP_SOFFICE") };
        r.unwrap();
        assert!(out.is_file());
        let args = std::fs::read_to_string(&log).unwrap();
        let profile = args.lines().find_map(|l| l.strip_prefix("-env:UserInstallation=")).unwrap().to_string();
        assert!(profile.contains("openworship-soffice-"), "{profile}");
        let last = args.lines().last().unwrap();
        assert!(last.ends_with("Pastor\u{2019}s 'talk'.odp") && Path::new(last).is_absolute(), "{last}");
        let name = profile.rsplit('/').next().unwrap();
        assert!(name.starts_with("openworship-soffice-"), "{name}");
        assert!(!std::env::temp_dir().join(name).exists(), "the profile folder is removed afterwards");
    }
}

