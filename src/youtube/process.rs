//! Running yt-dlp: without a window, below the slides in priority, and gone with all it started
//! when it is no longer wanted.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};

/// What it says about trouble: the end of it is enough.
const KEEP_ERRORS: usize = 16 * 1024;
const MAX_OUTPUT: u64 = 64 * 1024 * 1024;

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// It could not be started.
    NotStarted,
    /// It said nothing for too long.
    Silent,
    /// It ended with an error; its last words.
    Failed(String),
    /// Stopped by `line`, which gives the code.
    Stopped(&'static str),
}

/// Kills the program and everything it started when dropped. yt-dlp's one-file program is a
/// starter that runs the real one: killing the starter alone would leave the other downloading.
struct Family {
    #[cfg(unix)]
    group: Option<i32>,
    #[cfg(windows)]
    job: usize,
}

#[cfg(unix)]
impl Family {
    fn of(child: &Child) -> Self {
        // It leads a process group of its own (`process_group(0)`).
        Self { group: child.id().map(|id| id as i32) }
    }
}
#[cfg(unix)]
impl Drop for Family {
    fn drop(&mut self) {
        if let Some(g) = self.group {
            unsafe { libc::killpg(g, libc::SIGKILL) };
        }
    }
}

#[cfg(windows)]
impl Family {
    fn of(child: &Child) -> Self {
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if !job.is_null() {
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let size = std::mem::size_of_val(&limits) as u32;
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size);
                if let Some(process) = child.raw_handle() {
                    AssignProcessToJobObject(job, process.cast());
                }
            }
            Self { job: job as usize }
        }
    }
}
#[cfg(windows)]
impl Drop for Family {
    fn drop(&mut self) {
        if self.job != 0 {
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.job as _) };
        }
    }
}

/// Run `program` in `dir` and give each line it prints to `line`, which may stop it with a code.
/// Dropping the future stops it too.
pub async fn run(
    program: &Path,
    args: &[String],
    dir: &Path,
    silence: Duration,
    mut line: impl FnMut(&[u8]) -> Result<(), &'static str>,
) -> Result<(), Trouble> {
    let mut c = Command::new(program);
    c.args(args).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    c.process_group(0);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000 | 0x0000_4000); // CREATE_NO_WINDOW, BELOW_NORMAL_PRIORITY_CLASS
    let mut child = c.spawn().map_err(|e| {
        tracing::warn!("{}: {e}", program.display());
        Trouble::NotStarted
    })?;
    let _family = Family::of(&child);
    let mut out = BufReader::new(child.stdout.take().expect("piped").take(MAX_OUTPUT));
    let mut err = child.stderr.take().expect("piped");
    let mut errors = Vec::new();

    let reading = async {
        let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
        let (mut out_open, mut err_open) = (true, true);
        while out_open || err_open {
            let next = async {
                tokio::select! {
                    n = out.read_until(b'\n', &mut buf), if out_open => (true, n.unwrap_or(0)),
                    n = err.read(&mut chunk), if err_open => (false, n.unwrap_or(0)),
                }
            };
            match tokio::time::timeout(silence, next).await.map_err(|_| Trouble::Silent)? {
                (true, 0) => {
                    // More than we take: nobody reads on, and it would wait for that for ever.
                    if out.get_ref().limit() == 0 {
                        return Err(Trouble::Stopped("failed"));
                    }
                    // A last line without its end, of which a part came with an earlier read.
                    if !buf.is_empty() {
                        line(buf.trim_ascii_end()).map_err(Trouble::Stopped)?;
                    }
                    out_open = false;
                }
                (true, _) => {
                    line(buf.trim_ascii_end()).map_err(Trouble::Stopped)?;
                    buf.clear();
                }
                (false, 0) => err_open = false,
                (false, n) => {
                    errors.extend_from_slice(&chunk[..n]);
                    let extra = errors.len().saturating_sub(KEEP_ERRORS);
                    errors.drain(..extra);
                }
            }
        }
        tokio::time::timeout(silence, child.wait()).await.map_err(|_| Trouble::Silent)?.map_err(|_| Trouble::NotStarted)
    };
    match reading.await? {
        s if s.success() => Ok(()),
        _ => Err(Trouble::Failed(String::from_utf8_lossy(&errors).into_owned())),
    }
}
