//! Settings > "Start with Windows": a value named OpenWorship under
//! HKCU\Software\Microsoft\Windows\CurrentVersion\Run that starts this program quietly
//! (`--no-open`: the server only; the desktop shortcut then opens the console). The installer's
//! "Start with Windows" checkbox writes the same value, and the uninstaller removes it. Offered
//! on Windows only, and only to the console on this computer.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use axum::extract::{ConnectInfo, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::state::AppState;

/// The Run value's name (also in installer/openworship.iss).
#[cfg_attr(not(windows), allow(dead_code))]
const VALUE_NAME: &str = "OpenWorship";

/// What the Run value holds: this program, quietly.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_line(exe: &Path) -> String {
    format!("\"{}\" --no-open", exe.display())
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new().route("/api/system/autostart", get(get_autostart).put(put_autostart))
}

fn status() -> Value {
    json!({ "supported": cfg!(windows), "enabled": cfg!(windows) && run::get(VALUE_NAME).is_some() })
}

async fn get_autostart(ConnectInfo(peer): ConnectInfo<SocketAddr>) -> Result<Json<Value>, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    Ok(Json(status()))
}

#[derive(Deserialize)]
struct AutostartReq {
    enabled: bool,
}

async fn put_autostart(
    State(_state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(req): Json<AutostartReq>,
) -> Result<Json<Value>, (StatusCode, String)> {
    crate::api::local_only(&peer)?;
    if !cfg!(windows) {
        return Err((StatusCode::BAD_REQUEST, "not_supported".into()));
    }
    let result = if req.enabled {
        std::env::current_exe().and_then(|exe| run::set(VALUE_NAME, &command_line(&exe)))
    } else {
        run::delete(VALUE_NAME)
    };
    result.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(status()))
}

/// The Run key, straight from advapi32 (windows-sys).
#[cfg(windows)]
mod run {
    use std::io;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegDeleteValueW, RegQueryValueExW, RegSetValueExW,
    };

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open() -> io::Result<Key> {
        let mut h: HKEY = std::ptr::null_mut();
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(RUN_KEY).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_QUERY_VALUE,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            )
        };
        if r != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        Ok(Key(h))
    }

    /// Whether the value is there (its contents don't matter: turning the switch on rewrites it).
    pub fn get(name: &str) -> Option<()> {
        let key = open().ok()?;
        let (mut ty, mut len) = (0u32, 0u32);
        let r = unsafe { RegQueryValueExW(key.0, wide(name).as_ptr(), std::ptr::null(), &mut ty, std::ptr::null_mut(), &mut len) };
        (r == ERROR_SUCCESS).then_some(())
    }

    pub fn set(name: &str, value: &str) -> io::Result<()> {
        let key = open()?;
        let data = wide(value);
        let r = unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) };
        if r != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        Ok(())
    }

    pub fn delete(name: &str) -> io::Result<()> {
        let key = open()?;
        let r = unsafe { RegDeleteValueW(key.0, wide(name).as_ptr()) };
        if r != ERROR_SUCCESS && r != ERROR_FILE_NOT_FOUND {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod run {
    pub fn get(_name: &str) -> Option<()> {
        None
    }
    pub fn set(_name: &str, _value: &str) -> std::io::Result<()> {
        Err(std::io::Error::other("not supported"))
    }
    pub fn delete(_name: &str) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_value_starts_the_server_quietly() {
        let exe = Path::new(r"C:\Users\Church\AppData\Local\Programs\OpenWorship\openworship.exe");
        assert_eq!(
            command_line(exe),
            r#""C:\Users\Church\AppData\Local\Programs\OpenWorship\openworship.exe" --no-open"#
        );
    }

    /// On Windows only: the switch writes and removes the real Run value of this user.
    #[cfg(windows)]
    #[test]
    #[ignore = "writes HKCU Run; run on a Windows test machine with --ignored"]
    fn run_value_on_off() {
        let name = "OpenWorshipTest";
        run::set(name, "x").unwrap();
        assert!(run::get(name).is_some());
        run::delete(name).unwrap();
        assert!(run::get(name).is_none());
        run::delete(name).unwrap();
    }
}
