//! OpenWorship's own JSON files next to OpenLP's data (`<Data>/openworship_*.json`). OpenLP
//! never reads them, so they can hold what OpenLP has no place for (song favourites, team notes
//! on slides) without changing anything OpenLP reads.
//!
//! A file is written to a temporary file, flushed to disk and renamed over the old one, so a
//! crash or a power cut leaves either the old or the new file, never half of one. A file that
//! can't be parsed is kept aside (renamed `<name>.unreadable-<time>`) instead of being
//! overwritten; a file that exists but can't be read right now (locked by a sync client or a
//! virus scanner, no permission) is never overwritten: saving fails until it can be read.

use anyhow::Result;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How often reads try again to load a file that could not be read.
const RETRY_READ: Duration = Duration::from_secs(2);

enum Loaded<T> {
    Data(T),
    /// Could not be read now; maybe later.
    Failed(String),
}

fn load<T: DeserializeOwned + Default>(path: &Path, name: &str) -> Loaded<T> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::Data(T::default()),
        Err(e) => {
            tracing::warn!("{}: {e}; not saving it until it can be read", path.display());
            return Loaded::Failed(e.to_string());
        }
    };
    let parsed = std::str::from_utf8(&bytes)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<T>(text).map_err(|e| e.to_string()));
    match parsed {
        Ok(v) => Loaded::Data(v),
        Err(e) => {
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let aside = path.with_file_name(format!("{name}.unreadable-{stamp}"));
            tracing::warn!("{}: {e}; kept as {}", path.display(), aside.display());
            match std::fs::rename(path, &aside) {
                Ok(()) => Loaded::Data(T::default()),
                Err(re) => {
                    tracing::warn!("{}: could not be kept aside ({re}); not saving it", path.display());
                    Loaded::Failed(re.to_string())
                }
            }
        }
    }
}

/// Write `value` as pretty JSON to `path`: temporary file, fsync, rename.
pub fn save_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.tmp"));
    let json = serde_json::to_string_pretty(value)?;
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, json.as_bytes())?;
        f.sync_all()?;
        drop(f);
        // Rename replaces the target on Windows too. A virus scanner that has just opened the
        // new file can make it fail for a moment: try a few times.
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                Ok(()) => break,
                Err(e) if tries < 5 && e.kind() != std::io::ErrorKind::NotFound => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e),
            }
        }
        #[cfg(unix)]
        if let Ok(d) = std::fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

struct Inner<T> {
    data: T,
    /// When the file last could not be read (it exists but is locked, no permission...).
    /// Nothing is saved until a read works, so a save never replaces data that is only out of
    /// reach for a moment.
    load_failed: Option<Instant>,
}

/// One sidecar file, kept in memory.
pub struct Sidecar<T> {
    path: PathBuf,
    name: &'static str,
    inner: Mutex<Inner<T>>,
}

impl<T: Serialize + DeserializeOwned + Default + Clone> Sidecar<T> {
    pub fn open(data_dir: &Path, name: &'static str) -> Self {
        let path = data_dir.join(name);
        let inner = match load(&path, name) {
            Loaded::Data(data) => Inner { data, load_failed: None },
            Loaded::Failed(_) => Inner { data: T::default(), load_failed: Some(Instant::now()) },
        };
        Self { path, name, inner: Mutex::new(inner) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the file could be read (so its data is what is in memory).
    pub fn readable(&self) -> bool {
        self.lock(false).load_failed.is_none()
    }

    /// Read the file again (after a restore from a backup put another one in place).
    pub fn reload(&self) {
        let mut inner = self.inner.lock().unwrap();
        *inner = match load(&self.path, self.name) {
            Loaded::Data(data) => Inner { data, load_failed: None },
            Loaded::Failed(_) => Inner { data: T::default(), load_failed: Some(Instant::now()) },
        };
    }

    /// The data, read again first when the file could not be read before (every time when
    /// `force`, else at most every `RETRY_READ`).
    fn lock(&self, force: bool) -> MutexGuard<'_, Inner<T>> {
        let mut inner = self.inner.lock().unwrap();
        if let Some(at) = inner.load_failed {
            if force || at.elapsed() >= RETRY_READ {
                match load(&self.path, self.name) {
                    Loaded::Data(data) => *inner = Inner { data, load_failed: None },
                    Loaded::Failed(_) => inner.load_failed = Some(Instant::now()),
                }
            }
        }
        inner
    }

    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.lock(false).data)
    }

    /// Change the data and save it. `f` returns whether it changed anything; nothing is
    /// written when it didn't. Err (and nothing changed) when the file can't be read or written.
    pub fn update(&self, f: impl FnOnce(&mut T) -> bool) -> Result<bool> {
        let mut inner = self.lock(true);
        if inner.load_failed.is_some() {
            anyhow::bail!("{} could not be read; nothing was saved so nothing in it is lost", self.path.display());
        }
        let mut next = inner.data.clone();
        if !f(&mut next) {
            return Ok(false);
        }
        save_atomic(&self.path, &next)?;
        inner.data = next;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const NAME: &str = "openworship_test.json";

    #[test]
    fn saves_atomically_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let store: Sidecar<BTreeMap<i64, String>> = Sidecar::open(dir.path(), NAME);
        assert!(store.read(|m| m.is_empty()));
        assert!(store.update(|m| m.insert(7, "seven".into()).is_none()).unwrap());
        assert!(!store.update(|_| false).unwrap(), "no change: nothing written");
        assert!(!dir.path().join(format!("{NAME}.tmp")).exists());
        let again: Sidecar<BTreeMap<i64, String>> = Sidecar::open(dir.path(), NAME);
        assert_eq!(again.read(|m| m.get(&7).cloned()), Some("seven".into()));
        // Integer keys are JSON strings in the file.
        let text = std::fs::read_to_string(dir.path().join(NAME)).unwrap();
        assert!(text.contains("\"7\": \"seven\""), "{text}");
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(NAME), "{ not json").unwrap();
        let store: Sidecar<BTreeMap<i64, String>> = Sidecar::open(dir.path(), NAME);
        assert!(store.readable());
        assert!(store.read(|m| m.is_empty()));
        let kept: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{NAME}.unreadable-")))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ not json");
        store.update(|m| m.insert(1, "one".into()).is_none()).unwrap();
        assert!(std::fs::read_to_string(dir.path().join(NAME)).unwrap().contains("one"));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_read_now_is_not_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        std::fs::write(&path, r#"{"1": "kept"}"#).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&path).is_ok() {
            // Running as root: permissions don't stop reading.
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            return;
        }
        let store: Sidecar<BTreeMap<i64, String>> = Sidecar::open(dir.path(), NAME);
        assert!(!store.readable());
        assert!(store.update(|m| m.insert(2, "new".into()).is_none()).is_err());
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        // Readable again: the save reads it first and keeps what was there.
        store.update(|m| m.insert(2, "new".into()).is_none()).unwrap();
        let again: Sidecar<BTreeMap<i64, String>> = Sidecar::open(dir.path(), NAME);
        assert_eq!(again.read(|m| m.len()), 2);
    }
}
