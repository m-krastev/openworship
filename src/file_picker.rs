//! A native "open files" dialog on the computer running OpenWorship. The browser can't give a
//! web page real file paths, and mpv needs them, so the server shows the system dialog itself:
//! AppleScript on macOS, Windows Forms through PowerShell on Windows, zenity/kdialog on Linux.

use anyhow::{Result, anyhow};
use tokio::process::Command;

/// File extensions offered in the media dialog (what OpenLP's media plugin accepts, roughly).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "avi", "wmv", "webm", "mpg", "mpeg", "ts", "flv", "3gp", "ogv", "mp3", "wav", "ogg",
    "oga", "flac", "m4a", "aac", "wma", "opus",
];

/// OpenLP theme files (Theme Manager > Import Theme).
pub const THEME_EXTENSIONS: &[&str] = &["otz"];

/// Show the dialog and return the chosen files; an empty list when it was cancelled.
pub async fn pick_files(title: &str, extensions: &[&str]) -> Result<Vec<String>> {
    pick_files_labeled(title, "Media", extensions).await
}

/// Like [`pick_files`], with the name of the file type shown in the Windows dialog's filter
/// list (e.g. "OpenLP Themes (*.otz)").
pub async fn pick_files_labeled(title: &str, label: &str, extensions: &[&str]) -> Result<Vec<String>> {
    let output = if cfg!(target_os = "macos") {
        let types = extensions.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(", ");
        let script = format!(
            "activate\n\
             set picked to choose file with prompt \"{}\" of type {{{types}}} with multiple selections allowed\n\
             set out to \"\"\n\
             repeat with f in picked\n\
               set out to out & POSIX path of f & linefeed\n\
             end repeat\n\
             return out",
            title.replace('"', "'")
        );
        Command::new("osascript").arg("-e").arg(script).output().await?
    } else if cfg!(windows) {
        let filter = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        let script = format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8\n\
             Add-Type -AssemblyName System.Windows.Forms\n\
             $owner = New-Object System.Windows.Forms.Form -Property @{{TopMost = $true}}\n\
             $d = New-Object System.Windows.Forms.OpenFileDialog\n\
             $d.Title = '{}'\n\
             $d.Filter = '{}|{filter}|All files|*.*'\n\
             $d.Multiselect = $true\n\
             if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.FileNames -join \"`n\" }}",
            title.replace('\'', "''"),
            label.replace('\'', "''").replace('|', " ")
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-NonInteractive", "-Command", &script]);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes up
        cmd.output().await?
    } else {
        let zenity = Command::new("zenity")
            .args(["--file-selection", "--multiple", "--separator=\n", &format!("--title={title}")])
            .output()
            .await;
        match zenity {
            Ok(o) => o,
            Err(_) => Command::new("kdialog")
                .args(["--getopenfilename", "--multiple", "--separate-output", ".", "--title", title])
                .output()
                .await
                .map_err(|_| anyhow!("no file dialog found (install zenity or kdialog)"))?,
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

/// Show the system dialog for one import source: files of the given types (several allowed),
/// or one folder. Returns the chosen paths; empty when cancelled.
pub async fn pick_paths(title: &str, filter_label: &str, extensions: &[&str], folder: bool) -> Result<Vec<String>> {
    let output = if cfg!(target_os = "macos") {
        let prompt = title.replace('"', "'");
        let script = if folder {
            format!("activate\nreturn POSIX path of (choose folder with prompt \"{prompt}\")")
        } else {
            let of_type = if extensions.is_empty() {
                String::new()
            } else {
                format!(" of type {{{}}}", extensions.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(", "))
            };
            format!(
                "activate\n\
                 set picked to choose file with prompt \"{prompt}\"{of_type} with multiple selections allowed\n\
                 set out to \"\"\n\
                 repeat with f in picked\n\
                   set out to out & POSIX path of f & linefeed\n\
                 end repeat\n\
                 return out"
            )
        };
        Command::new("osascript").arg("-e").arg(script).output().await?
    } else if cfg!(windows) {
        let title = title.replace('\'', "''");
        let body = if folder {
            format!(
                "$d = New-Object System.Windows.Forms.FolderBrowserDialog\n\
                 $d.Description = '{title}'\n\
                 if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.SelectedPath }}"
            )
        } else {
            let label = filter_label.replace(['\'', '|'], " ");
            let filter = if extensions.is_empty() {
                "All files|*.*".to_string()
            } else {
                let pats = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
                format!("{label}|{pats}|All files|*.*")
            };
            format!(
                "$d = New-Object System.Windows.Forms.OpenFileDialog\n\
                 $d.Title = '{title}'\n\
                 $d.Filter = '{filter}'\n\
                 $d.Multiselect = $true\n\
                 if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.FileNames -join \"`n\" }}"
            )
        };
        let script = format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8\n\
             Add-Type -AssemblyName System.Windows.Forms\n\
             $owner = New-Object System.Windows.Forms.Form -Property @{{TopMost = $true}}\n\
             {body}"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-STA", "-NonInteractive", "-Command", &script]);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd.output().await?
    } else {
        let mut args = vec!["--file-selection".to_string(), format!("--title={title}")];
        if folder {
            args.push("--directory".into());
        } else {
            args.extend(["--multiple".into(), "--separator=\n".into()]);
            if !extensions.is_empty() {
                let pats = extensions.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())]).collect::<Vec<_>>().join(" ");
                args.push(format!("--file-filter={filter_label} | {pats}"));
            }
        }
        match Command::new("zenity").args(&args).output().await {
            Ok(o) => o,
            Err(_) => {
                let mut k = Command::new("kdialog");
                if folder {
                    k.args(["--getexistingdirectory", ".", "--title", title]);
                } else {
                    k.args(["--getopenfilename", "--multiple", "--separate-output", ".", "--title", title]);
                }
                k.output().await.map_err(|_| anyhow!("no file dialog found (install zenity or kdialog)"))?
            }
        }
    };
    if !output.status.success() {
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
