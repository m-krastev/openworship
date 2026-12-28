//! The fonts of this computer, to choose from. The projector's window runs here, so these are the
//! fonts that its slides can use, whichever computer or phone the console is open on.

/// The names of the font families, sorted without regard to case. Empty when they can't be read.
pub fn families() -> Vec<String> {
    tidy(read())
}

/// No system-only fonts (".SF NS" on a Mac) and none of Windows' sideways ones ("@SimSun").
fn tidy(names: Vec<String>) -> Vec<String> {
    let mut names: Vec<String> = names
        .into_iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && !n.starts_with(['.', '@']))
        .collect();
    names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    names.dedup();
    names
}

#[cfg(windows)]
fn read() -> Vec<String> {
    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::Graphics::Gdi::{EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW};

    unsafe extern "system" fn add(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, names: LPARAM) -> i32 {
        // SAFETY: Windows passes a valid font, and `names` is the list below, alive for the whole call.
        let (face, names) = unsafe { (&(*font).lfFaceName, &mut *(names as *mut Vec<String>)) };
        let end = face.iter().position(|c| *c == 0).unwrap_or(face.len());
        names.push(String::from_utf16_lossy(&face[..end]));
        1
    }

    let mut names: Vec<String> = Vec::new();
    // SAFETY: the screen's device context is given back; the callback runs only inside the call.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return names;
        }
        let mut all: LOGFONTW = std::mem::zeroed();
        all.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(screen, &all, Some(add), &mut names as *mut Vec<String> as LPARAM, 0);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
    names
}

#[cfg(target_os = "macos")]
fn read() -> Vec<String> {
    use objc2::rc::Retained;
    use objc2_foundation::{NSArray, NSString};

    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CTFontManagerCopyAvailableFontFamilyNames() -> *mut NSArray<NSString>;
    }
    // SAFETY: a new CFArray of CFStrings, the same objects as NSArray and NSString; `from_raw` lets go of it.
    let names = unsafe { Retained::from_raw(CTFontManagerCopyAvailableFontFamilyNames()) };
    names.map(|a| a.iter().map(|n| n.to_string()).collect()).unwrap_or_default()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read() -> Vec<String> {
    let Ok(out) = std::process::Command::new("fc-list").args([":", "family"]).output() else {
        return Vec::new();
    };
    // "DejaVu Sans,DejaVu Sans Condensed": the family first, then its other names.
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split(',').next()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_and_has_each_font_once() {
        let names = ["verdana", "Arial", " Arial ", "@SimSun", ".SF NS", "", "Bookman Old Style", "Arial"];
        assert_eq!(tidy(names.map(String::from).to_vec()), ["Arial", "Bookman Old Style", "verdana"]);
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn this_computers_fonts_are_found() {
        assert!(families().iter().any(|n| n == "Arial"));
    }
}
