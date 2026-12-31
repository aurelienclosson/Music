//! Cross-platform system browser discovery for ephemeral Google Sign-In across Windows and ALL
//! Linux distributions (native binaries, Flatpak, Snap, Homebrew, Distrobox/Toolbx).

use std::ffi::OsString;
#[cfg(any(target_os = "linux", test))]
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

use super::browser_auth::{build_browser_launch_args, build_firefox_launch_args};

/// Wire protocol used to capture cookies from the spawned ephemeral browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserProtocol {
    ChromiumCdp,
    FirefoxBidi,
}

/// OS packaging sandbox wrapping the discovered browser, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserSandbox {
    Native,
    Flatpak { flatpak_bin: PathBuf, app_id: String },
    Snap { snap_name: String },
}

/// Resolved browser target ready to spawn for ephemeral Google Sign-In.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserLaunchTarget {
    pub protocol: BrowserProtocol,
    pub display_name: String,
    pub executable: PathBuf,
    pub sandbox: BrowserSandbox,
}

#[cfg(target_os = "linux")]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn find_executable_in_paths(names: &[&str], extra_paths: &[&str]) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        let dirs: Vec<PathBuf> = std::env::split_paths(&path_var).collect();
        for &bin in names {
            if let Some(found) = dirs
                .iter()
                .map(|d| d.join(bin))
                .find(|p| is_executable_file(p))
            {
                return Some(found);
            }
        }
    }
    for &raw in extra_paths {
        let p = PathBuf::from(raw);
        if is_executable_file(&p) {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        let local_bin = PathBuf::from(home).join(".local").join("bin");
        for &bin in names {
            let cand = local_bin.join(bin);
            if is_executable_file(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

/// Detects whether a Linux browser executable is Snap-confined (so its ephemeral profile can be
/// placed inside `$HOME/snap/<snap_name>/common/` where AppArmor permits writes).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn detect_snap_name_for_path(path: &Path) -> Option<String> {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix("/snap/bin/") {
        let name = rest.split(['/', '.']).next().unwrap_or("").trim();
        if !name.is_empty() {
            return Some(name.to_owned());
        }
    }
    if let Ok(target) = fs::read_link(path) {
        let t = target.to_string_lossy();
        if t.contains("/snap") || t.ends_with("snap") {
            let stem = path.file_stem()?.to_string_lossy();
            let base = stem.strip_suffix("-browser").unwrap_or(&stem);
            if !base.is_empty() {
                return Some(base.to_owned());
            }
        }
    }
    // Ubuntu's `/usr/bin/chromium-browser` and `/usr/bin/firefox` can be tiny shell wrappers that
    // `exec /snap/bin/<snap>` — inspect only tiny files (< 16 KiB) to avoid reading ELF binaries.
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > 0 && meta.len() <= 16_384 {
            if let Ok(content) = fs::read_to_string(path) {
                if content.contains("/snap/bin/chromium") || content.contains("snap run chromium") {
                    return Some("chromium".to_owned());
                }
                if content.contains("/snap/bin/firefox") || content.contains("snap run firefox") {
                    return Some("firefox".to_owned());
                }
                if content.contains("/snap/bin/brave") || content.contains("snap run brave") {
                    return Some("brave".to_owned());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn find_flatpak_binary() -> Option<PathBuf> {
    find_executable_in_paths(
        &["flatpak"],
        &["/usr/bin/flatpak", "/run/host/usr/bin/flatpak"],
    )
}

#[cfg(target_os = "linux")]
fn is_flatpak_app_installed(flatpak_bin: &Path, app_id: &str) -> bool {
    let system_ref = PathBuf::from("/var/lib/flatpak/app")
        .join(app_id)
        .join("current")
        .join("active");
    if system_ref.exists() {
        return true;
    }
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        let user_ref = PathBuf::from(home)
            .join(".local/share/flatpak/app")
            .join(app_id)
            .join("current")
            .join("active");
        if user_ref.exists() {
            return true;
        }
    }
    Command::new(flatpak_bin)
        .args(["info", app_id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Discovers an already-installed native Chromium-based system browser supporting CDP debugging.
pub fn detect_system_chromium_browser() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        const CANDIDATES: &[(&str, &str)] = &[
            ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
            ("LocalAppData", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("LocalAppData", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
            ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
            ("LocalAppData", r"Microsoft\Edge\Application\msedge.exe"),
            ("LocalAppData", r"Vivaldi\Application\vivaldi.exe"),
        ];
        CANDIDATES.iter().find_map(|&(env_key, rel)| {
            let candidate = PathBuf::from(std::env::var_os(env_key)?).join(rel);
            candidate.is_file().then_some(candidate)
        })
    }
    #[cfg(target_os = "linux")]
    {
        const BINARIES: &[&str] = &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "brave-browser",
            "brave",
            "microsoft-edge",
            "microsoft-edge-stable",
            "vivaldi",
            "vivaldi-stable",
            "ungoogled-chromium",
            "opera",
        ];
        const EXTRA_PATHS: &[&str] = &[
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/opt/google/chrome/chrome",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/brave-browser",
            "/opt/brave.com/brave/brave-browser",
            "/usr/bin/microsoft-edge",
            "/opt/microsoft/msedge/msedge",
            "/usr/bin/vivaldi",
            "/opt/vivaldi/vivaldi",
            "/home/linuxbrew/.linuxbrew/bin/chromium",
            "/run/host/usr/bin/google-chrome",
            "/run/host/usr/bin/chromium",
            "/run/host/usr/bin/brave-browser",
            "/snap/bin/chromium",
            "/snap/bin/brave",
        ];
        find_executable_in_paths(BINARIES, EXTRA_PATHS)
    }
}

/// Discovers the best available sign-in browser (native Chromium, Flatpak Chromium, native/Snap
/// Firefox, or Flatpak Firefox — ensuring 1-click sign-in on Bazzite, SteamOS, Fedora, Arch,
/// Debian, Ubuntu, NixOS, and Windows).
pub fn detect_sign_in_browser() -> Option<BrowserLaunchTarget> {
    if let Some(exe) = detect_system_chromium_browser() {
        let display_name = exe
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("chromium")
            .to_owned();
        #[cfg(target_os = "linux")]
        let sandbox = match detect_snap_name_for_path(&exe) {
            Some(snap_name) => BrowserSandbox::Snap { snap_name },
            None => BrowserSandbox::Native,
        };
        #[cfg(not(target_os = "linux"))]
        let sandbox = BrowserSandbox::Native;

        return Some(BrowserLaunchTarget {
            protocol: BrowserProtocol::ChromiumCdp,
            display_name,
            executable: exe,
            sandbox,
        });
    }

    #[cfg(target_os = "linux")]
    {
        const FLATPAK_CHROMIUM_APPS: &[&str] = &[
            "com.google.Chrome",
            "com.brave.Browser",
            "org.chromium.Chromium",
            "com.microsoft.Edge",
            "com.vivaldi.Vivaldi",
            "io.github.ungoogled_software.ungoogled_chromium",
            "com.opera.Opera",
        ];
        let flatpak_bin = find_flatpak_binary();
        if let Some(ref fp) = flatpak_bin {
            for &app_id in FLATPAK_CHROMIUM_APPS {
                if is_flatpak_app_installed(fp, app_id) {
                    return Some(BrowserLaunchTarget {
                        protocol: BrowserProtocol::ChromiumCdp,
                        display_name: format!("flatpak:{app_id}"),
                        executable: fp.clone(),
                        sandbox: BrowserSandbox::Flatpak {
                            flatpak_bin: fp.clone(),
                            app_id: app_id.to_owned(),
                        },
                    });
                }
            }
        }

        const FIREFOX_BINARIES: &[&str] = &[
            "firefox",
            "firefox-esr",
            "librewolf",
            "zen-browser",
            "zen",
            "floorp",
            "waterfox",
        ];
        const FIREFOX_EXTRA: &[&str] = &[
            "/usr/bin/firefox",
            "/usr/bin/firefox-esr",
            "/opt/firefox/firefox",
            "/usr/bin/librewolf",
            "/run/host/usr/bin/firefox",
            "/snap/bin/firefox",
        ];
        if let Some(ff_exe) = find_executable_in_paths(FIREFOX_BINARIES, FIREFOX_EXTRA) {
            let display_name = ff_exe
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("firefox")
                .to_owned();
            let sandbox = match detect_snap_name_for_path(&ff_exe) {
                Some(snap_name) => BrowserSandbox::Snap { snap_name },
                None => BrowserSandbox::Native,
            };
            return Some(BrowserLaunchTarget {
                protocol: BrowserProtocol::FirefoxBidi,
                display_name,
                executable: ff_exe,
                sandbox,
            });
        }

        const FLATPAK_FIREFOX_APPS: &[&str] = &[
            "org.mozilla.firefox",
            "io.gitlab.librewolf-community",
            "app.zen_browser.zen",
            "one.ablaze.floorp",
        ];
        if let Some(ref fp) = flatpak_bin {
            for &app_id in FLATPAK_FIREFOX_APPS {
                if is_flatpak_app_installed(fp, app_id) {
                    return Some(BrowserLaunchTarget {
                        protocol: BrowserProtocol::FirefoxBidi,
                        display_name: format!("flatpak:{app_id}"),
                        executable: fp.clone(),
                        sandbox: BrowserSandbox::Flatpak {
                            flatpak_bin: fp.clone(),
                            app_id: app_id.to_owned(),
                        },
                    });
                }
            }
        }
    }

    #[cfg(windows)]
    {
        const FIREFOX_WIN: &[(&str, &str)] = &[
            ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
            ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
            ("LocalAppData", r"Mozilla Firefox\firefox.exe"),
        ];
        if let Some(ff_exe) = FIREFOX_WIN.iter().find_map(|&(env_key, rel)| {
            let cand = PathBuf::from(std::env::var_os(env_key)?).join(rel);
            cand.is_file().then_some(cand)
        }) {
            return Some(BrowserLaunchTarget {
                protocol: BrowserProtocol::FirefoxBidi,
                display_name: "firefox.exe".to_owned(),
                executable: ff_exe,
                sandbox: BrowserSandbox::Native,
            });
        }
    }

    None
}

/// Builds the full executable + argv pair for any [`BrowserLaunchTarget`] (wrapping Flatpak
/// browsers with `flatpak run --filesystem=<profile_dir>:create <app_id> ...`).
pub fn build_target_command_args(
    target: &BrowserLaunchTarget,
    profile_dir: &Path,
    port: u16,
) -> (PathBuf, Vec<OsString>) {
    let browser_args = match target.protocol {
        BrowserProtocol::ChromiumCdp => build_browser_launch_args(profile_dir, port),
        BrowserProtocol::FirefoxBidi => build_firefox_launch_args(profile_dir, port),
    };
    match &target.sandbox {
        BrowserSandbox::Flatpak {
            flatpak_bin,
            app_id,
        } => {
            let mut fs_arg = OsString::from("--filesystem=");
            fs_arg.push(profile_dir.as_os_str());
            fs_arg.push(":create");
            let mut args = Vec::with_capacity(browser_args.len() + 3);
            args.push(OsString::from("run"));
            args.push(fs_arg);
            args.push(OsString::from(app_id));
            args.extend(browser_args);
            (flatpak_bin.clone(), args)
        }
        BrowserSandbox::Native | BrowserSandbox::Snap { .. } => {
            (target.executable.clone(), browser_args)
        }
    }
}
