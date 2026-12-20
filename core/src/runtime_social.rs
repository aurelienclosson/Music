//! Seaow Connect, Listen Together, Last.fm session auth/scrobbling, and on-device taste methods
//! on [`super::SeaowRuntime`].

use std::sync::Arc;

use serde_json::Value;

use crate::catalog::model::SearchResults;
use crate::connect::{
    derive_together_short_code, generate_together_short_code, ConnectCredentials,
    ConnectDevicesResponse, ConnectTransportError, DerivedShortCodeRoom, DevicePlatform,
    PairClaimResult, PairCreateResult, TogetherCryptoError,
};
use crate::error::CoreError;
use crate::sync::lastfm_http::{LastFmCredentials, LastFmError, LastFmTrack};
use crate::sync::lastfm_session::{LastFmSessionStore, LastFmStatus};
use crate::taste::{ListeningContext, TasteSignal, TasteTrackCandidate};

use super::SeaowRuntime;

impl SeaowRuntime {
    // --- Seaow Connect ---

    pub async fn connect_pair_create(
        &self,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairCreateResult, ConnectTransportError> {
        self.connect
            .create_pairing_code(device_id, device_name, kind)
            .await
    }

    pub async fn connect_pair_claim(
        &self,
        code: &str,
        device_id: &str,
        device_name: &str,
        kind: DevicePlatform,
    ) -> Result<PairClaimResult, ConnectTransportError> {
        self.connect
            .claim_pairing_code(code, device_id, device_name, kind)
            .await
    }

    pub async fn connect_devices(
        &self,
        creds: &ConnectCredentials,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        self.connect.list_devices(creds).await
    }

    pub async fn connect_unlink_device(
        &self,
        creds: &ConnectCredentials,
        target_device_id: &str,
    ) -> Result<ConnectDevicesResponse, ConnectTransportError> {
        self.connect.unlink_device(creds, target_device_id).await
    }

    // --- Listen Together ---

    /// Generates a checksummed `XXXX-XXXXX` Listen Together invite code in 1 tap.
    pub fn generate_together_short_code(&self) -> Result<String, TogetherCryptoError> {
        generate_together_short_code()
    }

    /// Validates and stretches a Listen Together `XXXX-XXXXX` (or `seaow-listen://`) invite code.
    pub fn derive_together_short_code(
        &self,
        raw_code: &str,
    ) -> Result<DerivedShortCodeRoom, TogetherCryptoError> {
        derive_together_short_code(raw_code)
    }

    // --- Last.fm Session Authentication & Scrobbling ---

    pub fn lastfm_session(&self) -> &Arc<LastFmSessionStore> {
        &self.lastfm_session
    }

    /// Signs into Last.fm via `auth.getMobileSession` and persists the session key inside `local_dir`.
    pub async fn lastfm_authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<String, CoreError> {
        self.lastfm_session.authenticate(username, password).await
    }

    /// Disconnects the persisted Last.fm account and clears queued scrobbles.
    pub fn lastfm_disconnect(&self) -> Result<(), CoreError> {
        self.lastfm_session.disconnect()
    }

    /// Returns the currently connected Last.fm username, if signed in.
    pub fn lastfm_connected_username(&self) -> Option<String> {
        self.lastfm_session.connected_username()
    }

    /// Returns the full Last.fm connection and configuration snapshot.
    pub fn lastfm_status(&self) -> LastFmStatus {
        self.lastfm_session.status()
    }

    /// Returns complete [`LastFmCredentials`] when signed in and configured.
    pub fn lastfm_credentials(&self) -> Option<LastFmCredentials> {
        self.lastfm_session.credentials()
    }

    /// Updates Last.fm "Now Playing" using the stored session.
    pub async fn lastfm_now_playing(&self, track: &LastFmTrack) -> Result<(), CoreError> {
        self.lastfm_session
            .update_now_playing(None, track)
            .await
            .map(|_| ())
            .map_err(CoreError::from)
    }

    /// Scrobbles `track` at `timestamp_secs` using the stored session (queuing transient failures).
    pub async fn lastfm_scrobble_track(
        &self,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<(), CoreError> {
        self.lastfm_session
            .scrobble(None, track, timestamp_secs)
            .await
            .map(|_| ())
            .map_err(CoreError::from)
    }

    /// Updates Last.fm "Now Playing", filling any omitted fields in `creds` from the stored session.
    pub async fn lastfm_update_now_playing(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
    ) -> Result<Value, LastFmError> {
        self.lastfm_session
            .update_now_playing(Some(creds), track)
            .await
    }

    /// Scrobbles `track`, filling any omitted fields in `creds` from the stored session.
    pub async fn lastfm_scrobble(
        &self,
        creds: &LastFmCredentials,
        track: &LastFmTrack,
        timestamp_secs: u64,
    ) -> Result<Value, LastFmError> {
        self.lastfm_session
            .scrobble(Some(creds), track, timestamp_secs)
            .await
    }

    // --- On-Device Taste & Recommendation Engine ---

    pub fn taste_record_signal(&self, signal: TasteSignal) -> Result<(), String> {
        self.taste
            .record_signal(signal)
            .map_err(|e| CoreError::from_raw_message(&e).to_string())
    }

    pub fn taste_rank_queue(
        &self,
        candidates: &[TasteTrackCandidate],
        current_track_id: Option<&str>,
        recent_ids: &[String],
        ctx: ListeningContext,
    ) -> Vec<TasteTrackCandidate> {
        self.taste
            .rank_shuffle_queue(candidates, current_track_id, recent_ids, ctx)
    }

    pub fn taste_pick_next(
        &self,
        candidates: &[TasteTrackCandidate],
        current_track_id: Option<&str>,
        recent_ids: &[String],
        ctx: ListeningContext,
    ) -> Option<TasteTrackCandidate> {
        self.taste
            .pick_next_smart_track(candidates, current_track_id, recent_ids, ctx)
    }

    pub fn taste_rerank_search(
        &self,
        results: SearchResults,
        ctx: ListeningContext,
    ) -> SearchResults {
        self.taste.rerank_search_results(results, ctx)
    }

    pub fn taste_for_you_now(
        &self,
        limit: usize,
        ctx: ListeningContext,
    ) -> Vec<TasteTrackCandidate> {
        self.taste.build_for_you_now(limit, ctx)
    }

    /// Clears learned recommendation preferences and deletes `taste.json` ("Réinitialiser mes recommandations").
    pub fn reset_taste_profile(&self) -> Result<(), CoreError> {
        self.taste
            .reset_and_delete()
            .map_err(|e| CoreError::from_raw_message(&e))
    }

    /// Backwards-compatible string-error wrapper around [`Self::reset_taste_profile`].
    pub fn taste_reset(&self) -> Result<(), String> {
        self.reset_taste_profile().map_err(|e| e.to_string())
    }
}
