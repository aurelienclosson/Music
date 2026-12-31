//! Event handling & `mizu::platform::Application` implementation for `SeaowMusic`.
//!
//! Features:
//! - Smooth `dt`-independent exponential inertial scroll (`ScrollRegistry::scroll_by_smooth`)
//! - Strict `PixelWave`-only DXGI `Present1` dirty-rect fast path (zero full layout/redraw)
//! - Native Win32 `HWND` binding for SMTC + MPRIS2 command draining + `wakeup.signal` + tray polling
//! - Live debounced search, keyboard shortcuts (`Ctrl+K`, `Ctrl+Shift+M`, `Ctrl+,`, `Space`, `Esc`)
//! - Right-click contextual track menu + `HeapCompact` trigger after heavy peaks.

use std::time::{Duration, Instant};

use mizu::geometry::{Point, Rect};
use mizu::layout::{HitKind, PointerCursor, WidgetId};
use mizu::platform::{
    AppContext, Application, Key, MouseButton, PlatformEvent, WakeupHandle, WindowCommand,
};
use mizu::scene::SceneBuilder;
use mizu::widgets::text_input::{TextInputAction, TextInputState};

use crate::events_actions::execute_action;
use crate::events_drag::{apply_drag_at_x, poll_os_and_background};
use crate::ids::{self, ActionMap, UiAction};
use crate::model::{
    active_lyric_state, OverlayState, PlayerTab, Route, SettingsSection, WindowMode,
};
use crate::state::{ActiveDrag, MusicApp};
use crate::state_anim::{ModalCoverEdit, PlaylistDragState};
use crate::views::render_root;

/// Wraps [`MusicApp`] alongside its per-frame [`ActionMap`] to implement [`Application`].
pub struct SeaowDesktopApp {
    pub app: MusicApp,
    pub(crate) actions: ActionMap,
}

impl SeaowDesktopApp {
    pub fn new(app: MusicApp) -> Self {
        Self {
            app,
            actions: ActionMap::default(),
        }
    }

    fn clear_all_text_focus(&mut self) {
        self.app.search_input.focused = false;
        self.app.together_join_input.focused = false;
        self.app.picker_new_input.focused = false;
        self.app.modal_title_input.focused = false;
        self.app.modal_desc_input.focused = false;
        self.app.lastfm_user_input.focused = false;
        self.app.lastfm_pass_input.focused = false;
    }

    pub(crate) fn focus_text_input(&mut self, id: WidgetId) {
        self.clear_all_text_focus();
        if id == ids::TOPBAR_SEARCH {
            self.app.search_input.focused = true;
        } else if id == ids::LT_JOIN_INPUT {
            self.app.together_join_input.focused = true;
        } else if id == ids::PICKER_NEW_INPUT {
            self.app.picker_new_input.focused = true;
        } else if id == ids::MODAL_TITLE_INPUT {
            self.app.modal_title_input.focused = true;
        } else if id == ids::MODAL_DESC_INPUT {
            self.app.modal_desc_input.focused = true;
        } else if id == ids::SET_LASTFM_USER {
            self.app.lastfm_user_input.focused = true;
        } else if id == ids::SET_LASTFM_PASS {
            self.app.lastfm_pass_input.focused = true;
        }
    }

    fn focused_input_mut(&mut self) -> Option<(WidgetId, &mut TextInputState)> {
        if self.app.search_input.focused {
            Some((ids::TOPBAR_SEARCH, &mut self.app.search_input))
        } else if self.app.together_join_input.focused {
            Some((ids::LT_JOIN_INPUT, &mut self.app.together_join_input))
        } else if self.app.picker_new_input.focused {
            Some((ids::PICKER_NEW_INPUT, &mut self.app.picker_new_input))
        } else if self.app.modal_title_input.focused {
            Some((ids::MODAL_TITLE_INPUT, &mut self.app.modal_title_input))
        } else if self.app.modal_desc_input.focused {
            Some((ids::MODAL_DESC_INPUT, &mut self.app.modal_desc_input))
        } else if self.app.lastfm_user_input.focused {
            Some((ids::SET_LASTFM_USER, &mut self.app.lastfm_user_input))
        } else if self.app.lastfm_pass_input.focused {
            Some((ids::SET_LASTFM_PASS, &mut self.app.lastfm_pass_input))
        } else {
            None
        }
    }

    fn apply_drag_at_x(&mut self, drag: ActiveDrag, x: f32, ctx: &AppContext<'_>) -> bool {
        apply_drag_at_x(&mut self.app, drag, x, ctx)
    }

    fn poll_os_and_background(&mut self, ctx: &mut AppContext<'_>, force_os_poll: bool) -> bool {
        poll_os_and_background(&mut self.app, ctx, force_os_poll)
    }

    fn handle_pointer_down(
        &mut self,
        pos: Point,
        button: MouseButton,
        click_count: u8,
        ctx: &mut AppContext<'_>,
    ) -> bool {
        self.app.last_pointer = pos;
        let hit = ctx.hits.hit_test(pos);

        if button == MouseButton::Right {
            if let Some(region) = hit {
                if let Some(UiAction::PlayTrackList { tracks, index, .. }) =
                    self.actions.get(region.id).cloned()
                {
                    if let Some(trk) = tracks.get(index).cloned() {
                        self.app.overlay = OverlayState::TrackMenu {
                            track: trk,
                            anchor: pos,
                        };
                        self.app.transitions.trigger_overlay();
                        self.app.mark_full_redraw();
                        return true;
                    }
                }
            }
            return false;
        }

        if button != MouseButton::Left {
            return false;
        }

        let Some(region) = hit else {
            self.clear_all_text_focus();
            if self.app.together_popover_open {
                self.app.together_popover_open = false;
                return true;
            }
            return false;
        };

        if region.kind == HitKind::WindowDrag {
            self.clear_all_text_focus();
            if click_count >= 2 && self.app.window_mode == WindowMode::Standard {
                ctx.emit(WindowCommand::ToggleMaximize);
            } else {
                ctx.emit(WindowCommand::StartDrag);
            }
            return false;
        }

        if region.id == ids::SIDEBAR_RESIZE {
            self.clear_all_text_focus();
            if click_count >= 2 {
                return execute_action(self, UiAction::ToggleSidebar, ctx);
            }
            self.app.active_drag = Some(ActiveDrag::SidebarResize);
            return true;
        }

        if region.id == ids::PLAYER_SCRUBBER
            || region.id == ids::SANCTUARY_SCRUBBER
            || region.id == ids::MINI_SCRUBBER
        {
            self.clear_all_text_focus();
            self.app.active_drag = Some(ActiveDrag::Scrubber);
            return self.apply_drag_at_x(ActiveDrag::Scrubber, pos.x, ctx);
        }
        if region.id == ids::PLAYER_VOLUME || region.id == ids::SANCTUARY_VOLUME {
            self.clear_all_text_focus();
            self.app.active_drag = Some(ActiveDrag::Volume);
            return self.apply_drag_at_x(ActiveDrag::Volume, pos.x, ctx);
        }
        if region.id == ids::SET_CROSSFADE {
            self.clear_all_text_focus();
            self.app.active_drag = Some(ActiveDrag::Crossfade);
            return self.apply_drag_at_x(ActiveDrag::Crossfade, pos.x, ctx);
        }
        for band in 0..10 {
            if region.id == ids::eq_band_slider(band) {
                self.clear_all_text_focus();
                self.app.active_drag = Some(ActiveDrag::EqBand(band));
                return self.apply_drag_at_x(ActiveDrag::EqBand(band), pos.x, ctx);
            }
        }

        if region.id != ids::TOPBAR_SEARCH
            && region.id != ids::LT_JOIN_INPUT
            && region.id != ids::PICKER_NEW_INPUT
            && region.id != ids::MODAL_TITLE_INPUT
            && region.id != ids::MODAL_DESC_INPUT
            && region.id != ids::SET_LASTFM_USER
            && region.id != ids::SET_LASTFM_PASS
        {
            self.clear_all_text_focus();
        }

        self.app.pressed = Some(region.id);
        if let Some(action) = self.actions.get(region.id).cloned() {
            if let UiAction::SelectSidebarPlaylist { index, id, kind } = action {
                let list_top = self.app.last_sidebar_list_rect.map_or(0.0, |r| r.y);
                let scroll_y = ctx.scrolls.get(ids::SIDEBAR_PLAYLIST_SCROLL).y;
                let row_y = list_top + index as f32 * 48.0 - scroll_y;
                let grab_off = (pos.y - row_y).clamp(0.0, 44.0);
                self.app.playlist_drag =
                    Some(PlaylistDragState::new(index, id, kind, pos.y, grab_off));
                return true;
            }
            return execute_action(self, action, ctx);
        }
        false
    }
}

impl Application for SeaowDesktopApp {
    fn on_init(&mut self, wakeup: WakeupHandle) {
        self.app.bind_wakeup_and_bootstrap(wakeup);
    }

    fn on_native_window_handle(&mut self, handle: u64) {
        self.app.os.bind_native_window(handle as isize);
    }

    fn dirty_rect_hint(&self) -> Option<Rect> {
        if self.app.dirty_player_bar_only {
            self.app
                .player_bar_dirty_rect()
                .filter(|r| self.app.can_partial_render_player_bar(*r))
        } else {
            None
        }
    }

    fn on_event(&mut self, event: PlatformEvent, ctx: &mut AppContext<'_>) -> bool {
        let mut dirty = self.app.drain_async_events(ctx.images);
        let force_os_poll = matches!(event, PlatformEvent::Wakeup);
        if self.poll_os_and_background(ctx, force_os_poll) {
            dirty = true;
        }

        match event {
            PlatformEvent::PointerMoved { pos } => {
                self.app.last_pointer = pos;
                if self.app.playlist_drag.is_some() {
                    let list_top = self.app.last_sidebar_list_rect.map_or(0.0, |r| r.y);
                    let scroll_y = ctx.scrolls.get(ids::SIDEBAR_PLAYLIST_SCROLL).y;
                    let total = self.app.playlists.len();
                    let (changed, is_active) = {
                        let pl_drag = self.app.playlist_drag.as_mut().unwrap();
                        let ch = pl_drag.update(pos.y, list_top, scroll_y, 48.0, total);
                        (ch, pl_drag.active)
                    };
                    if changed {
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                    if is_active {
                        ctx.emit(WindowCommand::SetCursor(PointerCursor::Grabbing));
                    }
                    return dirty;
                }
                if let Some(drag) = self.app.active_drag {
                    if self.apply_drag_at_x(drag, pos.x, ctx) {
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                    return dirty;
                }
                let hit = ctx.hits.hit_test(pos);
                let next_hover = hit.map(|h| h.id);
                let next_cursor = hit.map_or(PointerCursor::Default, |h| h.cursor);
                ctx.emit(WindowCommand::SetCursor(next_cursor));
                if next_hover != self.app.hovered {
                    self.app.hovered = next_hover;
                    self.app.mark_full_redraw();
                    dirty = true;
                }
            }
            PlatformEvent::PointerLeft => {
                if self.app.hovered.take().is_some() {
                    self.app.mark_full_redraw();
                    dirty = true;
                }
                ctx.emit(WindowCommand::SetCursor(PointerCursor::Default));
            }
            PlatformEvent::PointerDown {
                pos,
                button,
                click_count,
            } => {
                if self.handle_pointer_down(pos, button, click_count, ctx) {
                    self.app.mark_full_redraw();
                    dirty = true;
                }
            }
            PlatformEvent::PointerUp { button, .. } => {
                if button == MouseButton::Left {
                    if let Some(pl_drag) = self.app.playlist_drag.take() {
                        if pl_drag.active {
                            self.app.reorder_playlist(pl_drag.from_index, pl_drag.target_slot);
                        } else {
                            self.focus_text_input(WidgetId(0));
                            ctx.scrolls.reset(ids::MAIN_SCROLL);
                            self.app.navigate(
                                Route::Collection {
                                    id: pl_drag.id,
                                    kind: pl_drag.kind,
                                },
                                true,
                            );
                        }
                        ctx.emit(WindowCommand::SetCursor(PointerCursor::Default));
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                    if let Some(drag) = self.app.active_drag.take() {
                        match drag {
                            ActiveDrag::Scrubber => {
                                self.app.audio.commit_seek();
                                self.app.sync_os_playback();
                            }
                            ActiveDrag::Volume | ActiveDrag::SidebarResize => {
                                self.app.persist_settings();
                            }
                            ActiveDrag::Crossfade | ActiveDrag::EqBand(_) => {}
                        }
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                    if self.app.pressed.take().is_some() {
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                }
            }
            PlatformEvent::MouseWheel {
                pos,
                delta_x,
                delta_y,
                modifiers,
            } => {
                let want_horiz = modifiers.shift || delta_x.abs() > delta_y.abs();
                if want_horiz {
                    let step = if delta_x.abs() > 0.1 { delta_x } else { delta_y };
                    if let Some(target) = ctx.hits.hit_test_scroll(pos, true) {
                        if ctx.scrolls.scroll_by_smooth(target.id, step, 0.0) {
                            self.app.mark_full_redraw();
                            dirty = true;
                        }
                    }
                } else if let Some(target) = ctx.hits.hit_test_scroll(pos, false) {
                    if ctx.scrolls.scroll_by_smooth(target.id, 0.0, delta_y) {
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                }
            }
            PlatformEvent::KeyDown { key, modifiers } => {
                // Global shortcuts.
                if modifiers.ctrl && !modifiers.alt {
                    if matches!(key, Key::Char('k')) {
                        if self.app.window_mode == WindowMode::Standard {
                            self.app.expanded_player = false;
                            self.app.overlay = OverlayState::None;
                            self.focus_text_input(ids::TOPBAR_SEARCH);
                            self.app.mark_full_redraw();
                            return true;
                        }
                    } else if modifiers.shift && matches!(key, Key::Char('m')) {
                        return execute_action(self, UiAction::ToggleMiniPlayer, ctx);
                    } else if matches!(key, Key::Char(',')) {
                        return execute_action(
                            self,
                            UiAction::OpenSettings(SettingsSection::Appearance),
                            ctx,
                        );
                    }
                }

                if matches!(key, Key::Escape) {
                    if !matches!(self.app.overlay, OverlayState::None) {
                        self.app.overlay = OverlayState::None;
                        self.app.modal_cover_edit = ModalCoverEdit::Unchanged;
                        self.clear_all_text_focus();
                        self.app.schedule_memory_trim(2);
                        self.app.mark_full_redraw();
                        return true;
                    }
                    if self.app.together_popover_open {
                        self.app.together_popover_open = false;
                        self.app.transitions.set_together_open(false);
                        self.clear_all_text_focus();
                        self.app.mark_full_redraw();
                        return true;
                    }
                    if self.app.expanded_player || self.app.transitions.sanctuary_visible() {
                        self.app.transitions.close_sanctuary();
                        self.app.mark_full_redraw();
                        return true;
                    }
                }

                // Active text input dispatch.
                if let Some((fid, input)) = self.focused_input_mut() {
                    let act = input.handle_key(key, modifiers, ctx.clipboard_text.as_deref());
                    match act {
                        TextInputAction::Submitted => {
                            if fid == ids::TOPBAR_SEARCH {
                                let q = self.app.search_input.value.trim().to_owned();
                                self.app.pending_search_query = None;
                                if !q.is_empty() {
                                    self.app.navigate(Route::Search(q), true);
                                }
                            } else if fid == ids::LT_JOIN_INPUT {
                                return execute_action(self, UiAction::JoinTogetherSession, ctx);
                            } else if fid == ids::PICKER_NEW_INPUT {
                                return execute_action(self, UiAction::CreatePlaylistAndAdd, ctx);
                            } else if fid == ids::MODAL_TITLE_INPUT || fid == ids::MODAL_DESC_INPUT
                            {
                                return execute_action(self, UiAction::SubmitPlaylistModal, ctx);
                            } else if fid == ids::SET_LASTFM_USER || fid == ids::SET_LASTFM_PASS {
                                return execute_action(self, UiAction::SubmitLastfmLogin, ctx);
                            }
                            self.app.mark_full_redraw();
                            dirty = true;
                        }
                        TextInputAction::Changed | TextInputAction::Cleared => {
                            if fid == ids::TOPBAR_SEARCH {
                                let q = self.app.search_input.value.trim().to_owned();
                                if q.len() >= 2 {
                                    self.app.pending_search_query =
                                        Some((q, Instant::now() + Duration::from_millis(280)));
                                } else {
                                    self.app.pending_search_query = None;
                                }
                            }
                            self.app.mark_full_redraw();
                            dirty = true;
                        }
                        TextInputAction::None => {}
                    }
                    return dirty;
                }

                if matches!(key, Key::Space) {
                    if let Some((ep, trk)) = self.app.audio.toggle_play_pause() {
                        self.app.io.resolve_playback(ep, trk, false, false);
                    }
                    self.app.sync_os_playback();
                    self.app.mark_full_redraw();
                    dirty = true;
                }
            }
            PlatformEvent::TextInput(text) => {
                if let Some((fid, input)) = self.focused_input_mut() {
                    if input.insert_text(&text) != TextInputAction::None {
                        if fid == ids::TOPBAR_SEARCH {
                            let q = self.app.search_input.value.trim().to_owned();
                            if q.len() >= 2 {
                                self.app.pending_search_query =
                                    Some((q, Instant::now() + Duration::from_millis(280)));
                            }
                        }
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                }
            }
            PlatformEvent::AnimationFrame { dt_secs } => {
                let is_dragging = self.app.active_drag == Some(ActiveDrag::Scrubber);
                let prev_sec = self.app.audio.position_secs.floor() as u64;
                let status = self.app.audio.poll_tick(dt_secs, is_dragging);

                if let Some(scrobble_trk) = status.scrobble_ready {
                    if self.app.settings.lastfm_scrobbling && self.app.lastfm.connected {
                        self.app.io.lastfm_scrobble(&scrobble_trk);
                    }
                }
                if let Some((ep, next_trk)) = self.app.audio.check_crossfade_trigger() {
                    self.app.io.resolve_playback(ep, next_trk, false, true);
                    self.app.sync_os_playback();
                    self.app.mark_full_redraw();
                    dirty = true;
                }
                if status.ended {
                    if let Some((ep, trk)) = self.app.audio.on_track_ended() {
                        self.app.io.resolve_playback(ep, trk, false, false);
                    }
                    self.app.sync_os_playback();
                    self.app.mark_full_redraw();
                    dirty = true;
                } else if status.failed {
                    if let Some((ep, trk)) = self.app.audio.prepare_mid_track_retry() {
                        self.app.io.resolve_playback(ep, trk, true, false);
                    } else {
                        self.app.audio.playing = false;
                        self.app.set_user_error(
                            "playback",
                            "stream interrupted after retry",
                            self.app.strings().err_playback_unavailable,
                        );
                        self.app.sync_os_playback();
                    }
                    self.app.mark_full_redraw();
                    dirty = true;
                }

                // Sync OS timeline once per second while playing.
                let now_sec = self.app.audio.position_secs.floor() as u64;
                if self.app.audio.playing && now_sec != prev_sec {
                    self.app.sync_os_playback();
                }

                // Step smooth UI transitions, iPhone playlist drag elevation + edge auto-scroll,
                // synced lyrics scroll, and Sanctuary 28 s living drift.
                let (trans_moved, sanc_just_closed) = self.app.transitions.step(dt_secs);
                let mut drag_moved = false;
                if let Some(ref mut pl_drag) = self.app.playlist_drag {
                    if pl_drag.step(dt_secs) {
                        drag_moved = true;
                    }
                    if pl_drag.active {
                        if let Some(lr) = self.app.last_sidebar_list_rect {
                            let edge = 34.0;
                            let mut auto_dy = 0.0f32;
                            if pl_drag.current_y < lr.y + edge {
                                let ratio = ((lr.y + edge - pl_drag.current_y) / edge).clamp(0.0, 1.0);
                                auto_dy = -260.0 * dt_secs * ratio;
                            } else if pl_drag.current_y > lr.bottom() - edge {
                                let ratio = ((pl_drag.current_y - (lr.bottom() - edge)) / edge).clamp(0.0, 1.0);
                                auto_dy = 260.0 * dt_secs * ratio;
                            }
                            if auto_dy.abs() > 0.05
                                && ctx.scrolls.scroll_by(ids::SIDEBAR_PLAYLIST_SCROLL, 0.0, auto_dy)
                            {
                                let sy = ctx.scrolls.get(ids::SIDEBAR_PLAYLIST_SCROLL).y;
                                let total = self.app.playlists.len();
                                let cur_y = pl_drag.current_y;
                                pl_drag.update(cur_y, lr.y, sy, 48.0, total);
                                drag_moved = true;
                            }
                        }
                    }
                }
                if sanc_just_closed {
                    self.app.expanded_player = false;
                    self.app.last_full_layout_valid = false;
                    self.app.schedule_memory_trim(2);
                }
                if self.app.pending_compact_frames > 0 && !self.app.transitions.is_moving() {
                    self.app.pending_compact_frames -= 1;
                    if self.app.pending_compact_frames == 0 {
                        ctx.emit(WindowCommand::CompactHeap);
                    }
                }
                let lyrics_moved = self.app.lyrics_scroll_smooth.step(dt_secs);
                if self.app.transitions.sanctuary_visible() && self.app.audio.playing {
                    self.app.immersion_phase = (self.app.immersion_phase + dt_secs / 28.0) % 1.0;
                }

                // Keep Right Dock & Sanctuary synced lyrics advancing live even when unfocused.
                let (cur_lyric_idx, _) = active_lyric_state(
                    &self.app.audio.active_lyrics,
                    self.app.audio.position_secs,
                );
                let lyric_line_changed = cur_lyric_idx != self.app.last_active_lyric_idx;
                if lyric_line_changed {
                    self.app.last_active_lyric_idx = cur_lyric_idx;
                    if (self.app.right_dock_open && self.app.right_dock_tab == PlayerTab::Lyrics)
                        || self.app.transitions.sanctuary_visible()
                    {
                        self.app.mark_full_redraw();
                        dirty = true;
                    }
                }

                if trans_moved || drag_moved || sanc_just_closed {
                    self.app.mark_full_redraw();
                    dirty = true;
                }

                if self.app.audio.playing || lyrics_moved {
                    // When only the PlayerBar `PixelWave` (+ optional single stage playing-bars
                    // spectrum) animates, emit a bounded 1-or-2-rect DXGI `Present1` fast path!
                    if !dirty
                        && !trans_moved
                        && !lyrics_moved
                        && !ctx.scrolls.has_active_inertia()
                    {
                        if let Some(pr) = self
                            .app
                            .player_bar_dirty_rect()
                            .filter(|r| self.app.can_partial_render_player_bar(*r))
                        {
                            self.app.dirty_player_bar_only = true;
                            ctx.emit(WindowCommand::RequestRedrawRect(pr));
                            return false;
                        }
                    }
                    self.app.mark_full_redraw();
                    dirty = true;
                }
            }
            PlatformEvent::Resized { .. } => {
                self.app.last_full_layout_valid = false;
                self.app.schedule_memory_trim(2);
                self.app.mark_full_redraw();
                dirty = true;
            }
            PlatformEvent::FocusChanged(_) | PlatformEvent::Wakeup => {
                self.app.last_full_layout_valid = false;
                self.app.mark_full_redraw();
                dirty = true;
            }
            PlatformEvent::CloseRequested => {
                return execute_action(self, UiAction::WindowClose, ctx);
            }
        }
        dirty
    }

    fn wants_animation(&self) -> bool {
        self.app.audio.playing
            || self.app.transitions.is_moving()
            || self.app.playlist_drag.as_ref().is_some_and(|d| d.active)
            || self.app.pending_compact_frames > 0
            || self.app.lyrics_scroll_smooth.is_moving()
            || self.app.pending_search_query.is_some()
            || self.app.last_toast.is_some()
            || self.app.updater.checking
            || matches!(
                self.app.updater.stage.as_str(),
                "downloading" | "verifying" | "installing"
            )
            || self.app.hidden_in_tray
    }

    fn render(&mut self, ctx: &mut AppContext<'_>, scene: &mut SceneBuilder) {
        render_root(&mut self.app, ctx, scene, &mut self.actions);
        self.app.dirty_player_bar_only = false;
    }

    fn on_exit(&mut self) {
        self.app.shutdown();
    }
}
