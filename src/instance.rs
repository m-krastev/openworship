//! Single-instance lock for the host computer.
//!
//! Normal starts (without `--port`) take an exclusive OS file lock in the app's own data folder
//! (`instance.lock`) before rotating logs or binding a port. That guarantees two quick double
//! clicks, Windows autostart plus a shortcut click, or port fallback never spawn a second
//! OpenWorship process. The OS releases the lock automatically if the process crashes or is
//! killed, so there is never a stale lock file to clean up.
//!
//! Runs started with an explicit `--port` skip this lock so automated tests and side-by-side
//! trials can run alongside a live OpenWorship instance.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Held for the lifetime of the server process; dropping it releases the OS lock.
pub struct InstanceGuard {
    _file: File,
}

pub enum LockResult {
    /// We are the single instance on this host.
    Acquired(InstanceGuard),
    /// Another OpenWorship process already holds the lock.
    AlreadyRunning,
    /// Could not create or lock the file (fall back to port detection).
    Unavailable,
}

fn lock_path() -> Option<PathBuf> {
    crate::auth::app_data_dir().map(|d| d.join("instance.lock"))
}

pub fn try_acquire() -> LockResult {
    let Some(path) = lock_path() else {
        return LockResult::Unavailable;
    };
    try_acquire_at(&path)
}

pub fn try_acquire_at(path: &Path) -> LockResult {
    if let Some(dir) = path.parent()
        && std::fs::create_dir_all(dir).is_err()
    {
        return LockResult::Unavailable;
    }
    let mut file = match OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path) {
        Ok(f) => f,
        Err(_) => return LockResult::Unavailable,
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.set_len(0);
            let _ = write!(file, "{}\n", std::process::id());
            let _ = file.flush();
            LockResult::Acquired(InstanceGuard { _file: file })
        }
        Err(TryLockError::WouldBlock) => LockResult::AlreadyRunning,
        Err(TryLockError::Error(_)) => LockResult::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_lock_blocks_second_instance_and_releases_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let lock = dir.path().join("instance.lock");

        let guard = match try_acquire_at(&lock) {
            LockResult::Acquired(g) => g,
            LockResult::AlreadyRunning => panic!("first acquire should succeed"),
            LockResult::Unavailable => panic!("lock should be available"),
        };

        assert!(
            matches!(try_acquire_at(&lock), LockResult::AlreadyRunning),
            "second acquire while first is held must report AlreadyRunning"
        );

        drop(guard);

        assert!(
            matches!(try_acquire_at(&lock), LockResult::Acquired(_)),
            "acquire after drop must succeed"
        );
    }
}
