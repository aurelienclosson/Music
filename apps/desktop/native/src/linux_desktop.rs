//! Zero-root freedesktop.org desktop entry & icon registration for portable/non-Debian Linux
//! installs (Bazzite / Fedora Atomic, SteamOS, Arch, NixOS, openSUSE, or `~/.local/bin` runs).

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
const ICON_PNG_32: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_32.png"));
#[cfg(target_os = "linux")]
const ICON_PNG_128: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon_128.png"));

#[cfg(target_os = "linux")]
fn is_ephemeral_dev_binary(exe: &Path) -> bool {
    let s = exe.to_string_lossy();
    s.contains("/target/") || s.starts_with("/tmp/") || s.starts_with("/var/tmp/")
}

#[cfg(target_os = "linux")]
fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
}

/// Ensures `~/.local/share/applications/com.seaow.music.desktop` and hicolor icons exist when
/// running as a standalone user-space binary on immutable or non-Debian Linux distributions
/// (or unconditionally when `force` is `true`, e.g. `--install-desktop`).
#[cfg(target_os = "linux")]
pub fn ensure_linux_desktop_integration(force: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if !force && is_ephemeral_dev_binary(&exe) {
        return;
    }
    let system_desktop = Path::new("/usr/share/applications/com.seaow.music.desktop");
    if !force && exe.starts_with("/usr/") && system_desktop.is_file() {
        return;
    }
    let Some(data_home) = xdg_data_home() else {
        return;
    };

    for (size_dir, bytes) in [("32x32", ICON_PNG_32), ("128x128", ICON_PNG_128)] {
        let icon_dir = data_home.join("icons/hicolor").join(size_dir).join("apps");
        if fs::create_dir_all(&icon_dir).is_ok() {
            let icon_path = icon_dir.join("SeaowMusic.png");
            let needs_write = force
                || fs::metadata(&icon_path)
                    .map(|m| m.len() != bytes.len() as u64)
                    .unwrap_or(true);
            if needs_write {
                let _ = fs::write(&icon_path, bytes);
            }
        }
    }

    let apps_dir = data_home.join("applications");
    if fs::create_dir_all(&apps_dir).is_err() {
        return;
    }
    let desktop_path = apps_dir.join("com.seaow.music.desktop");
    let clean_exe: String = exe
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect();
    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Seaow Music\n\
         GenericName=Music Player\n\
         Comment=Single-process pure-Rust desktop music player for YouTube Music\n\
         Exec=\"{clean_exe}\" %U\n\
         Icon=SeaowMusic\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Music;Player;\n\
         Keywords=music;youtube;player;audio;\n\
         StartupWMClass=com.seaow.music\n\
         StartupNotify=true\n"
    );
    let already_matches = fs::read_to_string(&desktop_path)
        .map(|existing| existing == content)
        .unwrap_or(false);
    if !already_matches {
        let _ = fs::write(&desktop_path, content);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_linux_desktop_integration(_force: bool) {}
