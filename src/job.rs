//! A program with everything it starts, as Windows' job objects keep them together: killing a
//! browser's first process leaves the others, and one that started itself anew, to go on.

use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation, QueryInformationJobObject,
    SetInformationJobObject, TerminateJobObject,
};

/// Ends all its processes when dropped, also when Windows does that because we crashed.
pub struct Job(HANDLE);

// The handle isn't tied to a thread.
unsafe impl Send for Job {}

impl Job {
    /// `child` and what it starts from now on. `None` when Windows refuses: then only the
    /// processes we find ourselves can be ended.
    pub fn of(child: &Child) -> Option<Self> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return None;
            }
            let job = Self(handle);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) != 0
                && AssignProcessToJobObject(handle, child.as_raw_handle().cast()) != 0;
            if !ok {
                tracing::warn!("The web page's browser has no job: {}", std::io::Error::last_os_error());
            }
            ok.then_some(job)
        }
    }

    pub fn running(&self) -> bool {
        unsafe {
            let mut now: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
            let size = size_of_val(&now) as u32;
            QueryInformationJobObject(self.0, JobObjectBasicAccountingInformation, (&raw mut now).cast(), size, std::ptr::null_mut()) != 0
                && now.ActiveProcesses > 0
        }
    }

    /// End them all, and wait for it: the next browser needs the same profile folder.
    pub fn end(self) {
        unsafe { TerminateJobObject(self.0, 0) };
        let until = Instant::now() + Duration::from_secs(2);
        while self.running() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
