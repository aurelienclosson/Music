//! Window geometry modes (`Standard` vs `372x128` always-on-top `MiniPlayer`) and embedded
//! `--wid` `libmpv` video surface lifecycle (`VideoSurfaceBinder`).
//!
//! Ensures toggling `Titre | Clip` or floating video mode rebinds `libmpv` between headless
//! `vo=null` (`vid=no`) and native `--wid` (`vo=gpu`, `vid=auto`) in-process without ever spawning
//! an external media player or touching `%APPDATA%\mpv`.

use crate::audio::mpv_ffi::MpvVideoSurfaceConfig;

pub const STANDARD_WINDOW_WIDTH: f32 = 1152.0;
pub const STANDARD_WINDOW_HEIGHT: f32 = 648.0;
pub const STANDARD_MIN_WIDTH: f32 = 860.0;
pub const STANDARD_MIN_HEIGHT: f32 = 540.0;

pub const MINI_PLAYER_WIDTH: f32 = 372.0;
pub const MINI_PLAYER_HEIGHT: f32 = 128.0;

/// Active desktop shell presentation mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowMode {
    #[default]
    Standard,
    MiniPlayer {
        always_on_top: bool,
    },
}

/// Concrete window frame attributes applied to `iced::window` on mode transitions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowGeometrySpec {
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    pub resizable: bool,
    pub always_on_top: bool,
    pub decorations: bool,
}

impl WindowMode {
    pub const fn is_mini(self) -> bool {
        matches!(self, Self::MiniPlayer { .. })
    }

    pub const fn always_on_top(self) -> bool {
        match self {
            Self::Standard => false,
            Self::MiniPlayer { always_on_top } => always_on_top,
        }
    }

    pub const fn geometry(self) -> WindowGeometrySpec {
        match self {
            Self::Standard => WindowGeometrySpec {
                width: STANDARD_WINDOW_WIDTH,
                height: STANDARD_WINDOW_HEIGHT,
                min_width: STANDARD_MIN_WIDTH,
                min_height: STANDARD_MIN_HEIGHT,
                resizable: true,
                always_on_top: false,
                decorations: false,
            },
            Self::MiniPlayer { always_on_top } => WindowGeometrySpec {
                width: MINI_PLAYER_WIDTH,
                height: MINI_PLAYER_HEIGHT,
                min_width: MINI_PLAYER_WIDTH,
                min_height: MINI_PLAYER_HEIGHT,
                resizable: false,
                always_on_top,
                decorations: false,
            },
        }
    }
}

/// Stateful controller coordinating `Standard` <-> `MiniPlayer` (`372x128`) and tray visibility.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowModeController {
    pub mode: WindowMode,
    pub hidden_to_tray: bool,
    saved_sanctuary_before_mini: bool,
}

impl WindowModeController {
    pub fn new(_start_minimized: bool, start_mini_player: bool) -> Self {
        Self {
            mode: if start_mini_player {
                WindowMode::MiniPlayer {
                    always_on_top: true,
                }
            } else {
                WindowMode::Standard
            },
            // Starting minimized keeps a taskbar button; the window is never hidden at launch.
            hidden_to_tray: false,
            saved_sanctuary_before_mini: false,
        }
    }

    /// Enters compact `372x128` always-on-top Mini-Player mode, remembering whether Sanctuary was open.
    pub fn enter_mini_player(&mut self, currently_in_sanctuary: bool) -> WindowMode {
        self.saved_sanctuary_before_mini = currently_in_sanctuary;
        self.hidden_to_tray = false;
        self.mode = WindowMode::MiniPlayer {
            always_on_top: true,
        };
        self.mode
    }

    /// Restores `Standard` (`1152x648`) window mode and reports whether Expanded Sanctuary should reopen.
    pub fn restore_standard(&mut self) -> (WindowMode, bool) {
        let reopen_sanctuary = self.saved_sanctuary_before_mini;
        self.saved_sanctuary_before_mini = false;
        self.hidden_to_tray = false;
        self.mode = WindowMode::Standard;
        (self.mode, reopen_sanctuary)
    }

    /// Toggles between `Standard` and `MiniPlayer { always_on_top: true }`.
    pub fn toggle_mini_player(&mut self, currently_in_sanctuary: bool) -> (WindowMode, bool) {
        if self.mode.is_mini() {
            let (mode, restore_sanctuary) = self.restore_standard();
            (mode, restore_sanctuary)
        } else {
            let mode = self.enter_mini_player(currently_in_sanctuary);
            (mode, false)
        }
    }

    /// Flips the `always_on_top` pin flag while in `MiniPlayer` mode.
    pub fn toggle_mini_always_on_top(&mut self) -> WindowMode {
        if let WindowMode::MiniPlayer { always_on_top } = &mut self.mode {
            *always_on_top = !*always_on_top;
        }
        self.mode
    }
}

/// Manages native window handle (`--wid` `u64` HWND / X11 Window ID) binding and `vo=null` <-> `vo=gpu`
/// transitions on the in-process `libmpv` engine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoSurfaceBinder {
    host_wid: Option<u64>,
    floating_wid: Option<u64>,
    clip_stage_requested: bool,
    floating_mode: bool,
    active_config: MpvVideoSurfaceConfig,
    transitions: u64,
}

impl VideoSurfaceBinder {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub const fn active_config(&self) -> MpvVideoSurfaceConfig {
        self.active_config
    }

    #[cfg(test)]
    pub const fn transition_count(&self) -> u64 {
        self.transitions
    }

    #[cfg(test)]
    pub const fn is_rendering_video(&self) -> bool {
        self.active_config.wid.is_some()
    }

    /// Registers or clears the primary window's native handle (`HWND` on Windows, X11 `Window` ID on Linux).
    /// Zero (`0`) is rejected as an invalid handle.
    pub fn set_host_window_handle(&mut self, wid: Option<u64>) -> MpvVideoSurfaceConfig {
        self.host_wid = wid.filter(|&id| id != 0);
        self.recompute()
    }

    /// Registers or clears an optional detached floating video stage window handle.
    #[cfg(test)]
    pub fn set_floating_window_handle(&mut self, wid: Option<u64>) -> MpvVideoSurfaceConfig {
        self.floating_wid = wid.filter(|&id| id != 0);
        self.recompute()
    }

    /// Updates whether the user has selected `Clip` mode on a clip-capable track outside Mini-Player.
    pub fn set_clip_stage_active(&mut self, active: bool) -> MpvVideoSurfaceConfig {
        self.clip_stage_requested = active;
        if !active {
            self.floating_mode = false;
        }
        self.recompute()
    }

    /// Toggles floating video mode (`true` prefers `floating_wid`, falling back to `host_wid`).
    #[cfg(test)]
    pub fn set_floating_mode(&mut self, floating: bool) -> MpvVideoSurfaceConfig {
        self.floating_mode = floating && self.clip_stage_requested;
        self.recompute()
    }

    /// Immediately detaches any bound `--wid` surface and forces `vo=null` (`vid=no`).
    pub fn detach_to_headless_audio(&mut self) -> MpvVideoSurfaceConfig {
        self.clip_stage_requested = false;
        self.floating_mode = false;
        self.recompute()
    }

    fn recompute(&mut self) -> MpvVideoSurfaceConfig {
        let target_wid = if self.clip_stage_requested {
            if self.floating_mode {
                self.floating_wid.or(self.host_wid)
            } else {
                self.host_wid
            }
        } else {
            None
        };

        let next = target_wid
            .and_then(MpvVideoSurfaceConfig::embedded_gpu)
            .unwrap_or_else(MpvVideoSurfaceConfig::headless_audio);

        if next != self.active_config {
            self.active_config = next;
            self.transitions += 1;
        }
        self.active_config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mini_player_mode_enforces_exact_372x128_always_on_top_geometry_and_restores_sanctuary() {
        let mut ctl = WindowModeController::new(false, false);
        assert_eq!(ctl.mode, WindowMode::Standard);
        assert_eq!(ctl.mode.geometry().width, 1152.0);
        assert_eq!(ctl.mode.geometry().height, 648.0);
        assert_eq!(ctl.mode.geometry().min_width, 860.0);
        assert_eq!(ctl.mode.geometry().min_height, 540.0);
        assert!(!ctl.mode.geometry().always_on_top);

        let (mini_mode, _) = ctl.toggle_mini_player(true);
        assert_eq!(
            mini_mode,
            WindowMode::MiniPlayer {
                always_on_top: true
            }
        );
        let geo = mini_mode.geometry();
        assert_eq!(geo.width, 372.0);
        assert_eq!(geo.height, 128.0);
        assert!(!geo.resizable);
        assert!(geo.always_on_top);
        assert!(!geo.decorations);

        let unpinned = ctl.toggle_mini_always_on_top();
        assert_eq!(
            unpinned,
            WindowMode::MiniPlayer {
                always_on_top: false
            }
        );

        let (restored, reopen_sanctuary) = ctl.toggle_mini_player(false);
        assert_eq!(restored, WindowMode::Standard);
        assert!(reopen_sanctuary);
    }

    #[test]
    fn video_surface_binder_switches_cleanly_between_vo_null_and_embedded_wid_gpu() {
        let mut binder = VideoSurfaceBinder::new();
        assert_eq!(binder.active_config(), MpvVideoSurfaceConfig::headless_audio());
        assert!(!binder.is_rendering_video());

        // Zero handle must be rejected and remain vo=null.
        assert_eq!(
            binder.set_host_window_handle(Some(0)),
            MpvVideoSurfaceConfig::headless_audio()
        );

        // Binding valid HWND / X11 Window ID stays vo=null while in Song (audio-only) mode.
        assert_eq!(
            binder.set_host_window_handle(Some(0x0045_A1C0)),
            MpvVideoSurfaceConfig::headless_audio()
        );
        assert_eq!(binder.transition_count(), 0);

        // Switching Song -> Clip promotes to vo=gpu + wid=0x0045_A1C0 with config=no & ytdl=no.
        let clip_cfg = binder.set_clip_stage_active(true);
        assert_eq!(clip_cfg.wid, Some(0x0045_A1C0));
        assert_eq!(clip_cfg.vo, "gpu");
        assert_eq!(clip_cfg.vid, "auto");
        assert!(binder.is_rendering_video());
        assert_eq!(binder.transition_count(), 1);

        let props = clip_cfg.to_mpv_properties();
        assert!(props.iter().any(|(k, v)| *k == "config" && v == "no"));
        assert!(props.iter().any(|(k, v)| *k == "ytdl" && v == "no"));
        assert!(props.iter().any(|(k, v)| *k == "wid" && v == &0x0045_A1C0u64.to_string()));

        // Floating video rebinds to dedicated floating wid when attached.
        binder.set_floating_window_handle(Some(0x0099_BEEF));
        let float_cfg = binder.set_floating_mode(true);
        assert_eq!(float_cfg.wid, Some(0x0099_BEEF));
        assert_eq!(binder.transition_count(), 2);

        // Switching Clip -> Song detaches wid and restores vo=null & vid=no.
        let audio_cfg = binder.detach_to_headless_audio();
        assert_eq!(audio_cfg, MpvVideoSurfaceConfig::headless_audio());
        assert_eq!(audio_cfg.vo, "null");
        assert_eq!(audio_cfg.vid, "no");
        assert!(!binder.is_rendering_video());
        assert_eq!(binder.transition_count(), 3);
    }
}
