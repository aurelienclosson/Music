//! Static zero-allocation UI localization facade (`src/ui/i18n.rs`) for French (`fr`, default)
//! and English (`en`), delegating string tables to `i18n_fr.rs` and `i18n_en.rs`.
//!
//! Enforces strict brand & desktop invariants across both locales:
//! - Zero `"Seaow"` / `"Seaow Music"` text in main chrome strings (brand text lives exclusively
//!   in `Settings -> About`).
//! - Strictly 2 player tabs (`Paroles` / `File d'attente` in FR; `Lyrics` / `Queue` in EN) — zero
//!   Focus mode or Sleep Timer labels on Desktop.
//! - Every accented character and punctuation mark is verified present in `google_sans_regular.ttf`.

use super::i18n_en::EN;
use super::i18n_fr::FR;

/// Supported Desktop Native interface languages (`Fr` default, `En` switchable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLang {
    #[default]
    Fr,
    En,
}

impl UiLang {
    /// Parses a locale code (`"en"`, `"en-US"`, `"fr"`, `"fr-FR"`, etc.); defaults to `Fr`.
    pub fn parse(raw: &str) -> Self {
        if raw.trim().to_ascii_lowercase().starts_with("en") {
            Self::En
        } else {
            Self::Fr
        }
    }

    pub const fn strings(self) -> &'static UiStrings {
        match self {
            Self::Fr => &FR,
            Self::En => &EN,
        }
    }
}

/// Returns the static string table for `lang`.
#[cfg(test)]
pub const fn tr(lang: UiLang) -> &'static UiStrings {
    lang.strings()
}

/// Complete compile-time-checked UI string catalog for Desktop Native.
pub struct UiStrings {
    // Sidebar & navigation
    pub nav_home: &'static str,
    pub nav_explore: &'static str,
    pub nav_library: &'static str,
    pub nav_liked: &'static str,
    pub nav_offline: &'static str,
    pub nav_podcasts: &'static str,
    pub nav_devices: &'static str,
    pub sidebar_playlists: &'static str,
    pub sidebar_playlist_fallback: &'static str,
    pub track_count_singular: &'static str,
    pub track_count_plural: &'static str,

    // TopBar & Listen Together
    pub search_placeholder: &'static str,
    pub listen_together: &'static str,
    pub lt_active_room: &'static str,
    pub lt_relay_connected: &'static str,
    pub lt_relay_connecting: &'static str,
    pub lt_code_prefix: &'static str,
    pub lt_listeners_suffix: &'static str,
    pub lt_leave: &'static str,
    pub lt_desc: &'static str,
    pub lt_start_session: &'static str,
    pub lt_join_placeholder: &'static str,
    pub lt_join_btn: &'static str,

    // Player, Dock, Sanctuary & Mini-Player
    pub tab_lyrics: &'static str,
    pub tab_queue: &'static str,
    pub media_song: &'static str,
    pub media_clip: &'static str,
    pub player_no_track: &'static str,
    pub lyrics_none: &'static str,
    pub lyrics_loading: &'static str,
    pub lyrics_empty_prompt: &'static str,
    pub queue_empty: &'static str,
    pub queue_heading_upper: &'static str,
    pub queue_up_next_upper: &'static str,
    pub queue_clear_cta: &'static str,
    pub video_stage_title: &'static str,
    pub video_surface_embedded: &'static str,
    pub video_surface_awaiting: &'static str,
    pub video_dock: &'static str,
    pub video_float: &'static str,

    // Views (Home, Explore, Library, Liked, Offline, Podcasts)
    pub greeting_morning: &'static str,
    pub greeting_afternoon: &'static str,
    pub greeting_evening: &'static str,
    pub home_mood_for_you: &'static str,
    pub home_mood_chill: &'static str,
    pub home_mood_focus: &'static str,
    pub home_mood_night: &'static str,
    pub home_mood_podcasts: &'static str,
    pub hero_kicker_tonight: &'static str,
    pub hero_kicker_now: &'static str,
    pub hero_listen_cta: &'static str,
    pub home_on_rotation: &'static str,
    pub home_recently_played: &'static str,
    pub common_view_all: &'static str,
    pub home_for_you_now: &'static str,
    pub home_loading: &'static str,
    pub home_empty: &'static str,
    pub explore_tab_explore: &'static str,
    pub explore_tab_new: &'static str,
    pub explore_tab_charts: &'static str,
    pub explore_banner_new_kicker: &'static str,
    pub explore_banner_charts_kicker: &'static str,
    pub explore_banner_podcasts_kicker: &'static str,
    pub explore_notable_releases: &'static str,
    pub explore_trending_podcasts: &'static str,
    pub explore_trending_charts: &'static str,
    pub explore_loading: &'static str,
    pub lib_tab_all: &'static str,
    pub lib_tab_playlists: &'static str,
    pub lib_tab_albums: &'static str,
    pub lib_tab_songs: &'static str,
    pub lib_tab_artists: &'static str,
    pub lib_tab_podcasts: &'static str,
    pub lib_tab_downloaded: &'static str,
    pub lib_new_playlist: &'static str,
    pub overline_album: &'static str,
    pub overline_podcast: &'static str,
    pub overline_playlist: &'static str,
    pub overline_artist: &'static str,
    pub overline_offline_vault: &'static str,
    pub offline_tracks_suffix: &'static str,
    pub play_all: &'static str,
    pub podcasts_loading: &'static str,
    pub table_col_title: &'static str,
    pub table_col_album: &'static str,
    pub table_col_duration: &'static str,

    // Detail views
    pub collection_loading: &'static str,
    pub collection_not_loaded: &'static str,
    pub action_edit: &'static str,
    pub action_delete: &'static str,
    pub action_load_more: &'static str,
    pub action_loading_more: &'static str,
    pub artist_loading: &'static str,
    pub artist_not_loaded: &'static str,
    pub artist_subscribed: &'static str,
    pub artist_subscribe: &'static str,
    pub artist_all_songs: &'static str,
    pub artist_top_songs: &'static str,
    pub search_results_for: &'static str,
    pub search_loading: &'static str,
    pub search_collections_heading: &'static str,

    // Contextual overlays
    pub menu_play_next: &'static str,
    pub menu_add_queue: &'static str,
    pub menu_add_playlist: &'static str,
    pub menu_go_album: &'static str,
    pub menu_go_artist: &'static str,
    pub menu_downloading: &'static str,
    pub menu_remove_offline: &'static str,
    pub menu_download_offline: &'static str,
    pub picker_loading: &'static str,
    pub picker_empty: &'static str,
    pub picker_new_placeholder: &'static str,
    pub picker_create_add: &'static str,
    pub playlist_new_title: &'static str,
    pub playlist_create_cta: &'static str,
    pub playlist_edit_title: &'static str,
    pub playlist_save_cta: &'static str,
    pub playlist_title_placeholder: &'static str,
    pub playlist_desc_placeholder: &'static str,
    pub privacy_private: &'static str,
    pub privacy_unlisted: &'static str,
    pub privacy_public: &'static str,
    pub common_saving: &'static str,
    pub common_cancel: &'static str,
    pub common_deleting: &'static str,
    pub delete_playlist_title: &'static str,
    pub delete_playlist_cta: &'static str,
    pub delete_playlist_confirm_prefix: &'static str,
    pub delete_playlist_confirm_suffix: &'static str,

    // Onboarding & auth
    pub onboarding_title: &'static str,
    pub onboarding_subtitle: &'static str,
    pub onboarding_google_cta: &'static str,
    pub onboarding_google_busy: &'static str,
    pub onboarding_manual_link: &'static str,
    pub auth_verifying: &'static str,
    pub auth_open_browser: &'static str,
    pub auth_cookie_placeholder: &'static str,
    pub auth_show: &'static str,
    pub auth_hide: &'static str,
    pub auth_user_index: &'static str,
    pub auth_verify_signin: &'static str,
    pub auth_manual_hint: &'static str,
    pub auth_err_empty_cookie: &'static str,
    pub auth_err_no_browser: &'static str,
    pub auth_err_window_closed: &'static str,
    pub auth_err_timeout: &'static str,
    pub auth_err_launch_failed: &'static str,
    pub auth_err_protocol: &'static str,
    pub pair_desc: &'static str,
    pub pair_generating: &'static str,
    pub pair_generate_btn: &'static str,
    pub pair_input_placeholder: &'static str,
    pub pair_submit: &'static str,
    pub pair_scan_hint: &'static str,
    pub pair_expires: &'static str,
    pub pair_linked_live: &'static str,
    pub pair_linked: &'static str,

    // Settings
    pub settings_title: &'static str,
    pub sec_appearance: &'static str,
    pub sec_sound: &'static str,
    pub sec_connections: &'static str,
    pub sec_system: &'static str,
    pub sec_offline: &'static str,
    pub sec_about: &'static str,
    pub appearance_sub: &'static str,
    pub appearance_theme: &'static str,
    pub theme_system: &'static str,
    pub theme_daylight: &'static str,
    pub theme_nocturne: &'static str,
    pub appearance_density: &'static str,
    pub density_comfortable: &'static str,
    pub density_compact: &'static str,
    pub appearance_language: &'static str,
    pub lang_auto: &'static str,
    pub lang_fr: &'static str,
    pub lang_en: &'static str,
    pub sound_sub: &'static str,
    pub sound_quality: &'static str,
    pub quality_low: &'static str,
    pub quality_normal: &'static str,
    pub quality_high: &'static str,
    pub sound_normalize: &'static str,
    pub sound_crossfade: &'static str,
    pub sound_eq: &'static str,
    pub sound_eq_reset: &'static str,
    pub sound_dsp_flat: &'static str,
    pub sound_dsp_prefix: &'static str,
    pub conn_sub: &'static str,
    pub conn_local: &'static str,
    pub conn_plan_premium: &'static str,
    pub conn_plan_free: &'static str,
    pub conn_plan_verified: &'static str,
    pub conn_signed_out: &'static str,
    pub conn_manual_show: &'static str,
    pub conn_manual_hide: &'static str,
    pub conn_sign_out: &'static str,
    pub conn_lt_active: &'static str,
    pub conn_lt_idle: &'static str,
    pub conn_active_output: &'static str,
    pub conn_discord: &'static str,
    pub conn_lastfm: &'static str,
    pub conn_lastfm_handle: &'static str,
    pub conn_username_placeholder: &'static str,
    pub sys_sub: &'static str,
    pub sys_close_tray: &'static str,
    pub sys_autostart: &'static str,
    pub sys_mini_player: &'static str,
    pub sys_quit: &'static str,
    pub sys_shortcuts_hint: &'static str,
    pub sys_device_host: &'static str,
    pub sys_media_session: &'static str,
    pub sys_pipeline: &'static str,
    pub sys_detached: &'static str,
    pub sys_resolver: &'static str,
    pub sys_runtime_profile: &'static str,
    pub offline_sub: &'static str,
    pub offline_stored_suffix: &'static str,
    pub offline_vault_path: &'static str,
    pub offline_ceiling: &'static str,
    pub offline_perms_note: &'static str,
    pub offline_purge: &'static str,
    pub about_update_ready: &'static str,
    pub about_update_checking: &'static str,
    pub about_up_to_date: &'static str,
    pub about_update_available: &'static str,
    pub about_offline_verified: &'static str,
    pub about_update_error: &'static str,
    pub about_check_updates: &'static str,
    pub about_install_restart: &'static str,
    pub about_staged_bin: &'static str,
    pub about_staging_root: &'static str,
    pub about_config_banner: &'static str,
    pub about_data_banner: &'static str,
    pub about_trust_anchor: &'static str,
    pub about_runtime_tagline: &'static str,
}
