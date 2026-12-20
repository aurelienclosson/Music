//! UniFFI [`FfiSeaowRuntime`] extension methods for Seaow Connect, Listen Together short-code
//! generation/derivation & WebSockets, and Last.fm `auth.getMobileSession` login/logout/scrobbling.

use crate::connect::{ConnectClientFrame, ConnectCredentials, TogetherMessagePayload};
use crate::sync::lastfm_http::{LastFmCredentials, LastFmTrack};

use super::connect::FfiTogetherDerivedRoom;
use super::runtime::FfiSeaowRuntime;
use super::runtime_types::{
    from_json_str, map_connect_err, map_lastfm_err, map_together_core_err, parse_device_platform,
    to_json_string, FfiCoreError,
};
use super::runtime_ws::{
    send_connect_frame, send_together_payload, ConnectWsSlot, TogetherWsSlot, TogetherWsStartConfig,
};

fn parse_optional_lastfm_creds(raw_json: &str) -> Result<LastFmCredentials, FfiCoreError> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        Ok(LastFmCredentials::default())
    } else {
        from_json_str(trimmed)
    }
}

#[uniffi::export]
impl FfiSeaowRuntime {
    // --- Seaow Connect ---

    pub fn connect_pair_create_json(
        &self,
        device_id: String,
        device_name: String,
        kind: String,
    ) -> Result<String, FfiCoreError> {
        let platform = parse_device_platform(&kind)?;
        let res = self
            .tokio_rt()
            .block_on(
                self.inner_runtime()
                    .connect_pair_create(&device_id, &device_name, platform),
            )
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_pair_claim_json(
        &self,
        code: String,
        device_id: String,
        device_name: String,
        kind: String,
    ) -> Result<String, FfiCoreError> {
        let platform = parse_device_platform(&kind)?;
        let res = self
            .tokio_rt()
            .block_on(
                self.inner_runtime()
                    .connect_pair_claim(&code, &device_id, &device_name, platform),
            )
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_devices_json(&self, creds_json: String) -> Result<String, FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        let res = self
            .tokio_rt()
            .block_on(self.inner_runtime().connect_devices(&creds))
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_unlink_device_json(
        &self,
        creds_json: String,
        target_device_id: String,
    ) -> Result<String, FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        let res = self
            .tokio_rt()
            .block_on(
                self.inner_runtime()
                    .connect_unlink_device(&creds, &target_device_id),
            )
            .map_err(map_connect_err)?;
        to_json_string(&res)
    }

    pub fn connect_ws_start(&self, creds_json: String) -> Result<(), FfiCoreError> {
        let creds: ConnectCredentials = from_json_str(&creds_json)?;
        self.connect_ws_stop();
        let slot = ConnectWsSlot::start(
            self.tokio_rt(),
            self.inner_runtime().connect_client(),
            creds,
        )?;
        *self
            .connect_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(slot);
        Ok(())
    }

    pub fn connect_ws_send(&self, message_json: String) -> Result<(), FfiCoreError> {
        let frame: ConnectClientFrame = from_json_str(&message_json)?;
        let sender = {
            let guard = self
                .connect_ws_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard
                .as_ref()
                .map(ConnectWsSlot::sender)
                .ok_or_else(|| FfiCoreError::Runtime {
                    reason: "Device sync is not active.".into(),
                })?
        };
        send_connect_frame(self.tokio_rt(), sender, frame)
    }

    pub fn connect_ws_poll_events(&self) -> Vec<String> {
        let guard = self
            .connect_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map_or_else(Vec::new, ConnectWsSlot::poll_events)
    }

    pub fn connect_ws_stop(&self) {
        if let Some(slot) = self
            .connect_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            slot.stop();
        }
    }

    // --- Listen Together ---

    pub fn generate_together_short_code(&self) -> Result<String, FfiCoreError> {
        self.inner_runtime()
            .generate_together_short_code()
            .map_err(map_together_core_err)
    }

    pub fn derive_together_short_code(
        &self,
        raw_code: String,
    ) -> Result<FfiTogetherDerivedRoom, FfiCoreError> {
        let derived = self
            .inner_runtime()
            .derive_together_short_code(&raw_code)
            .map_err(map_together_core_err)?;
        Ok(FfiTogetherDerivedRoom {
            canonical_code: derived.canonical_code,
            relay_server: derived.relay_server,
            room_id: derived.room_id,
            room_key_base64url: derived.room_key.to_base64url(),
        })
    }

    pub fn together_ws_start(&self, room_session_json: String) -> Result<(), FfiCoreError> {
        let cfg: TogetherWsStartConfig = from_json_str(&room_session_json)?;
        self.together_ws_stop();
        let slot = TogetherWsSlot::start(self.tokio_rt(), cfg)?;
        *self
            .together_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(slot);
        Ok(())
    }

    pub fn together_ws_send(&self, payload_json: String) -> Result<(), FfiCoreError> {
        let payload: TogetherMessagePayload = from_json_str(&payload_json)?;
        let sender = {
            let guard = self
                .together_ws_slot()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard
                .as_ref()
                .map(TogetherWsSlot::sender)
                .ok_or_else(|| FfiCoreError::Runtime {
                    reason: "Listen Together is not active.".into(),
                })?
        };
        send_together_payload(self.tokio_rt(), sender, payload)
    }

    pub fn together_ws_poll_events(&self) -> Vec<String> {
        let guard = self
            .together_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .map_or_else(Vec::new, TogetherWsSlot::poll_events)
    }

    pub fn together_ws_stop(&self) {
        if let Some(slot) = self
            .together_ws_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            slot.stop();
        }
    }

    // --- Last.fm Session Authentication & Scrobbling ---

    pub fn lastfm_login(&self, username: String, password: String) -> Result<String, FfiCoreError> {
        self.tokio_rt()
            .block_on(
                self.inner_runtime()
                    .lastfm_authenticate(&username, &password),
            )
            .map_err(FfiCoreError::from)
    }

    pub fn lastfm_logout(&self) -> Result<(), FfiCoreError> {
        self.inner_runtime()
            .lastfm_disconnect()
            .map_err(FfiCoreError::from)
    }

    pub fn lastfm_status_json(&self) -> Result<String, FfiCoreError> {
        to_json_string(&self.inner_runtime().lastfm_status())
    }

    pub fn lastfm_update_now_playing(
        &self,
        creds_json: String,
        track_json: String,
    ) -> Result<(), FfiCoreError> {
        let creds = parse_optional_lastfm_creds(&creds_json)?;
        let track: LastFmTrack = from_json_str(&track_json)?;
        self.tokio_rt()
            .block_on(
                self.inner_runtime()
                    .lastfm_update_now_playing(&creds, &track),
            )
            .map(|_| ())
            .map_err(map_lastfm_err)
    }

    pub fn lastfm_scrobble(
        &self,
        creds_json: String,
        track_json: String,
        timestamp_secs: u64,
    ) -> Result<(), FfiCoreError> {
        let creds = parse_optional_lastfm_creds(&creds_json)?;
        let track: LastFmTrack = from_json_str(&track_json)?;
        self.tokio_rt()
            .block_on(
                self.inner_runtime()
                    .lastfm_scrobble(&creds, &track, timestamp_secs),
            )
            .map(|_| ())
            .map_err(map_lastfm_err)
    }
}
