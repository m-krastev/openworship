//! Replacing a file in one step: write a temporary file in the same folder, flush it to disk,
//! then rename it over the old one (a rename within a folder is atomic on NTFS and Unix file
//! systems). A crash, a power cut or a full disk leaves the old file or the new one, never half
//! of either. One copy of this for every file OpenWorship keeps (sidecar JSON files, overlays,
//! network access settings, backups, restored files).
//!
//! On Windows a virus scanner, indexer or sync client that has just opened the new file (or the
//! old one) makes the rename fail with a sharing violation for a moment: it is tried again.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// How often and how long a busy rename is tried again (at most about 2 s in all).
const RENAME_TRIES: u32 = 10;
const RENAME_PAUSE: Duration = Duration::from_millis(200);

/// Numbers the temporary files, so two writers never share one.
static SEQ: AtomicU64 = AtomicU64::new(0);

/// Another program has the file open for a moment: worth trying again. On Windows that is
/// ERROR_ACCESS_DENIED (5, what `PermissionDenied` stands for), ERROR_SHARING_VIOLATION (32) or
/// ERROR_LOCK_VIOLATION (33). Elsewhere a failed rename doesn't get better by waiting.
pub fn is_busy(e: &std::io::Error) -> bool {
    #[cfg(windows)]
    {
        e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32) | Some(33))
    }
    #[cfg(not(windows))]
    {
        let _ = e;
        false
    }
}

/// `std::fs::rename`, tried again for a moment while the file is busy (see [`is_busy`]).
pub fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_with(from, to, &mut |a, b| std::fs::rename(a, b))
}

fn rename_with(from: &Path, to: &Path, rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if tries < RENAME_TRIES && is_busy(&e) => {
                tries += 1;
                std::thread::sleep(RENAME_PAUSE);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Make a rename in `dir` survive a power cut (Unix: the folder's entry is flushed; Windows
/// has no folder handles for this and NTFS journals the rename).
pub fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// A new temporary file next to `path`, with a name nobody else uses, created only if nothing
/// (not even a symlink) is there yet.
fn temp_next_to(path: &Path, private: bool) -> std::io::Result<(PathBuf, std::fs::File)> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no file name"))?.to_string_lossy().into_owned();
    let mut attempts = 0;
    loop {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.{}-{n}.tmp", std::process::id()));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        match opts.open(&tmp) {
            Ok(f) => return Ok((tmp, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempts < 1000 => attempts += 1,
            Err(e) => return Err(e),
        }
    }
}

fn write_impl(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let (tmp, mut f) = temp_next_to(path, private)?;
    let written = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        rename_retrying(&tmp, path)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(dir) = path.parent() {
        sync_dir(dir);
    }
    Ok(())
}

/// Replace `path` with `bytes` in one step (the folder is created if needed).
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_impl(path, bytes, false)
}

/// Like [`write`], but the file is readable only by this user on Unix (passwords, tokens).
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_impl(path, bytes, true)
}

/// Put the file `from` in place of `to`: renamed when it can be (same folder or disk), else
/// copied next to `to` first and renamed from there, so `to` is never half written.
pub fn move_into_place(from: &Path, to: &Path) -> std::io::Result<()> {
    if rename_retrying(from, to).is_ok() {
        return Ok(());
    }
    let (tmp, f) = temp_next_to(to, false)?;
    drop(f);
    let copied = (|| {
        std::fs::copy(from, &tmp)?;
        // Windows flushes only through a handle that may write (FlushFileBuffers).
        std::fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
        rename_retrying(&tmp, to)
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let _ = std::fs::remove_file(from);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_whole_file_and_leaves_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("x.json");
        write(&p, b"one").unwrap();
        write(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        let names: Vec<String> = std::fs::read_dir(p.parent().unwrap()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["x.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_only_for_this_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("auth.json");
        write_private(&p, b"{}").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.json");
        write(&p, b"old").unwrap();
        // A folder where the file should be: the rename fails, nothing is left behind.
        let blocked = dir.path().join("blocked");
        std::fs::create_dir_all(blocked.join("inside")).unwrap();
        assert!(write(&blocked, b"new").is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
        assert!(!std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn busy_renames_are_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "x").unwrap();
        let mut calls = 0;
        // A sharing violation twice (a virus scanner), then the rename works.
        let busy = if cfg!(windows) { std::io::Error::from_raw_os_error(32) } else { std::io::Error::other("busy") };
        let busy_kind_retried = is_busy(&busy);
        let r = rename_with(&a, &b, &mut |x, y| {
            calls += 1;
            if calls <= 2 { Err(if cfg!(windows) { std::io::Error::from_raw_os_error(32) } else { std::io::Error::other("busy") }) } else { std::fs::rename(x, y) }
        });
        if busy_kind_retried {
            r.unwrap();
            assert_eq!(calls, 3);
            assert!(b.exists());
        } else {
            assert!(r.is_err(), "not a Windows sharing violation: no waiting");
            assert_eq!(calls, 1);
        }
    }
}
