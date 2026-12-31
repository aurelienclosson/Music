//! Pointer-drag interaction handlers (`Scrubber`, `Volume`, `Crossfade`, 10-band `EqBand`,
//! `SidebarResize`), OS background polling, and Settings action dispatch kept modular for `<= 700`
//! lines per file.

use std::time::{Duration, Instant};

use engine::desktop::media_transport::MediaTransportCommand;
use engine::desktop::storage::ReleaseChannel;
use mizu::platform::{AppContext, WindowCommand};
use mizu::widgets::scrubber::scrubber_ratio_at_x;

use crate::ids::{self, UiAction};
use crate::model::Route;
use crate::state::{ActiveDrag, MusicApp};
use crate::system_tray::TrayRequest;

/// Polls debounced live search, OS tray/wakeup signals, SMTC/MPRIS2 media commands, and heap trim.
pub fn poll_os_and_background(
    app: &mut MusicApp,
    ctx: &mut AppContext<'_>,
    force_os_poll: bool,
) -> bool {
    let mut dirty = false;
    let now = Instant::now();

    if let Some((ref q, deadline)) = app.pending_search_query {
        if now >= deadline {
            let query = q.clone();
            app.pending_search_query = None;
            if !query.is_empty() {
                app.navigate(Route::Search(query), false);
                dirty = true;
            }
        }
    }

    if force_os_poll || now.duration_since(app.last_os_poll) >= Duration::from_millis(250) {
        app.last_os_poll = now;

        if app.updater.checking || app.updater.stage == "downloading" {
            let fresh = app.io.updater_status_snapshot();
            if fresh.percent != app.updater.percent || fresh.stage != app.updater.stage {
                app.updater = fresh;
                dirty = true;
            }
        }

        if app.os.take_wakeup_signal() {
            app.hidden_in_tray = false;
            app.os.hide_tray_icon();
            ctx.emit(WindowCommand::RestoreAndFocus);
            dirty = true;
        }

        if let Some(req) = app.os.poll_tray() {
            match req {
                TrayRequest::Show => {
                    app.hidden_in_tray = false;
                    app.os.hide_tray_icon();
                    ctx.emit(WindowCommand::RestoreAndFocus);
                    dirty = true;
                }
                TrayRequest::Quit => {
                    app.shutdown();
                    ctx.emit(WindowCommand::Close);
                    return false;
                }
            }
        }

        for cmd in app.os.drain_media_commands() {
            match cmd {
                MediaTransportCommand::Play => {
                    if let Some((ep, trk)) = app.audio.set_playing(true) {
                        app.io.resolve_playback(ep, trk, false, false);
                    }
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Pause => {
                    let _ = app.audio.set_playing(false);
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Toggle => {
                    if let Some((ep, trk)) = app.audio.toggle_play_pause() {
                        app.io.resolve_playback(ep, trk, false, false);
                    }
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Next => {
                    if let Some((ep, trk)) = app.audio.next_track() {
                        app.io.resolve_playback(ep, trk, false, false);
                    }
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Previous => {
                    if let Some((ep, trk)) = app.audio.prev_track() {
                        app.io.resolve_playback(ep, trk, false, false);
                    }
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Seek(pos) => {
                    app.audio.seek_seconds(pos);
                    app.sync_os_playback();
                    dirty = true;
                }
                MediaTransportCommand::Stop => {
                    app.audio.shutdown();
                    app.sync_os_playback();
                    dirty = true;
                }
            }
        }

        if app.pending_heap_compact {
            app.pending_heap_compact = false;
            ctx.emit(WindowCommand::CompactHeap);
        }
    }

    if app.exit_requested {
        app.exit_requested = false;
        app.shutdown();
        ctx.emit(WindowCommand::Close);
        return false;
    }
    dirty
}

/// Dispatches Settings & Updater [`UiAction`] variants (`SetThemeMode..InstallUpdateRestart`).
pub fn execute_settings_action(
    app: &mut MusicApp,
    action: UiAction,
    ctx: &mut AppContext<'_>,
) -> bool {
    match action {
        UiAction::SetThemeMode(mode) => {
            app.settings.theme_mode = mode.to_owned();
            app.persist_settings();
            ctx.emit(WindowCommand::SetDarkMode(app.tokens().is_dark));
            true
        }
        UiAction::SetLanguage(lang) => {
            app.settings.language = lang.to_owned();
            app.io.set_lang(lang);
            app.persist_settings();
            true
        }
        UiAction::SetQuality(q) => {
            let mut cfg = app.audio.audio_settings.clone();
            cfg.quality = match q {
                engine::audio::Quality::Low => "low".into(),
                engine::audio::Quality::Normal => "normal".into(),
                engine::audio::Quality::High => "high".into(),
            };
            app.audio.apply_audio_settings(cfg);
            app.io.set_quality(q);
            app.persist_settings();
            true
        }
        UiAction::ToggleNormalize => {
            let mut cfg = app.audio.audio_settings.clone();
            cfg.normalize = !cfg.normalize;
            app.audio.apply_audio_settings(cfg);
            app.persist_settings();
            true
        }
        UiAction::ResetEq => {
            let mut cfg = app.audio.audio_settings.clone();
            cfg.bands.clear();
            app.audio.apply_audio_settings(cfg);
            app.persist_settings();
            true
        }
        UiAction::StartGoogleSignIn => {
            if !app.sign_in_busy {
                app.sign_in_busy = true;
                app.io.start_google_sign_in();
                true
            } else {
                false
            }
        }
        UiAction::SignOut => {
            app.io.sign_out();
            true
        }
        UiAction::ResetRecommendations => {
            if app.io.reset_recommendations() {
                let msg = app.strings().account_reset_done;
                app.show_toast(msg);
            }
            true
        }
        UiAction::ToggleDiscord => {
            app.settings.discord_presence = !app.settings.discord_presence;
            app.persist_settings();
            app.sync_os_playback();
            true
        }
        UiAction::ToggleLastfm => {
            app.settings.lastfm_scrobbling = !app.settings.lastfm_scrobbling;
            app.persist_settings();
            true
        }
        UiAction::SubmitLastfmLogin => {
            if app.lastfm_busy {
                return false;
            }
            let user = app.lastfm_user_input.value.trim().to_owned();
            let pass = app.lastfm_pass_input.value.clone();
            if user.is_empty() || pass.is_empty() {
                app.lastfm_error = Some(app.strings().lastfm_error.to_owned());
                return true;
            }
            app.lastfm_busy = true;
            app.lastfm_error = None;
            app.io.lastfm_authenticate(user, pass);
            true
        }
        UiAction::DisconnectLastfm => {
            app.settings.lastfm_scrobbling = false;
            app.settings.lastfm_username.clear();
            app.persist_settings();
            app.io.lastfm_disconnect();
            true
        }
        UiAction::ToggleAutostart => {
            let next = !app.settings.launch_at_startup;
            if app.os.sync_autostart(next).is_ok() {
                app.settings.launch_at_startup = next;
                app.persist_settings();
            } else {
                let msg = app.strings().err_action_failed;
                app.show_toast(msg);
            }
            true
        }
        UiAction::ToggleCloseToTray => {
            app.settings.close_to_tray = !app.settings.close_to_tray;
            app.persist_settings();
            true
        }
        UiAction::RequestPurgeOffline => {
            app.purge_confirm_armed = true;
            true
        }
        UiAction::CancelPurgeOffline => {
            app.purge_confirm_armed = false;
            true
        }
        UiAction::ConfirmPurgeOffline => {
            app.purge_confirm_armed = false;
            app.io.purge_offline();
            let msg = app.strings().toast_download_removed;
            app.show_toast(msg);
            true
        }
        UiAction::SetUpdateChannel(ch) => {
            app.settings.update_channel = ch.slug().to_owned();
            app.persist_settings();
            let is_switch = ch != app.io.installed_channel();
            app.pending_channel_switch_install = is_switch;
            app.updater.checking = true;
            app.updater.stage = "checking".to_owned();
            app.io.check_updates(ch);
            true
        }
        UiAction::CheckUpdates => {
            app.pending_channel_switch_install = false;
            let ch = ReleaseChannel::from_identifier(&app.settings.update_channel);
            app.updater.checking = true;
            app.updater.stage = "checking".to_owned();
            app.io.check_updates(ch);
            true
        }
        UiAction::InstallUpdateRestart => {
            app.persist_settings();
            app.io.install_update_and_restart();
            true
        }
        _ => false,
    }
}

/// Updates state for an active horizontal drag at logical `x`, returning `true` if UI changed.
pub fn apply_drag_at_x(app: &mut MusicApp, drag: ActiveDrag, x: f32, ctx: &AppContext<'_>) -> bool {
    match drag {
        ActiveDrag::Scrubber => {
            let rect = ctx
                .hits
                .rect_of(ids::SANCTUARY_SCRUBBER)
                .or_else(|| ctx.hits.rect_of(ids::MINI_SCRUBBER))
                .or_else(|| ctx.hits.rect_of(ids::PLAYER_SCRUBBER));
            if let Some(rect) = rect {
                let ratio = scrubber_ratio_at_x(rect, x);
                app.audio.preview_seek_ratio(ratio);
                return true;
            }
        }
        ActiveDrag::Volume => {
            let rect = ctx
                .hits
                .rect_of(ids::SANCTUARY_VOLUME)
                .or_else(|| ctx.hits.rect_of(ids::PLAYER_VOLUME));
            if let Some(rect) = rect {
                let ratio = scrubber_ratio_at_x(rect, x);
                app.audio.set_volume((ratio * 100.0).round() as u8);
                return true;
            }
        }
        ActiveDrag::Crossfade => {
            if let Some(rect) = ctx.hits.rect_of(ids::SET_CROSSFADE) {
                let ratio = scrubber_ratio_at_x(rect, x);
                let secs = (ratio * 12.0).round().clamp(0.0, 12.0) as u32;
                let mut audio_cfg = app.audio.audio_settings.clone();
                let want_on = secs > 0;
                let want_secs = secs.max(1);
                if audio_cfg.crossfade != want_on
                    || (want_on && audio_cfg.crossfade_seconds != want_secs)
                {
                    audio_cfg.crossfade = want_on;
                    if want_on {
                        audio_cfg.crossfade_seconds = want_secs;
                    }
                    app.audio.apply_audio_settings(audio_cfg);
                    app.persist_settings();
                }
                return true;
            }
        }
        ActiveDrag::EqBand(idx) => {
            if let Some(rect) = ctx.hits.rect_of(ids::eq_band_slider(idx)) {
                let ratio = scrubber_ratio_at_x(rect, x);
                let db = ((ratio * 24.0) - 12.0).round().clamp(-12.0, 12.0);
                let mut audio_cfg = app.audio.audio_settings.clone();
                if audio_cfg.bands.len() != 10 {
                    audio_cfg.bands = vec![0.0; 10];
                }
                if idx < audio_cfg.bands.len()
                    && (audio_cfg.bands[idx] - f64::from(db)).abs() > 0.01
                {
                    audio_cfg.bands[idx] = f64::from(db);
                    app.audio.apply_audio_settings(audio_cfg);
                    app.persist_settings();
                }
                return true;
            }
        }
        ActiveDrag::SidebarResize => {
            let (next_collapsed, next_w) = if x < 112.0 {
                (true, 72.0)
            } else {
                (false, x.clamp(188.0, 360.0))
            };
            if app.sidebar_collapsed != next_collapsed || (app.sidebar_width - next_w).abs() > 0.5 {
                app.sidebar_collapsed = next_collapsed;
                app.sidebar_width = next_w;
                if !next_collapsed {
                    app.expanded_sidebar_width = next_w;
                }
                app.last_full_layout_valid = false;
                return true;
            }
        }
    }
    false
}
