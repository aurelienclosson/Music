//! Dispatch of all high-level [`UiAction`] variants for [`SeaowDesktopApp`].

use mizu::platform::{AppContext, WindowCommand};

use crate::events::SeaowDesktopApp;
use crate::events_drag::execute_settings_action;
use crate::ids::{self, UiAction};
use crate::model::{OverlayState, Route, WindowMode};
use crate::state_anim::ModalCoverEdit;
use crate::system_tray;

/// Executes a single [`UiAction`], returning `true` when the UI requires redrawing.
pub fn execute_action(
    host: &mut SeaowDesktopApp,
    action: UiAction,
    ctx: &mut AppContext<'_>,
) -> bool {
    let app = &mut host.app;
    app.mark_full_redraw();
    match action {
        UiAction::Navigate(route) => {
            host.focus_text_input(mizu::layout::WidgetId(0));
            ctx.scrolls.reset(ids::MAIN_SCROLL);
            host.app.navigate(route, true);
            true
        }
        UiAction::OpenArtist { id, name } => {
            host.focus_text_input(mizu::layout::WidgetId(0));
            ctx.scrolls.reset(ids::MAIN_SCROLL);
            host.app.open_artist(id, name);
            true
        }
        UiAction::SelectSidebarPlaylist { id, kind, .. } => {
            host.focus_text_input(mizu::layout::WidgetId(0));
            ctx.scrolls.reset(ids::MAIN_SCROLL);
            host.app.navigate(Route::Collection { id, kind }, true);
            true
        }
        UiAction::GoBack => {
            ctx.scrolls.reset(ids::MAIN_SCROLL);
            app.go_back()
        }
        UiAction::GoForward => {
            ctx.scrolls.reset(ids::MAIN_SCROLL);
            app.go_forward()
        }
        UiAction::ToggleSidebar => {
            app.sidebar_collapsed = !app.sidebar_collapsed;
            app.sidebar_width = if app.sidebar_collapsed {
                72.0
            } else {
                app.expanded_sidebar_width.clamp(188.0, 360.0)
            };
            app.last_full_layout_valid = false;
            app.persist_settings();
            true
        }
        UiAction::FocusSearch => {
            host.focus_text_input(ids::TOPBAR_SEARCH);
            true
        }
        UiAction::FocusTextInput(id) => {
            host.focus_text_input(id);
            true
        }
        UiAction::ClearSearch => {
            app.search_input.clear();
            app.pending_search_query = None;
            app.search_tracks.clear();
            app.search_others.clear();
            if matches!(app.route, Route::Search(_)) {
                app.navigate(Route::Home, false);
            }
            true
        }
        UiAction::ToggleTogether => {
            app.together_popover_open = !app.together_popover_open;
            app.transitions.set_together_open(app.together_popover_open);
            if app.together_popover_open {
                app.overlay = OverlayState::None;
            }
            true
        }
        UiAction::StartTogetherSession => {
            match app.io.generate_together_code() {
                Ok(code) => app.together_code = Some(code),
                Err(e) => {
                    let msg = app.strings().err_action_failed;
                    app.set_user_error("together generate", &e, msg);
                }
            }
            true
        }
        UiAction::JoinTogetherSession => {
            let raw = app.together_join_input.value.trim().to_owned();
            if !raw.is_empty() {
                match app.io.validate_together_code(&raw) {
                    Ok(code) => {
                        app.together_code = Some(code);
                        app.together_join_input.clear();
                    }
                    Err(e) => {
                        let msg = app.strings().err_action_failed;
                        app.set_user_error("together join", &e, msg);
                    }
                }
            }
            true
        }
        UiAction::LeaveTogetherSession => {
            app.together_code = None;
            true
        }
        UiAction::ToggleMiniPlayer => {
            app.overlay = OverlayState::None;
            app.together_popover_open = false;
            app.expanded_player = false;
            app.last_full_layout_valid = false;
            if app.window_mode == WindowMode::Standard {
                app.window_mode = WindowMode::MiniPlayer;
                ctx.emit(WindowCommand::SetMode {
                    width: 372.0,
                    height: 128.0,
                    min_width: 372.0,
                    min_height: 128.0,
                    resizable: false,
                    always_on_top: true,
                });
            } else {
                app.window_mode = WindowMode::Standard;
                ctx.emit(WindowCommand::SetMode {
                    width: 1340.0,
                    height: 840.0,
                    min_width: 960.0,
                    min_height: 620.0,
                    resizable: true,
                    always_on_top: false,
                });
            }
            true
        }
        UiAction::OpenSettings(section) => {
            app.together_popover_open = false;
            app.transitions.set_together_open(false);
            app.purge_confirm_armed = false;
            app.settings_section = section;
            app.overlay = OverlayState::Settings;
            app.transitions.trigger_overlay();
            ctx.scrolls.reset(ids::SETTINGS_SCROLL);
            true
        }
        UiAction::SelectSettingsSection(section) => {
            app.settings_section = section;
            app.purge_confirm_armed = false;
            app.transitions.trigger_settings_tab();
            ctx.scrolls.reset(ids::SETTINGS_SCROLL);
            true
        }
        UiAction::CloseOverlay => {
            app.overlay = OverlayState::None;
            app.modal_cover_edit = ModalCoverEdit::Unchanged;
            app.purge_confirm_armed = false;
            app.schedule_memory_trim(2);
            host.focus_text_input(mizu::layout::WidgetId(0));
            true
        }
        UiAction::WindowMinimize => {
            app.pressed = None;
            ctx.emit(WindowCommand::Minimize);
            false
        }
        UiAction::WindowToggleMaximize => {
            app.pressed = None;
            app.last_full_layout_valid = false;
            ctx.emit(WindowCommand::ToggleMaximize);
            true
        }
        UiAction::WindowClose => {
            app.pressed = None;
            if app.settings.close_to_tray && system_tray::is_supported() {
                let s = app.strings();
                if app.os.show_tray_icon(s.tray_open, s.tray_quit) {
                    app.hidden_in_tray = true;
                    ctx.emit(WindowCommand::SetVisible(false));
                    return false;
                }
            }
            app.shutdown();
            ctx.emit(WindowCommand::Close);
            false
        }
        UiAction::QuitApp => {
            app.pressed = None;
            app.shutdown();
            ctx.emit(WindowCommand::Close);
            false
        }
        UiAction::SelectMood(mood) => {
            if app.home_mood != mood {
                app.home_mood = mood;
                app.hero_slide = 0;
                app.transitions.trigger_route();
                if mood.browse_slug().is_some() && !app.mood_shelves.contains_key(&mood.index()) {
                    app.io.load_mood(mood);
                }
                true
            } else {
                false
            }
        }
        UiAction::SelectExploreTab(tab) => {
            if app.explore_tab != tab {
                app.explore_tab = tab;
                app.transitions.trigger_route();
                if !app.explore_shelves.contains_key(&tab.index()) {
                    app.io.load_explore(tab);
                }
                true
            } else {
                false
            }
        }
        UiAction::SelectLibraryTab(tab) => {
            if app.library_tab != tab {
                app.library_tab = tab;
                app.transitions.trigger_route();
                true
            } else {
                false
            }
        }
        UiAction::SelectHeroSlide(idx) => {
            if app.hero_slide != idx {
                app.hero_slide = idx;
                true
            } else {
                false
            }
        }
        UiAction::ScrollShelfPage(scroll_id) => {
            let cur = ctx.scrolls.get(scroll_id);
            if cur.max_x() <= 1.0 {
                false
            } else if cur.x + 8.0 >= cur.max_x() {
                ctx.scrolls.scroll_to_smooth(scroll_id, 0.0, cur.y);
                true
            } else {
                let step = (cur.viewport_width * 0.75).max(186.0);
                ctx.scrolls.scroll_by_smooth(scroll_id, step, 0.0)
            }
        }
        UiAction::PlayCollection { id, kind, shuffle } => {
            app.play_collection(kind, id, shuffle);
            true
        }
        UiAction::PlayTrackList {
            tracks,
            index,
            shuffle,
        } => {
            app.play_tracks(tracks, index, shuffle);
            true
        }
        UiAction::PlayNext(track) => {
            app.overlay = OverlayState::None;
            if let Some((ep, trk)) = app.audio.play_next(track) {
                app.io.resolve_playback(ep, trk, false, false);
                app.sync_os_playback();
            } else {
                let msg = app.strings().toast_added_next;
                app.show_toast(msg);
            }
            true
        }
        UiAction::AddToQueue(track) => {
            app.overlay = OverlayState::None;
            if let Some((ep, trk)) = app.audio.add_to_queue(track) {
                app.io.resolve_playback(ep, trk, false, false);
                app.sync_os_playback();
            } else {
                let msg = app.strings().toast_added_queue;
                app.show_toast(msg);
            }
            true
        }
        UiAction::ToggleLike(track) => {
            app.toggle_like(&track);
            true
        }
        UiAction::DownloadCollection { id, kind } => {
            let msg = app.strings().toast_download_started;
            app.show_toast(msg);
            app.io.download_collection(kind, id);
            true
        }
        UiAction::ToggleSubscribeArtist { id, subscribe } => {
            if let Some(ref mut artist) = app.active_artist {
                if artist.id == id {
                    artist.subscribed = subscribe;
                }
            }
            app.io.toggle_subscribe(id, subscribe);
            true
        }
        UiAction::TogglePlayPause => {
            if let Some((ep, trk)) = app.audio.toggle_play_pause() {
                app.io.resolve_playback(ep, trk, false, false);
            }
            app.sync_os_playback();
            true
        }
        UiAction::PrevTrack => {
            if let Some((ep, trk)) = app.audio.prev_track() {
                app.io.resolve_playback(ep, trk, false, false);
            }
            app.sync_os_playback();
            true
        }
        UiAction::NextTrack => {
            if let Some((ep, trk)) = app.audio.next_track() {
                app.io.resolve_playback(ep, trk, false, false);
            }
            app.sync_os_playback();
            true
        }
        UiAction::ToggleShuffle => {
            app.audio.toggle_shuffle();
            true
        }
        UiAction::CycleRepeat => {
            app.audio.cycle_repeat();
            true
        }
        UiAction::ToggleMute => {
            app.audio.toggle_mute();
            app.persist_settings();
            true
        }
        UiAction::ToggleDock(tab) => {
            app.last_full_layout_valid = false;
            if app.right_dock_open && app.right_dock_tab == tab {
                app.right_dock_open = false;
            } else {
                if app.right_dock_tab != tab {
                    ctx.scrolls.reset(ids::DOCK_SCROLL);
                }
                app.dock_synced_lyric_idx = None;
                app.right_dock_tab = tab;
                app.right_dock_open = true;
            }
            true
        }
        UiAction::SelectDockTab(tab) => {
            if app.right_dock_tab != tab {
                ctx.scrolls.reset(ids::DOCK_SCROLL);
                ctx.scrolls.reset(ids::SANCTUARY_SCROLL);
            }
            app.dock_synced_lyric_idx = None;
            app.right_dock_tab = tab;
            if !app.expanded_player {
                app.right_dock_open = true;
            }
            true
        }
        UiAction::CloseDock => {
            app.right_dock_open = false;
            app.last_full_layout_valid = false;
            true
        }
        UiAction::ToggleExpandedPlayer => {
            if app.audio.current_track().is_some() || app.expanded_player || app.transitions.sanctuary_visible() {
                if app.transitions.sanctuary.target() > 0.5 {
                    app.transitions.close_sanctuary();
                } else {
                    app.expanded_player = true;
                    app.together_popover_open = false;
                    app.transitions.set_together_open(false);
                    app.overlay = OverlayState::None;
                    app.transitions.open_sanctuary();
                    ctx.scrolls.reset(ids::SANCTUARY_SCROLL);
                }
                true
            } else {
                false
            }
        }
        UiAction::CloseExpandedPlayer => {
            app.transitions.close_sanctuary();
            true
        }
        UiAction::SelectQueueIndex(idx) => {
            if let Some((ep, trk)) = app.audio.select_queue_index(idx) {
                app.io.resolve_playback(ep, trk, false, false);
                app.sync_os_playback();
            }
            true
        }
        UiAction::ClearQueue => {
            app.audio.clear_queue();
            true
        }
        UiAction::SeekToSecs(secs) => {
            app.audio.seek_seconds(secs);
            app.sync_os_playback();
            true
        }
        UiAction::OpenTrackMenu { track, anchor } => {
            app.together_popover_open = false;
            app.transitions.set_together_open(false);
            app.overlay = OverlayState::TrackMenu { track, anchor };
            app.transitions.trigger_overlay();
            true
        }
        UiAction::ToggleOfflineTrack(track) => {
            app.overlay = OverlayState::None;
            if app.offline_ids.contains(&track.id) {
                app.io.remove_offline_track(&track.id);
                let msg = app.strings().toast_download_removed;
                app.show_toast(msg);
            } else if !app.downloading_ids.contains(&track.id) {
                app.downloading_ids.insert(track.id.clone());
                let msg = app.strings().toast_download_started;
                app.show_toast(msg);
                app.io.download_track(track);
            }
            true
        }
        UiAction::OpenPlaylistPicker(track) => {
            let tid = track.id.clone();
            app.picker_new_input.clear();
            app.overlay = OverlayState::PlaylistPicker {
                track,
                choices: Vec::new(),
                loading: true,
                busy: false,
            };
            app.transitions.trigger_overlay();
            ctx.scrolls.reset(ids::PICKER_SCROLL);
            app.io.load_playlists_for(tid);
            true
        }
        UiAction::ToggleTrackInPlaylist { playlist_id, add } => {
            if let OverlayState::PlaylistPicker {
                ref track,
                ref mut choices,
                ..
            } = app.overlay
            {
                let vid = track.id.clone();
                if let Some(ch) = choices.iter_mut().find(|c| c.id == playlist_id) {
                    ch.contains = add;
                }
                app.io.playlist_edit(playlist_id, vid, add);
            }
            true
        }
        UiAction::CreatePlaylistAndAdd => {
            let title = app.picker_new_input.value.trim().to_owned();
            if title.is_empty() {
                return false;
            }
            if let OverlayState::PlaylistPicker {
                ref track,
                ref mut busy,
                ..
            } = app.overlay
            {
                if *busy {
                    return false;
                }
                *busy = true;
                let vid = track.id.clone();
                app.picker_new_input.clear();
                app.io
                    .playlist_create(title, None, "PRIVATE".into(), Some(vid));
            }
            true
        }
        UiAction::OpenCreatePlaylist => {
            app.modal_title_input.clear();
            app.modal_desc_input.clear();
            app.modal_privacy = "PRIVATE";
            app.modal_cover_edit = ModalCoverEdit::Unchanged;
            app.overlay = OverlayState::CreatePlaylist { busy: false };
            app.transitions.trigger_overlay();
            host.focus_text_input(ids::MODAL_TITLE_INPUT);
            true
        }
        UiAction::OpenEditPlaylist {
            id,
            title,
            description,
            cover_url,
            hue,
        } => {
            app.modal_title_input.set_value(title.clone());
            app.modal_desc_input.set_value(description);
            app.modal_cover_edit = ModalCoverEdit::Unchanged;
            app.overlay = OverlayState::EditPlaylist {
                id,
                title,
                cover_url,
                hue,
                busy: false,
            };
            app.transitions.trigger_overlay();
            host.focus_text_input(ids::MODAL_TITLE_INPUT);
            true
        }
        UiAction::PickPlaylistCover => {
            app.io.pick_playlist_cover();
            false
        }
        UiAction::ResetPlaylistCover => {
            app.modal_cover_edit = ModalCoverEdit::Remove;
            true
        }
        UiAction::OpenDeletePlaylist { id, title } => {
            app.overlay = OverlayState::DeletePlaylist {
                id,
                title,
                busy: false,
            };
            app.transitions.trigger_overlay();
            true
        }
        UiAction::SetPlaylistPrivacy(p) => {
            app.modal_privacy = p;
            true
        }
        UiAction::SubmitPlaylistModal => {
            let title = app.modal_title_input.value.trim().to_owned();
            if title.is_empty() {
                return false;
            }
            let desc = app.modal_desc_input.value.trim().to_owned();
            match app.overlay {
                OverlayState::CreatePlaylist { ref mut busy } => {
                    if *busy {
                        return false;
                    }
                    *busy = true;
                    let priv_str = app.modal_privacy.to_owned();
                    let desc_opt = (!desc.is_empty()).then_some(desc);
                    app.io.playlist_create(title, desc_opt, priv_str, None);
                }
                OverlayState::EditPlaylist {
                    ref id,
                    ref mut busy,
                    ..
                } => {
                    if *busy {
                        return false;
                    }
                    *busy = true;
                    let pid = id.clone();
                    let cover_update = match &app.modal_cover_edit {
                        ModalCoverEdit::Unchanged => None,
                        ModalCoverEdit::Replace { data_uri, .. } => Some(Some(data_uri.clone())),
                        ModalCoverEdit::Remove => Some(None),
                    };
                    app.io
                        .playlist_update_with_cover(pid, title, desc, cover_update);
                }
                _ => {}
            }
            true
        }
        UiAction::ConfirmDeletePlaylist => {
            if let OverlayState::DeletePlaylist {
                ref id,
                ref mut busy,
                ..
            } = app.overlay
            {
                if *busy {
                    return false;
                }
                *busy = true;
                let pid = id.clone();
                app.io.playlist_delete(pid);
            }
            true
        }
        other => execute_settings_action(app, other, ctx),
    }
}
