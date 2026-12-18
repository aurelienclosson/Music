# LinuxAgent — Linux Platform & Multi-Distro Packaging

## Responsibilities

- **Native Linux Integration (`core/` & `apps/desktop/shell/src/`)**:
  - `core/src/library/paths.rs` & `apps/desktop/shell/src/shared/paths.rs`: Unified **`Seaow/Music`** directory hierarchy: `~/.config/Seaow/Music` (or `$XDG_CONFIG_HOME/Seaow/Music`) and `~/.local/share/Seaow/Music` (or `$XDG_DATA_HOME/Seaow/Music`), with isolated `Seaow/Music PTB` and `Seaow/Music Canary` siblings and restrictive `0700`/`0600` permissions.
  - `apps/desktop/shell/src/lib.rs`: PulseAudio/PipeWire role (`PULSE_PROP_media.role=music`), X11/XWayland compatibility (`GDK_BACKEND=x11`), WebKitGTK stability (`WEBKIT_DISABLE_DMABUF_RENDERER=1`), and `XInitThreads()`.
  - `apps/desktop/shell/src/shared/media.rs`: MPRIS2 D-Bus integration (`org.mpris.MediaPlayer2.seaow`) with `SetPosition`/`Stop` and bounded `safe_media_times` for GNOME, KDE Plasma, Waybar, and Hyprland.
  - `apps/desktop/shell/src/desktop/video.rs`: X11 initialization, detached floating video window (`video`, `__SEAOW_VIDEO__`), and `mirror_fullscreen(app, false)` synchronization.
  - `apps/desktop/shell/src/desktop/startup.rs`: XDG autostart entry under `~/.config/autostart/`.
  - `apps/desktop/shell/src/shared/player/`: Lookup of `libmpv.so.2` / `libmpv.so`, `yt-dlp`, and `deno` in `/usr/lib/seaow-music`, `~/.local/share/Seaow/Music/bin`, and `PATH`.
- **Packaging & Distribution**:
  - `tools/desktop/build_linux.sh` (Minisign passphrase passed strictly via `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, never as CLI arguments), `tools/desktop/deploy_updates.mjs`, `apps/desktop/assets/linux/Dockerfile.builder`, `apps/desktop/assets/linux/run_builder.sh` (`.deb`, `.rpm` when `rpmbuild` is available, `.AppImage` when `patchelf` is available), and `apps/desktop/assets/linux/com.seaow.music.desktop`.
  - `apps/desktop/assets/linux/arch/PKGBUILD` & `.SRCINFO` (pulling release bundles from `https://cdn.seaow.com/updates/release/`).
  - `apps/desktop/assets/linux/install.sh` (universal one-line Linux installer served at `https://cdn.seaow.com/install.sh` and `https://music.seaow.com/install.sh`).
