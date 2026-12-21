//! The Planning Center credentials OpenLP keeps in its own settings, shared with OpenLP so the
//! operator enters them once (in either program).
//!
//! OpenLP 3 (openlp/plugins/planningcenter, openlp/core/common/settings.py) keeps them in two
//! string settings, `planningcenter/application_id` and `planningcenter/secret` (default ''),
//! through Qt's QSettings with organisation "OpenLP" and application "OpenLP" (openlp/core/app.py):
//!
//! - Windows: the registry, `HKEY_CURRENT_USER\Software\OpenLP\OpenLP\planningcenter`, values
//!   `application_id` and `secret` (REG_SZ: QSettings writes a string as REG_SZ unless it holds a
//!   NUL character).
//! - Portable OpenLP (`--portable`): an INI file, `<portable folder>\Data\OpenLP.ini`, and the
//!   data folder is that same `Data` folder, so `OpenLP.ini` next to the songs is portable OpenLP.
//! - Linux: QSettings' native format is INI there, `~/.config/OpenLP/OpenLP.conf`.
//! - macOS: a binary property list read through cfprefsd (`org.openlp.OpenLP`). Writing that file
//!   behind cfprefsd's back is unreliable and needs a plist library, so macOS is skipped (the
//!   `OPENWORSHIP_OPENLP_SETTINGS` override below still works there).
//!
//! `OPENWORSHIP_OPENLP_SETTINGS=<file>` points at an INI file to use instead of all of these
//! (`off` turns the sharing off); on Windows `OPENWORSHIP_OPENLP_REGISTRY_KEY` names another key
//! under HKEY_CURRENT_USER in place of `Software\OpenLP\OpenLP`. Test builds never look at the
//! real registry or home folder.
//!
//! Only the two keys in the `[planningcenter]` section are ever changed; the rest of OpenLP's
//! settings are left as they are (in an INI file byte for byte).

use std::path::{Path, PathBuf};

pub const SECTION: &str = "planningcenter";
pub const KEY_APP_ID: &str = "application_id";
pub const KEY_SECRET: &str = "secret";
/// An INI file to share the credentials through, or `off`.
pub const ENV_INI: &str = "OPENWORSHIP_OPENLP_SETTINGS";
/// Windows: the key under HKEY_CURRENT_USER that stands for OpenLP's settings.
#[cfg(windows)]
pub const ENV_REGISTRY_KEY: &str = "OPENWORSHIP_OPENLP_REGISTRY_KEY";
#[cfg(windows)]
const OPENLP_REGISTRY_KEY: &str = r"Software\OpenLP\OpenLP";

/// Where OpenLP keeps its settings on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenLpSettings {
    /// A QSettings INI file (portable OpenLP, Linux, or the override).
    Ini(PathBuf),
    /// A registry key under HKEY_CURRENT_USER (installed OpenLP on Windows).
    #[cfg(windows)]
    Registry(String),
}

impl OpenLpSettings {
    /// OpenLP's settings for the data folder `data_dir`, if OpenLP has any here.
    pub fn locate(data_dir: &Path) -> Option<Self> {
        if let Some(v) = std::env::var_os(ENV_INI) {
            let s = v.to_string_lossy();
            let s = s.trim();
            if s.is_empty() || s.eq_ignore_ascii_case("off") || s.eq_ignore_ascii_case("none") {
                return None;
            }
            return Some(Self::Ini(PathBuf::from(s)));
        }
        let portable = data_dir.join("OpenLP.ini");
        if portable.is_file() {
            return Some(Self::Ini(portable));
        }
        if cfg!(test) {
            return None;
        }
        Self::system()
    }

    #[cfg(windows)]
    fn system() -> Option<Self> {
        if let Ok(k) = std::env::var(ENV_REGISTRY_KEY) {
            let k = k.trim().trim_matches('\\');
            if !k.is_empty() {
                return Some(Self::Registry(k.to_string()));
            }
        }
        // OpenLP has run here at least once (it creates the key on its first start).
        registry::key_exists(OPENLP_REGISTRY_KEY).then(|| Self::Registry(OPENLP_REGISTRY_KEY.to_string()))
    }

    // See the module comment: OpenLP's macOS settings are a cfprefsd-managed plist.
    #[cfg(target_os = "macos")]
    fn system() -> Option<Self> {
        None
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn system() -> Option<Self> {
        let dir = dirs::config_dir()?;
        [dir.join("OpenLP").join("OpenLP.conf"), dir.join("openlp").join("openlp.conf")]
            .into_iter()
            .find(|p| p.is_file())
            .map(Self::Ini)
    }

    #[cfg(not(any(windows, unix)))]
    fn system() -> Option<Self> {
        None
    }

    /// For the log: where the settings are.
    pub fn describe(&self) -> String {
        match self {
            Self::Ini(p) => p.display().to_string(),
            #[cfg(windows)]
            Self::Registry(k) => format!(r"HKEY_CURRENT_USER\{k}\{SECTION}"),
        }
    }

    /// The Application ID and Secret, when OpenLP has both.
    pub fn read(&self) -> Option<(String, String)> {
        let (id, secret) = match self {
            Self::Ini(p) => {
                let bytes = std::fs::read(p).ok()?;
                (ini::get(&bytes, SECTION, KEY_APP_ID), ini::get(&bytes, SECTION, KEY_SECRET))
            }
            #[cfg(windows)]
            Self::Registry(k) => {
                let key = format!(r"{k}\{SECTION}");
                (registry::get_string(&key, KEY_APP_ID), registry::get_string(&key, KEY_SECRET))
            }
        };
        let (id, secret) = (id?.trim().to_string(), secret?.trim().to_string());
        (!id.is_empty() && !secret.is_empty()).then_some((id, secret))
    }

    /// Store the credentials where OpenLP reads them.
    pub fn write(&self, app_id: &str, secret: &str) -> std::io::Result<()> {
        match self {
            Self::Ini(p) => write_ini(p, &[(KEY_APP_ID, app_id), (KEY_SECRET, secret)], false),
            #[cfg(windows)]
            Self::Registry(k) => {
                let key = format!(r"{k}\{SECTION}");
                registry::set_string(&key, KEY_APP_ID, app_id)?;
                registry::set_string(&key, KEY_SECRET, secret)
            }
        }
    }

    /// Empty both settings (what OpenLP itself stores when they are cleared). Nothing is written
    /// when OpenLP has none.
    pub fn clear(&self) -> std::io::Result<()> {
        match self {
            Self::Ini(p) => write_ini(p, &[(KEY_APP_ID, ""), (KEY_SECRET, "")], true),
            #[cfg(windows)]
            Self::Registry(k) => {
                let key = format!(r"{k}\{SECTION}");
                for name in [KEY_APP_ID, KEY_SECRET] {
                    if registry::get_string(&key, name).is_some_and(|v| !v.is_empty()) {
                        registry::set_string(&key, name, "")?;
                    }
                }
                Ok(())
            }
        }
    }
}

/// Set `pairs` in the INI file's `[planningcenter]` section; `only_existing`: leave a missing
/// file, or one with nothing to change, alone.
fn write_ini(path: &Path, pairs: &[(&str, &str)], only_existing: bool) -> std::io::Result<()> {
    // Write through a symlink to the real file, not over the link.
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let old = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !only_existing => Vec::new(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if only_existing && pairs.iter().all(|(k, _)| ini::get(&old, SECTION, k).is_none_or(|v| v.is_empty())) {
        return Ok(());
    }
    let new = ini::set(&old, SECTION, pairs);
    if new == old {
        return Ok(());
    }
    #[cfg(unix)]
    let mode = std::fs::metadata(&path).ok().map(|m| {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode()
    });
    // Private while it is being written (it holds a secret), then OpenLP's own permissions back.
    crate::atomic::write_private(&path, &new)?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode));
    }
    Ok(())
}

/// Reading and changing single values in a QSettings INI file without touching anything else.
/// Follows Qt's own reader (QConfFileSettingsPrivate::readIniLine, iniUnescapedStringList) and
/// writer (iniEscapedString, variantToString) in qtbase/src/corelib/io/qsettings.cpp.
pub mod ini {
    /// One logical line: `start..end` is its text (without the line break), `next` where the
    /// following line starts.
    #[derive(Debug, Clone, Copy)]
    struct Line {
        start: usize,
        end: usize,
        next: usize,
    }

    /// Split like Qt: a line break inside quotes or after a backslash doesn't end the line; an
    /// unquoted `;` starts a comment that runs to the end of the physical line.
    fn lines(b: &[u8]) -> Vec<Line> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let start = i;
            let mut in_quotes = false;
            let mut end = b.len();
            let mut next = b.len();
            while i < b.len() {
                match b[i] {
                    b'\\' => {
                        i += 1;
                        if i < b.len() {
                            let c = b[i];
                            i += 1;
                            if (c == b'\r' && b.get(i) == Some(&b'\n')) || (c == b'\n' && b.get(i) == Some(&b'\r')) {
                                i += 1;
                            }
                        }
                    }
                    b'"' => {
                        in_quotes = !in_quotes;
                        i += 1;
                    }
                    b';' if !in_quotes => {
                        while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                            i += 1;
                        }
                    }
                    b'\n' | b'\r' if !in_quotes => {
                        end = i;
                        next = if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') { i + 2 } else { i + 1 };
                        break;
                    }
                    _ => i += 1,
                }
            }
            out.push(Line { start, end, next });
            i = next;
        }
        out
    }

    fn is_space(c: u8) -> bool {
        c == b' ' || c == b'\t'
    }

    fn trim(mut s: &[u8]) -> &[u8] {
        while let [first, rest @ ..] = s {
            if is_space(*first) { s = rest } else { break }
        }
        while let [rest @ .., last] = s {
            if is_space(*last) { s = rest } else { break }
        }
        s
    }

    enum Kind {
        /// `[name]`, the name trimmed.
        Section(Vec<u8>),
        /// `key=value`: the key trimmed, and where the value (after `=`) starts.
        Entry { key: Vec<u8>, value_at: usize },
        Other,
    }

    fn classify(b: &[u8], l: Line) -> Kind {
        let text = &b[l.start..l.end];
        let lead = text.iter().take_while(|c| is_space(**c)).count();
        let text = &text[lead..];
        match text.first() {
            None | Some(b';') => return Kind::Other,
            Some(b'[') => {
                let close = text.iter().position(|c| *c == b']').unwrap_or(text.len());
                return Kind::Section(trim(&text[1..close]).to_vec());
            }
            _ => {}
        }
        let mut in_quotes = false;
        let mut i = 0;
        while i < text.len() {
            match text[i] {
                b'\\' => i += 1,
                b'"' => in_quotes = !in_quotes,
                b';' if !in_quotes => break,
                b'=' if !in_quotes => {
                    return Kind::Entry { key: trim(&text[..i]).to_vec(), value_at: l.start + lead + i + 1 };
                }
                _ => {}
            }
            i += 1;
        }
        Kind::Other
    }

    /// The value's raw text: up to an unquoted `;` (a comment).
    fn raw_value(b: &[u8], value_at: usize, end: usize) -> &[u8] {
        let v = &b[value_at..end];
        let mut in_quotes = false;
        let mut i = 0;
        while i < v.len() {
            match v[i] {
                b'\\' => i += 1,
                b'"' => in_quotes = !in_quotes,
                b';' if !in_quotes => return &v[..i],
                _ => {}
            }
            i += 1;
        }
        v
    }

    /// The string value of `key` in `[section]` (the last one, as Qt reads it); `None` when it
    /// is missing or isn't a plain string (a list, `@Invalid()`, `@Variant(…)`, …).
    pub fn get(b: &[u8], section: &str, key: &str) -> Option<String> {
        let b = strip_bom(b);
        let mut in_section = false;
        let mut found = None;
        for l in lines(b) {
            match classify(b, l) {
                Kind::Section(name) => in_section = name == section.as_bytes(),
                Kind::Entry { key: k, value_at } if in_section && k == key.as_bytes() => {
                    found = Some(raw_value(b, value_at, l.end));
                }
                _ => {}
            }
        }
        unescape(found?)
    }

    fn strip_bom(b: &[u8]) -> &[u8] {
        b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)
    }

    /// `b` with each `key` of `pairs` set in `[section]`: an existing entry gets the new value
    /// (everything before its `=` kept), a missing one is added after the section's last entry,
    /// a missing section is added at the end. Every other byte stays as it was.
    pub fn set(b: &[u8], section: &str, pairs: &[(&str, &str)]) -> Vec<u8> {
        let bom = b.len() - strip_bom(b).len();
        let lines = lines(b);
        let eol: &[u8] = lines
            .iter()
            .find(|l| l.next > l.end)
            .map(|l| &b[l.end..l.next])
            .unwrap_or(if cfg!(windows) { b"\r\n" } else { b"\n" });

        // (from, to, replacement) edits, applied back to front.
        let mut edits: Vec<(usize, usize, Vec<u8>)> = Vec::new();
        let mut seen = vec![false; pairs.len()];
        let mut in_section = false;
        // Where to add missing keys: after the last entry (or the header) of the last matching section.
        let mut insert_after: Option<Line> = None;
        for (n, l) in lines.iter().enumerate() {
            let mut l = *l;
            if n == 0 {
                l.start += bom.min(l.end);
            }
            match classify(b, l) {
                Kind::Section(name) => {
                    in_section = name == section.as_bytes();
                    if in_section {
                        insert_after = Some(l);
                    }
                }
                Kind::Entry { key, value_at } if in_section => {
                    insert_after = Some(l);
                    if let Some(i) = pairs.iter().position(|(k, _)| k.as_bytes() == key.as_slice()) {
                        seen[i] = true;
                        let value = escape(pairs[i].1).into_bytes();
                        // Spaces after '=' stay ("key = value").
                        let from = value_at + b[value_at..l.end].iter().take_while(|c| is_space(**c)).count();
                        if b[from..l.end] != value[..] {
                            edits.push((from, l.end, value));
                        }
                    }
                }
                _ => {}
            }
        }

        let missing: Vec<u8> = pairs
            .iter()
            .zip(&seen)
            .filter(|(_, s)| !**s)
            .flat_map(|((k, v), _)| [k.as_bytes(), b"=", escape(v).as_bytes(), eol].concat())
            .collect();
        if !missing.is_empty() {
            match insert_after {
                Some(l) => {
                    let mut add = Vec::new();
                    if l.next == l.end {
                        add.extend_from_slice(eol); // the file ends without a line break
                    }
                    add.extend_from_slice(&missing);
                    edits.push((l.next, l.next, add));
                }
                None => {
                    let mut add = Vec::new();
                    if b.len() > bom {
                        if !b.ends_with(b"\n") && !b.ends_with(b"\r") {
                            add.extend_from_slice(eol);
                        }
                        add.extend_from_slice(eol);
                    }
                    add.extend_from_slice(b"[");
                    add.extend_from_slice(section.as_bytes());
                    add.extend_from_slice(b"]");
                    add.extend_from_slice(eol);
                    add.extend_from_slice(&missing);
                    edits.push((b.len(), b.len(), add));
                }
            }
        }

        let mut out = b.to_vec();
        edits.sort_by_key(|e| std::cmp::Reverse((e.0, e.1)));
        for (from, to, with) in edits {
            out.splice(from..to, with);
        }
        out
    }

    /// A string as QSettings writes it to an INI file. Characters outside ASCII are written as
    /// `\x` escapes, which both Qt 5 (OpenLP 3.1) and Qt 6 (OpenLP 3.2+) read back.
    pub fn escape(s: &str) -> String {
        // variantToString: a string that starts with '@' gets a second one.
        let s = if s.starts_with('@') { format!("@{s}") } else { s.to_string() };
        let mut out = String::with_capacity(s.len() + 2);
        let mut needs_quotes = false;
        let mut escape_next_if_digit = false;
        for u in s.encode_utf16() {
            if u == b';' as u16 || u == b',' as u16 || u == b'=' as u16 {
                needs_quotes = true;
            }
            if escape_next_if_digit && (u as u32) < 128 && (u as u8).is_ascii_hexdigit() {
                out.push_str(&format!("\\x{u:x}"));
                continue;
            }
            escape_next_if_digit = false;
            match u {
                0 => {
                    out.push_str("\\0");
                    escape_next_if_digit = true;
                }
                0x07 => out.push_str("\\a"),
                0x08 => out.push_str("\\b"),
                0x0C => out.push_str("\\f"),
                0x0A => out.push_str("\\n"),
                0x0D => out.push_str("\\r"),
                0x09 => out.push_str("\\t"),
                0x0B => out.push_str("\\v"),
                0x22 => out.push_str("\\\""),
                0x5C => out.push_str("\\\\"),
                u if u <= 0x1F || u >= 0x7F => {
                    out.push_str(&format!("\\x{u:x}"));
                    escape_next_if_digit = true;
                }
                u => out.push(u as u8 as char),
            }
        }
        if needs_quotes || out.starts_with(' ') || out.ends_with(' ') {
            out = format!("\"{out}\"");
        }
        out
    }

    /// A raw INI value as QSettings reads it, when it is a single string.
    pub fn unescape(v: &[u8]) -> Option<String> {
        let mut units: Vec<u16> = Vec::with_capacity(v.len());
        let mut i = 0;
        let mut quoted = false; // this value had quotes (its trailing spaces are kept)
        let mut in_quotes = false;
        let mut chop_limit = 0; // trailing spaces before this point came from escapes
        let skip_spaces = |i: &mut usize| {
            while *i < v.len() && is_space(v[*i]) {
                *i += 1;
            }
        };
        skip_spaces(&mut i);
        while i < v.len() {
            match v[i] {
                b'\\' => {
                    i += 1;
                    let Some(&c) = v.get(i) else { break };
                    i += 1;
                    let simple = match c {
                        b'a' => Some(0x07),
                        b'b' => Some(0x08),
                        b'f' => Some(0x0C),
                        b'n' => Some(0x0A),
                        b'r' => Some(0x0D),
                        b't' => Some(0x09),
                        b'v' => Some(0x0B),
                        b'"' | b'?' | b'\'' | b'\\' => Some(c as u16),
                        _ => None,
                    };
                    if let Some(u) = simple {
                        units.push(u);
                    } else if c == b'x' {
                        if v.get(i).is_some_and(|d| d.is_ascii_hexdigit()) {
                            let mut val: u16 = 0;
                            while let Some(d) = v.get(i).and_then(|d| (*d as char).to_digit(16)) {
                                val = val.wrapping_shl(4).wrapping_add(d as u16);
                                i += 1;
                            }
                            units.push(val);
                        }
                    } else if (b'0'..=b'7').contains(&c) {
                        let mut val: u16 = (c - b'0') as u16;
                        while let Some(d) = v.get(i).filter(|d| (b'0'..=b'7').contains(*d)) {
                            val = val.wrapping_shl(3).wrapping_add((d - b'0') as u16);
                            i += 1;
                        }
                        units.push(val);
                    } else if c == b'\n' || c == b'\r' {
                        if v.get(i).is_some_and(|c2| (*c2 == b'\n' || *c2 == b'\r') && *c2 != c) {
                            i += 1;
                        }
                    }
                    chop_limit = units.len();
                }
                b'"' => {
                    i += 1;
                    quoted = true;
                    in_quotes = !in_quotes;
                    if !in_quotes {
                        skip_spaces(&mut i);
                    }
                }
                b',' if !in_quotes => return None, // a string list
                _ => {
                    let j = v[i + 1..].iter().position(|c| matches!(c, b'\\' | b'"' | b',')).map_or(v.len(), |p| i + 1 + p);
                    units.extend(String::from_utf8_lossy(&v[i..j]).encode_utf16());
                    i = j;
                }
            }
        }
        if !quoted {
            while units.len() > chop_limit && units.last().is_some_and(|u| *u == b' ' as u16 || *u == b'\t' as u16) {
                units.pop();
            }
        }
        let s = String::from_utf16(&units).ok()?;
        // stringToVariant: "@@…" is a string starting with '@'; any other '@…' is not a string.
        match s.strip_prefix('@') {
            Some(rest) if rest.starts_with('@') => Some(rest.to_string()),
            Some(_) => None,
            None => Some(s),
        }
    }
}

/// The few registry calls needed, straight from advapi32 (windows-sys).
#[cfg(windows)]
mod registry {
    use std::io;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    fn open(path: &str) -> Option<Key> {
        let mut h: HKEY = std::ptr::null_mut();
        let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(path).as_ptr(), 0, KEY_QUERY_VALUE, &mut h) };
        (r == ERROR_SUCCESS).then(|| Key(h))
    }

    pub fn key_exists(path: &str) -> bool {
        open(path).is_some()
    }

    /// A REG_SZ value as QSettings reads it (`@@` stands for one `@`; other `@…` are not strings).
    pub fn get_string(path: &str, name: &str) -> Option<String> {
        let key = open(path)?;
        let name = wide(name);
        let (mut ty, mut len) = (0u32, 0u32);
        let r = unsafe { RegQueryValueExW(key.0, name.as_ptr(), std::ptr::null(), &mut ty, std::ptr::null_mut(), &mut len) };
        if r != ERROR_SUCCESS || (ty != REG_SZ && ty != REG_EXPAND_SZ) || len > 64 * 1024 {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        let mut len2 = (buf.len() * 2) as u32;
        let r = unsafe { RegQueryValueExW(key.0, name.as_ptr(), std::ptr::null(), &mut ty, buf.as_mut_ptr().cast(), &mut len2) };
        if r != ERROR_SUCCESS {
            return None;
        }
        buf.truncate((len2 as usize) / 2);
        while buf.last() == Some(&0) {
            buf.pop();
        }
        let s = String::from_utf16(&buf).ok()?;
        match s.strip_prefix('@') {
            Some(rest) if rest.starts_with('@') => Some(rest.to_string()),
            Some(_) => None,
            None => Some(s),
        }
    }

    /// Write a REG_SZ value as QSettings does, creating the key if needed.
    pub fn set_string(path: &str, name: &str, value: &str) -> io::Result<()> {
        let mut h: HKEY = std::ptr::null_mut();
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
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
        let key = Key(h);
        let value = if value.starts_with('@') { format!("@{value}") } else { value.to_string() };
        let data = wide(&value);
        let r = unsafe { RegSetValueExW(key.0, wide(name).as_ptr(), 0, REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) };
        if r != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(r as i32));
        }
        Ok(())
    }

    /// Tests: remove a whole test key.
    #[cfg(test)]
    pub fn delete_tree(path: &str) {
        unsafe { windows_sys::Win32::System::Registry::RegDeleteTreeW(HKEY_CURRENT_USER, wide(path).as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::ini::{escape, get, set, unescape};
    use super::*;

    const SAMPLE: &str = "[General]\r\nlanguage=bg\r\n\r\n[advanced]\r\ndata path=@Variant(\\0\\0\\0\\x7f)\r\n\r\n[other]\r\napplication_id=not-this-one\r\n\r\n[planningcenter]\r\napplication_id=abc123\r\nsecret=def456\r\nstatus=@Variant(\\0\\0\\0\\x2)\r\n\r\n[songs]\r\nlast directory import=C:/Users/x\r\n";

    #[test]
    fn reads_only_the_planningcenter_section() {
        assert_eq!(get(SAMPLE.as_bytes(), SECTION, KEY_APP_ID).as_deref(), Some("abc123"));
        assert_eq!(get(SAMPLE.as_bytes(), SECTION, KEY_SECRET).as_deref(), Some("def456"));
        assert_eq!(get(SAMPLE.as_bytes(), SECTION, "status"), None, "a variant is not a string");
        assert_eq!(get(SAMPLE.as_bytes(), "nope", KEY_APP_ID), None);
        let no_section = "[General]\nlanguage=bg\n[other]\napplication_id=x\n";
        assert_eq!(get(no_section.as_bytes(), SECTION, KEY_APP_ID), None);
        // A BOM, spaces around '=', a comment, LF only, the key written twice (the last counts).
        let odd = "\u{feff}[planningcenter]\n  application_id = first\napplication_id = \"  sp, aced  \" ; a comment\n";
        assert_eq!(get(odd.as_bytes(), SECTION, KEY_APP_ID).as_deref(), Some("  sp, aced  "));
        assert_eq!(get(b"[planningcenter]\napplication_id=a,b\n", SECTION, KEY_APP_ID), None, "a list");
        assert_eq!(get(b"[planningcenter]\napplication_id=@Invalid()\n", SECTION, KEY_APP_ID), None);
        assert_eq!(get(b"[planningcenter]\napplication_id=@@at\n", SECTION, KEY_APP_ID).as_deref(), Some("@at"));
        assert_eq!(get(b"[planningcenter]\napplication_id=\n", SECTION, KEY_APP_ID).as_deref(), Some(""));
        // A quoted value running over a line break belongs to one line, as in Qt.
        let multi = "[planningcenter]\napplication_id=\"x\ny\"\nsecret=s\n";
        assert_eq!(get(multi.as_bytes(), SECTION, KEY_APP_ID).as_deref(), Some("x\ny"));
        assert_eq!(get(multi.as_bytes(), SECTION, KEY_SECRET).as_deref(), Some("s"));
    }

    #[test]
    fn qt_escapes_round_trip() {
        for s in ["plain0123abcdef", "a,b", " lead", "trail ", "x;y=z", "\"q\"", "back\\slash", "ünï кирилица", "@at", "tab\there", "\u{1}a", "\0b1", "emoji 🎵", ""] {
            let e = escape(s);
            assert!(e.is_ascii(), "{e}");
            assert_eq!(unescape(e.as_bytes()).as_deref(), Some(s), "{s:?} -> {e}");
        }
        assert_eq!(escape("abc"), "abc");
        assert_eq!(escape("a,b"), "\"a,b\"");
        assert_eq!(escape("\u{1}a"), "\\x1\\x61");
        // What Qt 6 writes (UTF-8, no escapes) reads too.
        assert_eq!(unescape("кирилица".as_bytes()).as_deref(), Some("кирилица"));
        assert_eq!(unescape(b"  spaced out   ").as_deref(), Some("spaced out"));
        assert_eq!(unescape(b"\\x41\\102").as_deref(), Some("AB"));
    }

    #[test]
    fn set_changes_only_the_two_values() {
        let out = set(SAMPLE.as_bytes(), SECTION, &[(KEY_APP_ID, "new-id"), (KEY_SECRET, "new;secret")]);
        let want = SAMPLE.replace("application_id=abc123", "application_id=new-id").replace("secret=def456", "secret=\"new;secret\"");
        assert_eq!(String::from_utf8(out.clone()).unwrap(), want);
        assert_eq!(get(&out, SECTION, KEY_SECRET).as_deref(), Some("new;secret"));
        assert_eq!(get(&out, "other", KEY_APP_ID).as_deref(), Some("not-this-one"));
        // Nothing to change: the very same bytes.
        assert_eq!(set(&out, SECTION, &[(KEY_APP_ID, "new-id"), (KEY_SECRET, "new;secret")]), out);
    }

    #[test]
    fn set_adds_missing_keys_and_sections() {
        // A section without the keys: added after its last entry, with the file's CRLF.
        let partial = "[planningcenter]\r\nstatus=0\r\n\r\n[songs]\r\nx=1\r\n";
        let out = String::from_utf8(set(partial.as_bytes(), SECTION, &[(KEY_APP_ID, "i"), (KEY_SECRET, "s")])).unwrap();
        assert_eq!(out, "[planningcenter]\r\nstatus=0\r\napplication_id=i\r\nsecret=s\r\n\r\n[songs]\r\nx=1\r\n");
        // No section at all, and no line break at the end of the file.
        let out = String::from_utf8(set(b"[General]\nlanguage=bg", SECTION, &[(KEY_APP_ID, "i"), (KEY_SECRET, "s")])).unwrap();
        assert_eq!(out, "[General]\nlanguage=bg\n\n[planningcenter]\napplication_id=i\nsecret=s\n");
        // An empty (new) file.
        let out = String::from_utf8(set(b"", SECTION, &[(KEY_APP_ID, "i"), (KEY_SECRET, "s")])).unwrap();
        assert_eq!(get(out.as_bytes(), SECTION, KEY_SECRET).as_deref(), Some("s"));
        assert!(out.starts_with("[planningcenter]"));
        // The section header is the last line, without a line break.
        let out = String::from_utf8(set(b"[a]\nk=v\n[planningcenter]", SECTION, &[(KEY_APP_ID, "i")])).unwrap();
        assert_eq!(out, "[a]\nk=v\n[planningcenter]\napplication_id=i\n");
        // Written twice in the file: both copies change, nothing stale stays behind.
        let twice = "[planningcenter]\nsecret=old1\n[x]\ny=1\n[planningcenter]\nsecret=old2\n";
        let out = String::from_utf8(set(twice.as_bytes(), SECTION, &[(KEY_SECRET, "n")])).unwrap();
        assert_eq!(out, "[planningcenter]\nsecret=n\n[x]\ny=1\n[planningcenter]\nsecret=n\n");
        // A BOM and "key = value" spacing are kept.
        let out = set("\u{feff}[planningcenter]\nsecret = old ; note\n".as_bytes(), SECTION, &[(KEY_SECRET, "n")]);
        assert_eq!(String::from_utf8(out).unwrap(), "\u{feff}[planningcenter]\nsecret = n\n");
    }

    #[test]
    fn ini_file_write_read_clear() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("OpenLP.ini");
        std::fs::write(&p, SAMPLE).unwrap();
        let s = OpenLpSettings::Ini(p.clone());
        assert_eq!(s.read(), Some(("abc123".into(), "def456".into())));
        s.write("fake-id", "fake-secret").unwrap();
        assert_eq!(s.read(), Some(("fake-id".into(), "fake-secret".into())));
        s.clear().unwrap();
        assert_eq!(s.read(), None);
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text, SAMPLE.replace("application_id=abc123", "application_id=").replace("secret=def456", "secret="));
        // Clearing again, or clearing a file that isn't there, writes nothing.
        s.clear().unwrap();
        let missing = OpenLpSettings::Ini(dir.path().join("none.ini"));
        missing.clear().unwrap();
        assert!(!dir.path().join("none.ini").exists());
        // Writing to a file that isn't there yet (the override) creates it.
        missing.write("i", "s").unwrap();
        assert_eq!(missing.read(), Some(("i".into(), "s".into())));
        let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
        assert!(leftovers.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn ini_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("OpenLP.conf");
        std::fs::write(&p, SAMPLE).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
        OpenLpSettings::Ini(p.clone()).write("a", "b").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o640);
    }

    /// Runs only on Windows, in a throwaway key under HKEY_CURRENT_USER (never OpenLP's own).
    #[cfg(windows)]
    #[test]
    fn registry_write_read_clear() {
        let root = format!(r"Software\OpenWorshipTest-{}", uuid::Uuid::new_v4());
        let s = OpenLpSettings::Registry(root.clone());
        assert_eq!(s.read(), None);
        s.clear().unwrap();
        assert!(!registry::key_exists(&root), "clearing nothing creates nothing");
        s.write("fake-id", "@fake-secret").unwrap();
        assert_eq!(s.read(), Some(("fake-id".into(), "@fake-secret".into())));
        s.clear().unwrap();
        assert_eq!(s.read(), None);
        assert_eq!(registry::get_string(&format!(r"{root}\{SECTION}"), KEY_APP_ID).as_deref(), Some(""));
        registry::delete_tree(&root);
    }

    #[test]
    fn portable_openlp_ini_in_the_data_folder_is_found() {
        let dir = tempfile::tempdir().unwrap();
        if std::env::var_os(ENV_INI).is_some() {
            return; // the override wins; nothing to check here
        }
        assert_eq!(OpenLpSettings::locate(dir.path()), None, "test builds never look at the real settings");
        std::fs::write(dir.path().join("OpenLP.ini"), "[General]\n").unwrap();
        assert_eq!(OpenLpSettings::locate(dir.path()), Some(OpenLpSettings::Ini(dir.path().join("OpenLP.ini"))));
    }
}
