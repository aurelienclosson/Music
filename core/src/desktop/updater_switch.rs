//! Cross-channel clean silent uninstall + reinstall handoff helper for the Desktop OTA updater.
//!
//! When switching channels (`Production <-> Beta <-> Nightly`), running the target installer on
//! top of an older channel can leave stale binaries, DLLs, or Flutter `data/` directories behind.
//! On Windows, this module spawns a hidden zero-window PowerShell handoff (with all paths passed
//! strictly via environment variables — zero shell string interpolation) that:
//!   1. Waits for the exiting process PID to finish releasing locks/handles.
//!   2. Executes `<install_dir>\uninstall.exe /S _?=<install_dir>` synchronously if present.
//!   3. Removes any leftover executables/DLLs/Flutter `data/` inside `<install_dir>` while NEVER
//!      touching user profile data (`Seaow\Music`).
//!   4. Runs the cryptographically verified target channel installer silently (`/S`) with
//!      `SEAOW_UPDATE_RESTART` and removes the staged setup file afterwards.
//!   5. Ensures the newly installed executable (`SeaowMusic.exe` or legacy `seaow-music.exe`)
//!      launches automatically if the target installer did not self-relaunch under `/S`.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::updater_verify::UpdaterError;

/// Constant zero-interpolation PowerShell script reading all parameters strictly from env vars.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) const WINDOWS_CHANNEL_SWITCH_SCRIPT: &str = r#"
$oldPid = [int]$env:SEAOW_SW_PID
$inst = $env:SEAOW_SW_INSTALL_DIR
$setup = $env:SEAOW_SW_SETUP
for ($i = 0; $i -lt 40; $i++) {
  if (-not (Get-Process -Id $oldPid -ErrorAction SilentlyContinue)) { break }
  Start-Sleep -Milliseconds 200
}
if ($inst -and (Test-Path -LiteralPath $inst)) {
  $uninst = Join-Path $inst 'uninstall.exe'
  if (Test-Path -LiteralPath $uninst) {
    $u = Start-Process -FilePath $uninst -ArgumentList @('/S', "_?=$inst") -WindowStyle Hidden -PassThru -ErrorAction SilentlyContinue
    if ($u) { $u.WaitForExit(30000) | Out-Null }
  }
  foreach ($item in @('SeaowMusic.exe','seaow-music.exe','seaowmusic.exe','seaowmizu.exe','uninstall.exe','libmpv-2.dll','libmpv-source.txt','data','icons')) {
    $t = Join-Path $inst $item
    if (Test-Path -LiteralPath $t) { Remove-Item -LiteralPath $t -Recurse -Force -ErrorAction SilentlyContinue }
  }
  Get-ChildItem -LiteralPath $inst -Filter '*.dll' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
$env:SEAOW_UPDATE_RESTART = "$oldPid"
$env:SEAOW_NO_SHADOW = '1'
$p = Start-Process -FilePath $setup -ArgumentList @('/S') -WindowStyle Hidden -PassThru
if ($p) { $p.WaitForExit(120000) | Out-Null }
if ($setup -and (Test-Path -LiteralPath $setup)) {
  Remove-Item -LiteralPath $setup -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 600
$running = Get-Process -Name 'SeaowMusic','seaow-music','seaowmusic' -ErrorAction SilentlyContinue
if (-not $running -and $inst) {
  foreach ($exe in @('SeaowMusic.exe','seaow-music.exe')) {
    $cand = Join-Path $inst $exe
    if (Test-Path -LiteralPath $cand) {
      Start-Process -FilePath $cand | Out-Null
      break
    }
  }
}
"#;

/// Validates that `exe_path` resides in a dedicated Seaow Music install directory (never a drive
/// root, system directory, or user profile root) and returns its parent directory.
#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub(crate) fn validated_install_dir_from_exe(exe_path: &Path) -> Option<PathBuf> {
    let parent = exe_path.parent()?;
    let leaf = parent.file_name()?.to_string_lossy().to_ascii_lowercase();
    let looks_like_app_dir = leaf.contains("seaow")
        || parent.join("uninstall.exe").is_file()
        || parent.join("icons").join("icon.ico").is_file();
    if looks_like_app_dir && parent.components().count() >= 3 {
        Some(parent.to_path_buf())
    } else {
        None
    }
}

/// Spawns either a direct verified update binary or — on Windows cross-channel switches — the
/// hidden clean uninstall-then-reinstall handoff so zero old-channel residues remain.
pub(crate) fn spawn_verified_update(
    binary_path: &Path,
    is_channel_switch: bool,
) -> Result<(), UpdaterError> {
    let current_pid = std::process::id().to_string();

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        super::instance::allow_foreground_for(None);

        if is_channel_switch {
            let install_dir = std::env::current_exe()
                .ok()
                .and_then(|p| validated_install_dir_from_exe(&p));
            if let Some(inst_dir) = install_dir {
                let mut cmd = Command::new("powershell.exe");
                cmd.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    WINDOWS_CHANNEL_SWITCH_SCRIPT,
                ])
                .env("SEAOW_SW_PID", &current_pid)
                .env("SEAOW_SW_INSTALL_DIR", &inst_dir)
                .env("SEAOW_SW_SETUP", binary_path)
                .env("SEAOW_UPDATE_RESTART", &current_pid)
                .env("SEAOW_NO_SHADOW", "1")
                .creation_flags(0x0800_0000);
                cmd.spawn()
                    .map_err(|e| UpdaterError::SpawnFailed(e.to_string()))?;
                return Ok(());
            }
        }

        let mut cmd = Command::new(binary_path);
        cmd.arg("/S")
            .env("SEAOW_UPDATE_RESTART", &current_pid)
            .env("SEAOW_NO_SHADOW", "1")
            .creation_flags(0x0800_0000);
        cmd.spawn()
            .map_err(|e| UpdaterError::SpawnFailed(e.to_string()))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = is_channel_switch;
        let launch_path = try_atomic_replace_user_linux_binary(binary_path)
            .unwrap_or_else(|| binary_path.to_path_buf());
        let mut cmd = Command::new(&launch_path);
        cmd.env("SEAOW_UPDATE_RESTART", &current_pid);
        cmd.env("SEAOW_NO_SHADOW", "1");
        cmd.spawn()
            .map_err(|e| UpdaterError::SpawnFailed(e.to_string()))?;
        Ok(())
    }
}

/// On Linux user-space installs (Bazzite, SteamOS, Fedora Atomic, Arch, or `~/.local/bin/SeaowMusic`),
/// atomically replaces the running executable in-place via sibling temp file + `rename` so OTA
/// updates and channel switches persist permanently across future launcher starts.
#[cfg(not(target_os = "windows"))]
pub(crate) fn try_atomic_replace_user_linux_binary(staged_binary: &Path) -> Option<PathBuf> {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let current_exe = std::env::current_exe().ok()?;
    let target = if is_user_writable_seaow_binary(&current_exe) {
        current_exe
    } else {
        return None;
    };
    let parent = target.parent()?;
    let file_name = target.file_name()?.to_string_lossy();
    let tmp = parent.join(format!(".{file_name}.ota_tmp_{}", std::process::id()));
    if fs::copy(staged_binary, &tmp).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755)).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    let _ = fs::remove_file(staged_binary);
    Some(target)
}

#[cfg(any(not(target_os = "windows"), test))]
pub(crate) fn is_user_writable_seaow_binary(exe_path: &Path) -> bool {
    let raw = exe_path.to_string_lossy();
    if raw.starts_with("/usr/") || raw.starts_with("/opt/") || raw.starts_with("/bin/") {
        return false;
    }
    let name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !name.contains("seaow") {
        return false;
    }
    exe_path
        .parent()
        .is_some_and(|p| p.components().count() >= 3 && p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validated_install_dir_accepts_seaow_install_and_rejects_roots() {
        assert_eq!(
            validated_install_dir_from_exe(Path::new("/Users/me/Programs/Seaow Music/SeaowMusic.exe")),
            Some(PathBuf::from("/Users/me/Programs/Seaow Music"))
        );
        assert_eq!(
            validated_install_dir_from_exe(Path::new("/SeaowMusic.exe")),
            None
        );
        assert_eq!(
            validated_install_dir_from_exe(Path::new("/Users/me/Downloads/SeaowMusic.exe")),
            None
        );
    }

    #[test]
    fn user_writable_linux_binary_check_protects_system_paths() {
        assert!(!is_user_writable_seaow_binary(Path::new("/usr/bin/SeaowMusic")));
        assert!(!is_user_writable_seaow_binary(Path::new("/opt/seaow/SeaowMusic")));
        assert!(!is_user_writable_seaow_binary(Path::new("/tmp/SeaowMusic")));
        assert!(!is_user_writable_seaow_binary(Path::new("/tmp/unrelated_bin")));
        let nested = std::env::temp_dir().join(format!("seaow_ota_bin_{}", std::process::id()));
        std::fs::create_dir_all(&nested).unwrap();
        assert!(is_user_writable_seaow_binary(&nested.join("SeaowMusic")));
        let _ = std::fs::remove_dir_all(&nested);
    }

    #[test]
    fn windows_channel_switch_script_uses_env_vars_and_synchronous_silent_uninstall() {
        assert!(WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("$env:SEAOW_SW_INSTALL_DIR"));
        assert!(WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("$env:SEAOW_SW_SETUP"));
        assert!(WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("\"_?=$inst\""));
        assert!(WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("SeaowMusic.exe"));
        assert!(WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("seaow-music.exe"));
        assert!(!WINDOWS_CHANNEL_SWITCH_SCRIPT.contains("AppData"));
    }
}
