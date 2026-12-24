//! A native "open files" dialog on the computer running OpenWorship. The browser can't give a
//! web page real file paths, and mpv needs them, so the server shows the system dialog itself:
//! AppleScript on macOS, Windows Forms through PowerShell on Windows, zenity/kdialog on Linux.
//!
//! Titles and file types never become part of a script's source: AppleScript gets them as
//! arguments of its `run` handler, PowerShell as environment variables, zenity/kdialog as
//! plain arguments. Nothing needs quoting, so no quote character can break out.

use anyhow::{Result, anyhow};
use tokio::process::Command;

/// File extensions offered in the media dialog (what OpenLP's media plugin accepts, roughly).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "wmv", "webm", "mpg", "mpeg", "ts", "flv", "3gp", "ogv", "mp3", "wav", "ogg",
    "oga", "flac", "m4a", "aac", "wma", "opus",
];

/// OpenLP theme files (Theme Manager > Import Theme).
pub const THEME_EXTENSIONS: &[&str] = &["otz"];

/// Service files (File > Open Service): OpenLP's, and OpenWorship's own .json.
pub const SERVICE_EXTENSIONS: &[&str] = &["osz", "oszl", "osj", "json"];

/// Show the dialog and return the chosen files; an empty list when it was cancelled.
pub async fn pick_files(title: &str, extensions: &[&str]) -> Result<Vec<String>> {
    pick_files_labeled(title, "Media", extensions).await
}

/// Like [`pick_files`], with the name of the file type shown in the dialog's filter list
/// (e.g. "OpenLP Themes (*.otz)").
pub async fn pick_files_labeled(title: &str, label: &str, extensions: &[&str]) -> Result<Vec<String>> {
    pick_paths(title, label, extensions, false).await
}

/// AppleScript for `osascript -e <script> <prompt> [types...]`: files of the given types (any file when
/// none are given), several allowed, or one folder.
const MAC_PICK_FILES: &str = r#"on run argv
  activate
  set p to item 1 of argv
  if (count of argv) > 1 then
    set picked to choose file with prompt p of type (items 2 thru -1 of argv) with multiple selections allowed
  else
    set picked to choose file with prompt p with multiple selections allowed
  end if
  set out to ""
  repeat with f in picked
    set out to out & POSIX path of f & linefeed
  end repeat
  return out
end run"#;

const MAC_PICK_FOLDER: &str = r#"on run argv
  activate
  return POSIX path of (choose folder with prompt (item 1 of argv))
end run"#;

/// PowerShell for the Windows dialogs; the title and filter come from OW_TITLE and OW_FILTER.
const WIN_PICK_FILES: &str = r#"[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form -Property @{TopMost = $true}
$d = New-Object System.Windows.Forms.OpenFileDialog
$d.Title = $env:OW_TITLE
$d.Filter = $env:OW_FILTER
$d.Multiselect = $true
if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) { $d.FileNames -join "`n" }"#;

const WIN_PICK_FOLDER: &str = r#"[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form -Property @{TopMost = $true}
$d = New-Object System.Windows.Forms.FolderBrowserDialog
$d.Description = $env:OW_TITLE
if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) { $d.SelectedPath }"#;

/// The Windows dialog's `Filter`: "label|*.a;*.b|All files|*.*", or only "All files|*.*" when
/// no types are given (an empty pattern makes OpenFileDialog throw).
fn windows_filter(label: &str, extensions: &[&str]) -> String {
    let exts: Vec<&str> = extensions.iter().map(|e| e.trim()).filter(|e| !e.is_empty()).collect();
    if exts.is_empty() {
        return "All files|*.*".to_string();
    }
    let label = label.replace('|', " ");
    let pats = exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
    format!("{label}|{pats}|All files|*.*")
}

/// Show the system dialog for one import source: files of the given types (several allowed;
/// any file when `extensions` is empty), or one folder. Returns the chosen paths; empty when
/// cancelled.
pub async fn pick_paths(title: &str, filter_label: &str, extensions: &[&str], folder: bool) -> Result<Vec<String>> {
    // The browser tests: the paths to "choose" are in this file, and no dialog opens on the
    // screen of whoever runs them.
    if let Some(chosen) = std::env::var_os("OPENWORSHIP_TEST_PICKER") {
        let text = tokio::fs::read_to_string(chosen).await.unwrap_or_default();
        return Ok(text.lines().filter(|l| !l.is_empty()).map(str::to_string).collect());
    }
    let extensions: Vec<&str> = extensions.iter().copied().filter(|e| !e.trim().is_empty()).collect();
    let output = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("osascript");
        cmd.arg("-e").arg(if folder { MAC_PICK_FOLDER } else { MAC_PICK_FILES }).arg(title);
        if !folder {
            cmd.args(&extensions);
        }
        cmd.output().await?
    } else if cfg!(windows) {
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-NonInteractive", "-Command", if folder { WIN_PICK_FOLDER } else { WIN_PICK_FILES }])
            .env("OW_TITLE", title)
            .env("OW_FILTER", windows_filter(filter_label, &extensions));
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up
        cmd.output().await?
    } else {
        let mut args = vec!["--file-selection".to_string(), format!("--title={title}")];
        if folder {
            args.push("--directory".into());
        } else {
            args.extend(["--multiple".into(), "--separator=\n".into()]);
            if !extensions.is_empty() {
                let pats = extensions.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())]).collect::<Vec<_>>().join(" ");
                args.push(format!("--file-filter={} | {pats}", filter_label.replace('|', " ")));
            }
        }
        match Command::new("zenity").args(&args).output().await {
            Ok(o) => o,
            Err(_) => {
                let mut k = Command::new("kdialog");
                if folder {
                    k.args(["--getexistingdirectory", ".", "--title", title]);
                } else {
                    k.args(["--getopenfilename", "--multiple", "--separate-output", "."]);
                    if !extensions.is_empty() {
                        let pats = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(" ");
                        k.arg(format!("{pats}|{}", filter_label.replace('|', " ")));
                    }
                    k.args(["--title", title]);
                }
                k.output().await.map_err(|_| anyhow!("no file dialog found (install zenity or kdialog)"))?
            }
        }
    };
    if !output.status.success() {
        // Cancel: AppleScript error -128, zenity/kdialog exit 1, PowerShell prints nothing.
        let err = String::from_utf8_lossy(&output.stderr);
        if err.contains("-128") || output.status.code() == Some(1) {
            return Ok(Vec::new());
        }
        return Err(anyhow!("file dialog failed: {}", err.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_filters() {
        assert_eq!(windows_filter("Songs", &[]), "All files|*.*");
        assert_eq!(windows_filter("Songs", &[""]), "All files|*.*");
        assert_eq!(windows_filter("OpenLP Themes (*.otz)", &["otz"]), "OpenLP Themes (*.otz)|*.otz|All files|*.*");
        assert_eq!(windows_filter("A|B", &["xml", "txt"]), "A B|*.xml;*.txt|All files|*.*");
    }

    #[test]
    fn scripts_have_no_data_in_them() {
        for s in [WIN_PICK_FILES, WIN_PICK_FOLDER] {
            assert!(s.contains("$env:OW_TITLE"));
        }
        assert!(WIN_PICK_FILES.contains("$d.Filter = $env:OW_FILTER"));
        assert!(MAC_PICK_FILES.starts_with("on run argv") && MAC_PICK_FOLDER.starts_with("on run argv"));
    }

    /// The AppleScript must compile (osascript checks the syntax before showing anything).
    #[cfg(target_os = "macos")]
    #[test]
    fn applescripts_compile() {
        for (i, s) in [MAC_PICK_FILES, MAC_PICK_FOLDER].iter().enumerate() {
            let out = std::env::temp_dir().join(format!("ow-picker-{}-{i}.scpt", std::process::id()));
            let st = std::process::Command::new("osacompile").arg("-o").arg(&out).arg("-e").arg(s).output().unwrap();
            let _ = std::fs::remove_file(&out);
            assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
        }
    }
}
