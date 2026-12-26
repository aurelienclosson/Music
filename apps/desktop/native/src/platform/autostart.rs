//! Single-banner OS autostart manager, `--minimized` startup flag parser, and `close_to_tray`
//! window close interception policy.
//!
//! Generates channel-isolated Windows Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! commands (`"...\SeaowMusic.exe" --minimized`) and Linux XDG `~/.config/autostart/seaow-music*.desktop`
//! entries without referencing legacy `deno`, `yt-dlp`, or WebView wrappers.

#[cfg(any(target_os = "linux", test))]
use std::fs;
#[cfg(any(target_os = "linux", test))]
use std::io;
use std::path::Path;
#[cfg(any(target_os = "linux", test))]
use std::path::PathBuf;

#[cfg(any(target_os = "linux", test))]
use seaowcore::library::fs_secure;

use crate::storage::ReleaseChannel;

pub const CLI_FLAG_MINIMIZED: &str = "--minimized";
#[cfg(any(windows, test))]
pub const WINDOWS_RUN_REGISTRY_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Parsed command-line boot flags passed to `seaowmusic` / `SeaowMusic.exe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StartupArgs {
    pub start_minimized: bool,
    pub start_mini_player: bool,
}

impl StartupArgs {
    /// Parses CLI arguments from an iterator (excluding `argv[0]`).
    pub fn from_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut parsed = Self::default();
        for arg in args {
            match arg.as_ref().trim() {
                CLI_FLAG_MINIMIZED => parsed.start_minimized = true,
                "--mini" => parsed.start_mini_player = true,
                _ => {}
            }
        }
        parsed
    }

    /// Parses process arguments from `std::env::args()`.
    pub fn from_env() -> Self {
        Self::from_args(std::env::args().skip(1))
    }
}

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

/// Decision returned when the user clicks the window close control (`×`) or presses `Alt+F4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCloseAction {
    /// Intercept window close, hide the main window to the system tray, and keep audio alive.
    HideToTray,
    /// Terminate the native single-process application cleanly.
    ExitProcess,
}

/// Evaluates whether a window close event should hide to tray or terminate the process.
///
/// Hiding is only ever allowed where a real tray icon exists, so the app can never turn into an
/// invisible process that blocks the next launch.
pub const fn resolve_window_close_action(
    close_to_tray_enabled: bool,
    explicit_quit: bool,
) -> WindowCloseAction {
    if close_to_tray_enabled && !explicit_quit && crate::platform::system_tray::is_supported() {
        WindowCloseAction::HideToTray
    } else {
        WindowCloseAction::ExitProcess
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
         Comment=Native single-process music player\n\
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

/// Resolves `<xdg_config_root>/autostart/<seaow-music[-ptb|-canary]>.desktop`.
#[cfg(any(target_os = "linux", test))]
pub fn linux_autostart_desktop_path(xdg_config_root: &Path, channel: ReleaseChannel) -> PathBuf {
    let id = AutostartIdentity::for_channel(channel);
    xdg_config_root
        .join("autostart")
        .join(id.linux_desktop_filename)
}

/// Writes or removes the channel-isolated Linux XDG autostart `.desktop` entry inside `xdg_config_root`.
#[cfg(any(target_os = "linux", test))]
pub fn sync_linux_xdg_autostart(
    xdg_config_root: &Path,
    channel: ReleaseChannel,
    exe_path: &Path,
    enabled: bool,
    launch_minimized: bool,
) -> io::Result<PathBuf> {
    let desktop_path = linux_autostart_desktop_path(xdg_config_root, channel);
    if enabled {
        if let Some(parent) = desktop_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = build_linux_desktop_entry(channel, exe_path, launch_minimized);
        fs_secure::write_private_atomic(&desktop_path, content.as_bytes())?;
    } else if desktop_path.exists() {
        fs::remove_file(&desktop_path)?;
    }
    Ok(desktop_path)
}

/// Synchronizes OS autostart registration in live desktop sessions (skipped in headless test mode).
pub fn sync_os_autostart(
    channel: ReleaseChannel,
    enabled: bool,
    launch_minimized: bool,
    headless_dry_run: bool,
) -> Result<(), String> {
    if headless_dry_run {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;

    #[cfg(target_os = "linux")]
    {
        let config_root = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| "XDG config directory unavailable".to_owned())?;
        sync_linux_xdg_autostart(&config_root, channel, &exe, enabled, launch_minimized)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let args = build_windows_registry_args(channel, Some(&exe), enabled, launch_minimized);
        Command::new("reg")
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (channel, exe, enabled, launch_minimized);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_quotes_paths_with_spaces_and_appends_minimized_flag() {
        let win_exe = Path::new(r"C:\Program Files\Seaow\Music\SeaowMusic.exe");
        assert_eq!(
            build_autostart_command(win_exe, true),
            r#""C:\Program Files\Seaow\Music\SeaowMusic.exe" --minimized"#
        );
        assert_eq!(
            build_autostart_command(win_exe, false),
            r#""C:\Program Files\Seaow\Music\SeaowMusic.exe""#
        );

        let reg_add = build_windows_registry_args(ReleaseChannel::Ptb, Some(win_exe), true, true);
        assert_eq!(reg_add[0], "add");
        assert_eq!(reg_add[1], WINDOWS_RUN_REGISTRY_KEY);
        assert_eq!(reg_add[3], "com.seaow.music.ptb");
        assert_eq!(
            reg_add[7],
            r#""C:\Program Files\Seaow\Music\SeaowMusic.exe" --minimized"#
        );

        let reg_del = build_windows_registry_args(ReleaseChannel::Ptb, Some(win_exe), false, true);
        assert_eq!(reg_del[0], "delete");
        assert_eq!(reg_del[3], "com.seaow.music.ptb");
    }

    #[test]
    fn linux_xdg_desktop_entries_isolate_channels_and_exclude_legacy_helpers() {
        let xdg_root =
            std::env::temp_dir().join(format!("seaow_autostart_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&xdg_root);

        let rel_exe = Path::new("/usr/bin/seaowmusic");
        let ptb_exe = Path::new("/usr/bin/seaowmusic_ptb");

        let rel_path =
            sync_linux_xdg_autostart(&xdg_root, ReleaseChannel::Release, rel_exe, true, true)
                .unwrap();
        let ptb_path =
            sync_linux_xdg_autostart(&xdg_root, ReleaseChannel::Ptb, ptb_exe, true, false).unwrap();

        assert!(rel_path.ends_with("autostart/seaow-music.desktop"));
        assert!(ptb_path.ends_with("autostart/seaow-music-ptb.desktop"));
        assert!(rel_path.is_file());
        assert!(ptb_path.is_file());

        let rel_text = fs::read_to_string(&rel_path).unwrap();
        assert!(rel_text.contains("Exec=\"/usr/bin/seaowmusic\" --minimized"));
        assert!(rel_text.contains("StartupWMClass=seaow-music"));
        assert!(!rel_text.to_ascii_lowercase().contains("deno"));
        assert!(!rel_text.to_ascii_lowercase().contains("yt-dlp"));
        assert!(!rel_text.to_ascii_lowercase().contains("webkit"));

        // Disabling PTB must leave Release intact.
        sync_linux_xdg_autostart(&xdg_root, ReleaseChannel::Ptb, ptb_exe, false, false).unwrap();
        assert!(!ptb_path.exists());
        assert!(rel_path.is_file());

        let _ = fs::remove_dir_all(&xdg_root);
    }

    #[test]
    fn cli_flag_parsing_and_close_to_tray_policy_behave_deterministically() {
        assert!(!StartupArgs::from_args(["--other"]).start_minimized);
        let args = StartupArgs::from_args(["--minimized", "--mini"]);
        assert!(args.start_minimized);
        assert!(args.start_mini_player);

        let expected_hide = if crate::platform::system_tray::is_supported() {
            WindowCloseAction::HideToTray
        } else {
            WindowCloseAction::ExitProcess
        };
        assert_eq!(resolve_window_close_action(true, false), expected_hide);
        assert_eq!(
            resolve_window_close_action(true, true),
            WindowCloseAction::ExitProcess
        );
        assert_eq!(
            resolve_window_close_action(false, false),
            WindowCloseAction::ExitProcess
        );
    }
}
