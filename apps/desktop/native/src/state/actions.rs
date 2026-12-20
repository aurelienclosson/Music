//! Playback clock tick, `TasteEngine` Smart Flow signal/queue orchestration, auth/Connect/WS
//! reducers, and resolved audio/video/lyrics/cover ingestion for `AppState`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use seaowcore::auth::AuthSnapshot;
use seaowcore::connect::{ConnectWsEvent, TogetherMessagePayload, TogetherWsEvent};
use seaowcore::runtime::ResolvedPlaybackSource;
use seaowcore::taste::{classify_listen_event, TasteSignal, TasteSignalKind};

use crate::catalog::{
    apply_offline_snapshot, current_listening_context, now_unix_secs, taste_candidate_to_track,
};
use crate::network::compute_initials;
use crate::state::player::{SanctuaryMediaMode, TrackItem};
use crate::state::{AppState, Message};

/// Result of advancing the playback clock inside `AnimationTick`.
#[derive(Debug, Default)]
pub struct TickSideEffects {
    pub auto_advanced_track: Option<TrackItem>,
    pub playback_error_track_id: Option<String>,
    pub fire_watch_history_ping: Option<String>,
    pub fire_lastfm_scrobble: Option<(TrackItem, u64)>,
}

impl AppState {
    /// Syncs an updated [`AuthSnapshot`] into UI state and computes real `full_name` initials.
    pub fn sync_auth_snapshot(&mut self, snapshot: AuthSnapshot) {
        self.account_initials = compute_initials(&snapshot.full_name);
        self.auth = snapshot;
    }

    /// Refreshes the local `"Pour toi maintenant"` shelf from `SeaowRuntime::taste_for_you_now`.
    pub fn refresh_for_you_now(&mut self) {
        let candidates = self
            .runtime
            .taste_for_you_now(12, current_listening_context());
        self.library.for_you_now = candidates.iter().map(taste_candidate_to_track).collect();
        for t in self.library.for_you_now.clone() {
            self.library.index_track(t);
        }
    }

    /// Refreshes `.seao` v2 offline tracks and collections from `SeaowRuntime::offline_snapshot()`.
    pub fn refresh_offline_state(&mut self) {
        let snap = self.runtime.offline_snapshot();
        apply_offline_snapshot(&mut self.library, &snap);
    }

    /// Records an implicit listening signal into `SeaowRuntime::taste_record_signal` with the
    /// user's current local wall-clock hour (`0..=23`) and refreshes `"Pour toi maintenant"`.
    pub fn record_taste_signal(
        &mut self,
        kind: TasteSignalKind,
        track: &TrackItem,
        listened_secs: Option<u32>,
    ) {
        if track.id.trim().is_empty() {
            return;
        }
        let signal = TasteSignal {
            kind,
            track: track.to_taste_candidate(),
            context: current_listening_context(),
            listened_secs,
            timestamp_secs: Some(now_unix_secs()),
        };
        let _ = self.runtime.taste_record_signal(signal);
        self.refresh_for_you_now();
    }

    /// Classifies listening duration on the active track and records `Completed` / `FastSkip` /
    /// `LateSkip` into `TasteEngine`, maintaining `consecutive_fast_skips` for Session Pivot.
    pub fn record_track_transition_signal(&mut self, completed_naturally: bool) {
        let Some(track) = self.player.current_track().cloned() else {
            return;
        };
        let listened = self.player.accumulated_listen_secs.round().max(0.0) as u32;
        if !completed_naturally && listened == 0 {
            return;
        }
        if let Some(kind) =
            classify_listen_event(listened, track.duration_secs, completed_naturally)
        {
            match kind {
                TasteSignalKind::FastSkip => {
                    self.player.consecutive_fast_skips =
                        self.player.consecutive_fast_skips.saturating_add(1);
                }
                TasteSignalKind::Completed | TasteSignalKind::LateSkip => {
                    self.player.consecutive_fast_skips = 0;
                }
                _ => {}
            }
            self.record_taste_signal(kind, &track, Some(listened));
        }
    }

    /// Dynamically re-orders upcoming queue entries via `SeaowRuntime::taste_rank_queue` so Smart
    /// Flow shuffle and Anti-15-Skips Session Pivot steer immediately away from skipped clusters.
    pub fn smart_rerank_upcoming_queue(&mut self) {
        let start = self.player.current_index.saturating_add(1);
        if start >= self.player.queue.len() {
            return;
        }
        let candidates: Vec<_> = self.player.queue[start..]
            .iter()
            .map(TrackItem::to_taste_candidate)
            .collect();
        if candidates.len() <= 1 {
            return;
        }
        let current_id = self.player.current_track().map(|t| t.id.clone());
        let recent = self.player.recent_ids_vec();
        let ranked = self.runtime.taste_rank_queue(
            &candidates,
            current_id.as_deref(),
            &recent,
            current_listening_context(),
        );
        let ranked_ids: Vec<String> = ranked.into_iter().map(|c| c.id).collect();
        self.player.reorder_upcoming_by_ids(&ranked_ids);
    }

    /// Advances playback time, drains `libmpv` events, and reports any async side effects required.
    pub fn tick_playback(&mut self, now: std::time::Instant) -> TickSideEffects {
        self.drain_os_media_commands();
        self.drain_network_frames();

        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f64())
            .unwrap_or(1.0 / 120.0)
            .min(0.1);
        self.last_tick = Some(now);

        let mut effects = TickSideEffects::default();

        if self.player.playing {
            self.player.wave_phase =
                (self.player.wave_phase + (dt as f32) * 3.4) % std::f32::consts::TAU;
            let tick = self.audio_engine.tick(dt);
            self.player.position_secs = tick.position_secs;
            if let Some(dur) = tick.duration_secs {
                if let Some(cur) = self.player.current_track_mut() {
                    if cur.duration_secs == 0 && dur >= 1.0 {
                        cur.duration_secs = dur.round() as u32;
                    }
                }
            }
            if !self.player.loading_stream {
                self.player.accumulated_listen_secs += dt;
            }

            if !self.player.registered_ping_for_track && self.player.accumulated_listen_secs >= 8.0
            {
                if let Some(ping) = self.player.pending_ping_url.clone() {
                    self.player.registered_ping_for_track = true;
                    effects.fire_watch_history_ping = Some(ping);
                }
            }

            if self.settings.lastfm_scrobbling && !self.player.scrobbled_current_track {
                if let Some(cur) = self.player.current_track().cloned() {
                    let dur = f64::from(cur.duration_secs);
                    let threshold = (dur * 0.5).min(240.0);
                    if dur >= 30.0 && self.player.accumulated_listen_secs >= threshold {
                        self.player.scrobbled_current_track = true;
                        effects.fire_lastfm_scrobble = Some((cur, self.player.track_start_unix_secs));
                    }
                }
            }

            if tick.playback_error.is_some() {
                if let Some(cur) = self.player.current_track() {
                    effects.playback_error_track_id = Some(cur.id.clone());
                }
            } else if tick.ended {
                self.record_track_transition_signal(true);
                if self.player.shuffle {
                    self.smart_rerank_upcoming_queue();
                }
                if self.player.advance_next(true) {
                    self.prepare_active_track_playback();
                    effects.auto_advanced_track = self.player.current_track().cloned();
                } else {
                    self.sync_os_presence_and_media();
                }
            }
        } else if self.player.expanded_sanctuary {
            self.player.wave_phase =
                (self.player.wave_phase + (dt as f32) * 0.65) % std::f32::consts::TAU;
        }

        effects
    }

    /// Processes auth, Connect/WS, playback resolution, and delegates catalog/overlay updates.
    pub(crate) fn apply_domain_message(&mut self, message: Message) {
        match message {
            Message::StartGoogleSignIn => {
                if let Some(prev) = self.onboarding.google_auth_cancel.take() {
                    prev.store(true, Ordering::SeqCst);
                }
                let cancel = Arc::new(AtomicBool::new(false));
                self.onboarding.google_auth_cancel = Some(cancel);
                self.onboarding.google_auth_in_progress = true;
                self.onboarding.google_status = Some(self.tr().onboarding_google_busy.to_owned());
                self.onboarding.auth_error = None;
            }
            Message::CancelGoogleSignIn => {
                if let Some(flag) = self.onboarding.google_auth_cancel.take() {
                    flag.store(true, Ordering::SeqCst);
                }
                self.onboarding.google_auth_in_progress = false;
                self.onboarding.google_status = None;
            }
            Message::GoogleSignInFinished(res) => {
                self.onboarding.google_auth_in_progress = false;
                self.onboarding.google_auth_cancel = None;
                let tr = self.tr();
                match res {
                    Ok(_) => {
                        self.onboarding.auth_busy = true;
                        self.onboarding.google_status = Some(tr.auth_verifying.to_owned());
                        self.onboarding.auth_error = None;
                    }
                    Err(code) => {
                        self.onboarding.google_status = None;
                        if code == "CANCELLED" {
                            self.onboarding.auth_error = None;
                        } else if code == "NO_BROWSER_FOUND" {
                            self.onboarding.show_manual_import = true;
                            self.onboarding.show_switch_account_form = true;
                            self.onboarding.auth_error = Some(tr.auth_err_no_browser.to_owned());
                        } else if code == "WINDOW_CLOSED" {
                            self.onboarding.auth_error = Some(tr.auth_err_window_closed.to_owned());
                        } else if code == "TIMEOUT" {
                            self.onboarding.auth_error = Some(tr.auth_err_timeout.to_owned());
                        } else if let Some(detail) = code.strip_prefix("LAUNCH_FAILED:") {
                            self.onboarding.auth_error =
                                Some(format!("{}: {}", tr.auth_err_launch_failed, detail.trim()));
                        } else if let Some(detail) = code.strip_prefix("PROTOCOL:") {
                            self.onboarding.auth_error =
                                Some(format!("{}: {}", tr.auth_err_protocol, detail.trim()));
                        } else {
                            self.onboarding.auth_error = Some(code);
                        }
                    }
                }
            }
            Message::ToggleOnboardingPairing => {
                self.onboarding.show_pairing_panel = !self.onboarding.show_pairing_panel;
            }
            Message::ToggleOnboardingManualImport => {
                self.onboarding.show_manual_import = !self.onboarding.show_manual_import;
            }
            Message::AuthCookieInputChanged(val) => {
                self.onboarding.cookie_input = val;
                self.onboarding.auth_error = None;
            }
            Message::ToggleAuthCookieVisibility => {
                self.onboarding.cookie_visible = !self.onboarding.cookie_visible;
            }
            Message::AuthUserInputChanged(val) => {
                self.onboarding.authuser_input =
                    val.chars().filter(char::is_ascii_digit).take(2).collect();
            }
            Message::SubmitBrowserCookies => {
                self.onboarding.auth_busy = true;
                self.onboarding.auth_error = None;
            }
            Message::AuthCommitCompleted(res) => {
                self.onboarding.auth_busy = false;
                self.onboarding.google_status = None;
                match res {
                    Ok(snap) => {
                        self.onboarding.cookie_input.clear();
                        self.onboarding.cookie_visible = false;
                        self.onboarding.auth_error = None;
                        self.onboarding.show_switch_account_form = false;
                        self.onboarding.show_manual_import = false;
                        self.onboarding.show_pairing_panel = false;
                        self.sync_auth_snapshot(snap);
                        self.refresh_offline_state();
                        self.refresh_for_you_now();
                    }
                    Err(err) => self.onboarding.auth_error = Some(err),
                }
            }
            Message::AuthSessionRefreshed(Ok(snap)) => self.sync_auth_snapshot(snap),
            Message::ToggleSwitchAccountForm => {
                self.onboarding.show_switch_account_form =
                    !self.onboarding.show_switch_account_form;
                self.onboarding.auth_error = None;
            }
            Message::ConnectCreatePairCode => {
                self.onboarding.pair_busy = true;
                self.onboarding.pair_error = None;
            }
            Message::ConnectPairCreated(res) => {
                self.onboarding.pair_busy = false;
                match res {
                    Ok(created) => {
                        self.onboarding.active_pair_code = Some(created.code.clone());
                        self.onboarding.active_pair_qr_uri = Some(created.qr_uri.clone());
                        self.onboarding.pair_error = None;
                        if let Some(tok) = created.device_token {
                            let creds = seaowcore::connect::ConnectCredentials {
                                group_id: created.group_id,
                                device_id: created.device_id,
                                device_token: tok,
                                device_name: Some(self.network.local_device_name().to_owned()),
                            };
                            self.network.save_connect_credentials(creds, &self.banner);
                        }
                    }
                    Err(err) => self.onboarding.pair_error = Some(err),
                }
            }
            Message::ConnectPairCodeInputChanged(val) => {
                self.onboarding.pair_code_input = val.chars().take(64).collect();
                self.onboarding.pair_error = None;
            }
            Message::ConnectClaimPairCode => {
                self.onboarding.pair_busy = true;
                self.onboarding.pair_error = None;
            }
            Message::ConnectPairClaimed(res) => {
                self.onboarding.pair_busy = false;
                match res {
                    Ok(claimed) => {
                        let creds = claimed
                            .to_credentials(Some(self.network.local_device_name().to_owned()));
                        self.network.save_connect_credentials(creds, &self.banner);
                        self.onboarding.pair_code_input.clear();
                        self.onboarding.active_pair_code = None;
                        self.onboarding.active_pair_qr_uri = None;
                        self.onboarding.pair_error = None;
                    }
                    Err(err) => self.onboarding.pair_error = Some(err),
                }
            }
            Message::ConnectDevicesSynced(Ok(resp)) => {
                let frame = seaowcore::connect::ConnectServerFrame::DevicesUpdated {
                    active_device_id: resp.active_device_id,
                    devices: resp.devices,
                    server_time: resp.server_time,
                };
                let _ = self.apply_connect_frame(frame);
            }
            Message::ConnectWsEventReceived(ev) => match ev {
                ConnectWsEvent::Connected => {
                    self.network.connect_ws_connected = true;
                    let _ = self.network.record_local_player_state(&self.player, false);
                }
                ConnectWsEvent::Frame(frame) => {
                    let _ = self.apply_connect_frame(frame);
                }
                ConnectWsEvent::Disconnected { .. } => self.network.connect_ws_connected = false,
                ConnectWsEvent::AuthRejected { .. } => self.network.clear_connect_credentials(),
            },
            Message::TogetherWsEventReceived(ev) => match ev {
                TogetherWsEvent::Connected => self.listen_together.ws_connected = true,
                TogetherWsEvent::Message(msg) => match msg.payload {
                    TogetherMessagePayload::Hello { .. } | TogetherMessagePayload::Here { .. } => {
                        self.listen_together.peers_connected =
                            self.listen_together.peers_connected.saturating_add(1).max(2);
                    }
                    TogetherMessagePayload::Bye => {
                        self.listen_together.peers_connected =
                            self.listen_together.peers_connected.saturating_sub(1).max(1);
                    }
                    TogetherMessagePayload::Transport { playing, position } => {
                        self.player.playing = playing;
                        self.player.position_secs = position.max(0.0);
                        self.audio_engine.seek(self.player.position_secs);
                        self.audio_engine.set_playing(playing);
                    }
                    TogetherMessagePayload::Seek { position } => {
                        self.player.position_secs = position.max(0.0);
                        self.audio_engine.seek(self.player.position_secs);
                    }
                    _ => {}
                },
                TogetherWsEvent::Disconnected { .. } => self.listen_together.ws_connected = false,
                TogetherWsEvent::RoomUnavailable { .. } => {
                    let _ = self.network.leave_listen_together_room();
                    self.listen_together.room_code = None;
                    self.listen_together.peers_connected = 0;
                    self.listen_together.ws_connected = false;
                }
                TogetherWsEvent::RejectedFrame(_) => {}
            },
            Message::AudioResolved {
                epoch,
                track_id,
                result,
                ..
            } => {
                if epoch != self.player.playback_request_epoch {
                    return;
                }
                self.player.loading_stream = false;
                match result {
                    Ok(source) => {
                        self.library.last_error = None;
                        if let ResolvedPlaybackSource::Stream { ref ping_url, .. } = source {
                            self.player.pending_ping_url = ping_url.clone();
                        }
                        let dur = self
                            .player
                            .current_track()
                            .map(|t| f64::from(t.duration_secs))
                            .unwrap_or(180.0);
                        if let Err(err) = self.audio_engine.load_resolved_source(&source, dur) {
                            log::warn!("libmpv load failed for {track_id}: {err}");
                        } else {
                            self.audio_engine.set_playing(self.player.playing);
                        }
                    }
                    Err(err) => {
                        self.player.playing = false;
                        self.audio_engine.set_playing(false);
                        self.library.last_error = Some(err);
                    }
                }
            }
            Message::VideoResolved {
                epoch,
                result: Ok(video_url),
                ..
            } => {
                if epoch == self.player.playback_request_epoch
                    && self.player.media_mode == SanctuaryMediaMode::VideoClip
                {
                    let dur = self
                        .player
                        .current_track()
                        .map(|t| f64::from(t.duration_secs))
                        .unwrap_or(180.0);
                    self.audio_engine.load_track(Some(&video_url), dur);
                    self.audio_engine.set_playing(self.player.playing);
                }
            }
            Message::LyricsResolved { track_id, result } => {
                if let Ok(lyrics) = result {
                    for trk in &mut self.player.queue {
                        if trk.id == track_id {
                            trk.lyrics = lyrics.clone();
                            trk.lyrics_loaded = true;
                        }
                    }
                    if let Some(trk) = self.library.track_index.get_mut(&track_id) {
                        trk.lyrics = lyrics;
                        trk.lyrics_loaded = true;
                    }
                }
            }
            Message::CoverDecoded { url, result } => match result {
                Ok(decoded) => self.artwork.insert_decoded(url, decoded),
                Err(_) => self.artwork.mark_failed(&url),
            },
            Message::AnimationTick(now) => {
                let _ = self.tick_playback(now);
            }
            other => self.apply_catalog_and_overlay_message(other),
        }
    }
}
