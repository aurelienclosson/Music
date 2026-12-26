//! Single-banner OS autostart manager for Windows (`HKCU\...\Run` via `reg.exe`) and Linux
//! XDG (`~/.config/autostart/seaow-music*.desktop`) with strict channel isolation.

#[cfg(any(target_os = "linux", test))]
use std::fs;
#[cfg(any(target_os = "linux", test))]
use std::io;
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;

#[cfg(any(target_os = "linux", test))]
use crate::library::fs_secure;

use super::storage::ReleaseChannel;

pub const CLI_FLAG_MINIMIZED: &str = "--minimized";
#[cfg(any(windows, test))]
pub const WINDOWS_RUN_REGISTRY_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Channel-isolated autostart registration metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutostartIdentity {
    pub windows_value_name: &'static str,
    pub linux_desktop_filename: &'static str,
    pub linux_icon_and_wm_class: &'static str,
    pub display_name: &'static str,
}

impl AutostartIdentity {
    pub const fn for_channel(channel: ReleaseChannel) -> Self {
        match channel {
            ReleaseChannel::Release => Self {
                windows_value_name: "com.seaow.music",
                linux_desktop_filename: "seaow-music.desktop",
                linux_icon_and_wm_class: "seaow-music",
                display_name: "Seaow Music",
            },
            ReleaseChannel::Beta => Self {
                windows_value_name: "com.seaow.music.beta",
                linux_desktop_filename: "seaow-music-beta.desktop",
                linux_icon_and_wm_class: "seaow-music-beta",
                display_name: "Seaow Music Beta",
            },
            ReleaseChannel::Nightly => Self {
                windows_value_name: "com.seaow.music.nightly",
                linux_desktop_filename: "seaow-music-nightly.desktop",
                linux_icon_and_wm_class: "seaow-music-nightly",
                display_name: "Seaow Music Nightly",
            },
            ReleaseChannel::Ptb => Self {
                windows_value_name: "com.seaow.music.ptb",
                linux_desktop_filename: "seaow-music-ptb.desktop",
                linux_icon_and_wm_class: "seaow-music-ptb",
                display_name: "Seaow Music PTB",
            },
            ReleaseChannel::Canary => Self {
                windows_value_name: "com.seaow.music.canary",
                linux_desktop_filename: "seaow-music-canary.desktop",
                linux_icon_and_wm_class: "seaow-music-canary",
                display_name: "Seaow Music Canary",
            },
        }
    }
}

/// Sanitizes an executable path (stripping quotes and control chars) and quotes it for OS autostart.
pub fn build_autostart_command(exe_path: &Path, launch_minimized: bool) -> String {
    let clean_exe: String = exe_path
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control() && *c != '"')
        .collect();
    if launch_minimized {
        format!("\"{clean_exe}\" {CLI_FLAG_MINIMIZED}")
    } else {
        format!("\"{clean_exe}\"")
    }
}

/// Builds deterministic `reg.exe` arguments for Windows `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
#[cfg(any(windows, test))]
pub fn build_windows_registry_args(
    channel: ReleaseChannel,
    exe_path: Option<&Path>,
    enabled: bool,
    launch_minimized: bool,
) -> Vec<String> {
    let id = AutostartIdentity::for_channel(channel);
    match (enabled, exe_path) {
        (true, Some(exe)) => vec![
            "add".into(),
            WINDOWS_RUN_REGISTRY_KEY.into(),
            "/v".into(),
            id.windows_value_name.into(),
            "/t".into(),
            "REG_SZ".into(),
            "/d".into(),
            build_autostart_command(exe, launch_minimized),
            "/f".into(),
        ],
        _ => vec![
            "delete".into(),
            WINDOWS_RUN_REGISTRY_KEY.into(),
            "/v".into(),
            id.windows_value_name.into(),
            "/f".into(),
        ],
    }
}

/// Generates a freedesktop.org XDG autostart `.desktop` file for Linux desktop environments.
#[cfg(any(target_os = "linux", test))]
pub fn build_linux_desktop_entry(
    channel: ReleaseChannel,
    exe_path: &Path,
    launch_minimized: bool,
) -> String {
    let id = AutostartIdentity::for_channel(channel);
    let exec_cmd = build_autostart_command(exe_path, launch_minimized);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={display}\n\
         Comment=Native music player\n\
         Exec={exec_cmd}\n\
         Icon={wm}\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Music;Player;\n\
         StartupWMClass={wm}\n\
         X-GNOME-Autostart-enabled=true\n",
        display = id.display_name,
        wm = id.linux_icon_and_wm_class,
    )
}

/// Writes or removes the channel-isolated Linux XDG autostart `.desktop` file inside `autostart_dir`.
#[cfg(any(target_os = "linux", test))]
pub fn sync_linux_autostart_in_dir(
    autostart_dir: &Path,
    channel: ReleaseChannel,
    exe_path: &Path,
    enabled: bool,
    launch_minimized: bool,
) -> io::Result<PathBuf> {
    let id = AutostartIdentity::for_channel(channel);
    let desktop_path = autostart_dir.join(id.linux_desktop_filename);
    if enabled {
        fs::create_dir_all(autostart_dir)?;
        let content = build_linux_desktop_entry(channel, exe_path, launch_minimized);
        fs_secure::write_private_atomic(&desktop_path, content.as_bytes())?;
    } else if desktop_path.exists() {
        fs::remove_file(&desktop_path)?;
    }
    Ok(desktop_path)
}

#[cfg(target_os = "linux")]
fn default_linux_autostart_dir() -> Result<PathBuf, String> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .map(|root| root.join("autostart"))
        .ok_or_else(|| "Unable to access saved files on this device.".to_owned())
}

/// Synchronizes OS autostart registration with optional `autostart_dir`, `exe_path`, and `dry_run` overrides.
pub fn sync_os_autostart_with_overrides(
    channel: ReleaseChannel,
    enabled: bool,
    launch_minimized: bool,
    autostart_dir_override: Option<&Path>,
    exe_override: Option<&Path>,
    dry_run: bool,
) -> Result<String, String> {
    let id = AutostartIdentity::for_channel(channel);
    let exe = match exe_override {
        Some(p) => p.to_path_buf(),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };

    #[cfg(target_os = "linux")]
    {
        let dir = match autostart_dir_override {
            Some(override_dir) => override_dir.to_path_buf(),
            None => default_linux_autostart_dir()?,
        };
        let target = dir.join(id.linux_desktop_filename);
        if dry_run {
            return Ok(target.to_string_lossy().into_owned());
        }
        let written =
            sync_linux_autostart_in_dir(&dir, channel, &exe, enabled, launch_minimized)
                .map_err(|e| e.to_string())?;
        Ok(written.to_string_lossy().into_owned())
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        let _ = autostart_dir_override;
        let reg_target = format!(r"{WINDOWS_RUN_REGISTRY_KEY}\{}", id.windows_value_name);
        if dry_run {
            return Ok(reg_target);
        }
        let args = build_windows_registry_args(channel, Some(&exe), enabled, launch_minimized);
        let status = Command::new("reg")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status()
            .map_err(|e| e.to_string())?;
        if enabled && !status.success() {
            return Err("Unable to update startup settings.".into());
        }
        Ok(reg_target)
    }
}
