//! Starting with Windows and Linux desktop sessions.
//!
//! Each channel (`com.seaow.music`, `com.seaow.music.ptb`, `com.seaow.music.canary`) manages its
//! own startup registration named after its identifier so enabling one never touches the others.

use tauri::AppHandle;

/// The argument that starts Seaow Music hidden in the notification area.
pub const MINIMIZED: &str = "--minimized";

/// What the OS runs: the executable between quotes (the path may hold spaces), then the argument.
fn command_line(exe: &str, minimized: bool) -> String {
    if minimized {
        format!("\"{exe}\" {MINIMIZED}")
    } else {
        format!("\"{exe}\"")
    }
}

/// True when this launch asked to stay out of the way.
pub fn started_minimized() -> bool {
    std::env::args().skip(1).any(|a| a == MINIMIZED)
}

/// Puts the start-with-OS entry in line with the settings.
pub fn apply(app: &AppHandle, enabled: bool, minimized: bool) {
    let name = app.config().identifier.clone();
    let display = crate::app_name(app);
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    sync(name, display, exe, enabled, minimized);
}

#[cfg(windows)]
fn sync(name: String, _display: String, exe: Option<String>, enabled: bool, minimized: bool) {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    std::thread::spawn(move || {
        let mut reg = Command::new("reg");
        match (enabled, exe) {
            (true, Some(exe)) => reg.args([
                "add",
                KEY,
                "/v",
                &name,
                "/t",
                "REG_SZ",
                "/d",
                &command_line(&exe, minimized),
                "/f",
            ]),
            _ => reg.args(["delete", KEY, "/v", &name, "/f"]),
        };
        let _ = reg
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    });
}

#[cfg(target_os = "linux")]
fn sync(name: String, display: String, exe: Option<String>, enabled: bool, minimized: bool) {
    use std::path::PathBuf;

    std::thread::spawn(move || {
        let Some(config_dir) = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        else {
            return;
        };
        let autostart_dir = config_dir.join("autostart");
        let desktop_file = autostart_dir.join(format!("{}.desktop", name.to_ascii_lowercase()));

        match (enabled, exe) {
            (true, Some(exe)) => {
                let _ = std::fs::create_dir_all(&autostart_dir);
                let exec_line = command_line(&exe, minimized);
                let content = format!(
                    "[Desktop Entry]\nType=Application\nName={display}\nComment=Music player for YouTube Music\nExec={exec_line}\nIcon=seaow-music\nTerminal=false\nCategories=AudioVideo;Audio;Music;Player;\nStartupWMClass=seaow-music\nX-GNOME-Autostart-enabled=true\n"
                );
                let _ = std::fs::write(&desktop_file, content);
            }
            _ => {
                let _ = std::fs::remove_file(&desktop_file);
            }
        }
    });
}

#[cfg(not(any(windows, target_os = "linux")))]
fn sync(_name: String, _display: String, _exe: Option<String>, _enabled: bool, _minimized: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_quotes_the_path_and_adds_the_flag_only_when_asked() {
        assert_eq!(
            command_line(r"C:\Program Files\Seaow\Music\seaow-music.exe", false),
            r#""C:\Program Files\Seaow\Music\seaow-music.exe""#
        );
        assert_eq!(
            command_line(r"C:\Seaow\Music\seaow-music.exe", true),
            r#""C:\Seaow\Music\seaow-music.exe" --minimized"#
        );
    }
}
