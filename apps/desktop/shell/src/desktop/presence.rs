//! Discord rich presence: shows "Listening to ..." with the current track on the user's Discord
//! profile.
//!
//! It is opt-in (`discordPresence` in the settings, off by default) and only ever shows what is
//! playing right now. The UI describes the current track with `presence_update`; this module owns
//! the connection to the Discord desktop app, which runs on its own thread so that a missing or slow
//! Discord can never block the interface.
//!
//! What the card looks like is up to the user (`Card`, saved in the settings as `discordCard`): which
//! text goes on each line, whether the artwork shows, which lines and the artwork are links, up to
//! two buttons, the timer, what happens on pause, and which line follows "Listening to". The
//! interface previews the card with the same rules (apps/desktop/web/src/lib/desktop/discord.ts); change one, change
//! the other.
//!
//! - Discord not running: the thread retries every 15 seconds.
//! - Quick successive changes (skipping through tracks) are merged: Discord is only updated once
//!   the track has been stable for a short moment.
//! - Paused: the activity is cleared, unless the user asked to keep the card (without a timer,
//!   because Discord has no paused state and a running bar would lie).
//! - Links only point to `music.youtube.com`, and artwork only to `https` addresses.

#[cfg(not(target_os = "android"))]
use std::{
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[cfg(not(target_os = "android"))]
use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Button, StatusDisplayType, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use serde::{Deserialize, Serialize};
use tauri::State;

/// Discord application ID configured via build-time or runtime
/// `SEAOW_DISCORD_APP_ID` / `SEAOW_DISCORD_CLIENT_ID`, falling back to the public Seaow Music app ID.
#[cfg(not(target_os = "android"))]
const DEFAULT_DISCORD_APP_ID: &str = "1557817028159610880";

#[cfg(not(target_os = "android"))]
fn parse_discord_app_id(raw: Option<String>) -> Option<String> {
    raw.map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(not(target_os = "android"))]
fn resolve_discord_app_id(
    runtime_app_id: Option<String>,
    runtime_client_id: Option<String>,
    build_app_id: Option<&str>,
    build_client_id: Option<&str>,
) -> String {
    parse_discord_app_id(runtime_app_id)
        .or_else(|| parse_discord_app_id(runtime_client_id))
        .or_else(|| parse_discord_app_id(build_app_id.map(str::to_owned)))
        .or_else(|| parse_discord_app_id(build_client_id.map(str::to_owned)))
        .unwrap_or_else(|| DEFAULT_DISCORD_APP_ID.to_owned())
}

#[cfg(not(target_os = "android"))]
fn discord_app_id() -> String {
    resolve_discord_app_id(
        std::env::var("SEAOW_DISCORD_APP_ID").ok(),
        std::env::var("SEAOW_DISCORD_CLIENT_ID").ok(),
        option_env!("SEAOW_DISCORD_APP_ID"),
        option_env!("SEAOW_DISCORD_CLIENT_ID"),
    )
}
#[cfg(not(target_os = "android"))]
const SETTLE: Duration = Duration::from_millis(400);
#[cfg(not(target_os = "android"))]
const RETRY: Duration = Duration::from_secs(15);
#[cfg(not(target_os = "android"))]
const IDLE: Duration = Duration::from_secs(3600);
const YTM: &str = "https://music.youtube.com/";
/// Discord refuses texts longer than 128 characters or shorter than 2.
const MAX_TEXT: usize = 128;
const MAX_URL: usize = 512;
const MAX_LABEL: usize = 32;

const STATUS_LINES: [&str; 3] = ["app", "line1", "line2"];
const LINE1: [&str; 3] = ["title", "artist", "album"];
const LINE2: [&str; 5] = ["artist", "artistAlbum", "album", "title", "off"];
const LINE3: [&str; 4] = ["album", "artist", "title", "off"];
const BUTTONS: [&str; 4] = ["listen", "album", "artist", "off"];

/// How the user wants the card to look. The values are the strings the settings file keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Card {
    /// What follows "Listening to": `app` (Seaow Music), `line1` or `line2` (the text on that line).
    pub status_line: String,
    /// First (bold) line: `title`, `artist` or `album`.
    pub line1: String,
    /// Second line: `artist`, `artistAlbum`, `album`, `title` or `off`.
    pub line2: String,
    /// Third line, drawn under the second and reused as the artwork's hover text: `album`,
    /// `artist`, `title` or `off`. Discord only shows it together with the artwork.
    pub line3: String,
    /// Shows the artwork.
    pub cover: bool,
    /// Makes the artwork clickable: it opens the song on YouTube Music.
    pub link_cover: bool,
    /// Shows the progress bar (never while paused).
    pub timestamps: bool,
    /// Keeps the card while paused.
    pub show_paused: bool,
    /// Says only that music is playing; overrides everything else.
    pub hide_details: bool,
    /// Buttons, in card order: `listen`, `album`, `artist` or `off`.
    pub button1: String,
    pub button2: String,
}

impl Default for Card {
    fn default() -> Self {
        Self {
            status_line: "line1".into(),
            line1: "title".into(),
            line2: "artist".into(),
            line3: "album".into(),
            cover: true,
            link_cover: true,
            timestamps: true,
            show_paused: false,
            hide_details: false,
            button1: "listen".into(),
            button2: "off".into(),
        }
    }
}

impl Card {
    /// The status and the three lines are not up to the user: the status and the first line are the title,
    /// the second line the artist, the third the album. Whatever a settings file says, these are used.
    fn fixed(mut self) -> Self {
        self.status_line = "line1".into();
        self.line1 = "title".into();
        self.line2 = "artist".into();
        self.line3 = "album".into();
        self
    }

    pub fn is_valid(&self) -> bool {
        STATUS_LINES.contains(&self.status_line.as_str())
            && LINE1.contains(&self.line1.as_str())
            && LINE2.contains(&self.line2.as_str())
            && LINE3.contains(&self.line3.as_str())
            && BUTTONS.contains(&self.button1.as_str())
            && BUTTONS.contains(&self.button2.as_str())
    }
}

/// Texts of the buttons, in the language of the interface.
#[derive(Debug, Default, Deserialize)]
pub struct ButtonLabels {
    pub listen: String,
    pub album: String,
    pub artist: String,
}

/// What the UI sends about the track being played.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresenceTrack {
    /// Id of the song on YouTube Music.
    pub id: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub artist_id: Option<String>,
    pub album_id: Option<String>,
    /// Artwork address (`https` only).
    pub cover: Option<String>,
    /// Seconds; 0 when unknown.
    pub duration: u32,
    /// Seconds already played.
    pub position: u32,
    pub paused: bool,
    #[serde(default)]
    pub labels: ButtonLabels,
}

/// A track with the moment it started, so that a change of card does not move the progress bar.
#[derive(Debug, Clone)]
struct Live {
    track: std::sync::Arc<PresenceTrack>,
    start_ms: i64,
    end_ms: Option<i64>,
}

/// A card ready to be sent: every text is cut and every link checked.
#[derive(Debug, Clone, PartialEq, Default)]
struct Spec {
    status: Status,
    details: Option<String>,
    state: Option<String>,
    large_text: Option<String>,
    cover: Option<String>,
    cover_url: Option<String>,
    buttons: Vec<(String, String)>,
    times: Option<(i64, Option<i64>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Status {
    #[default]
    App,
    Details,
    State,
}

/// Cuts to Discord's limits (`…` marks a cut) and pads a one-character text to its minimum.
fn clip(text: &str) -> String {
    let text = text.trim();
    let mut out: String = if text.chars().count() > MAX_TEXT {
        text.chars().take(MAX_TEXT - 1).chain(std::iter::once('\u{2026}')).collect()
    } else {
        text.to_owned()
    };
    if out.chars().count() < 2 {
        out.push('\u{00a0}');
    }
    out
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// Ids are letters, digits, `-` and `_`; anything else never reaches a link.
fn clean_id(id: Option<&str>) -> Option<&str> {
    non_empty(id).filter(|i| i.len() <= 64 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

fn checked_https(url: Option<&str>) -> Option<String> {
    non_empty(url).filter(|u| u.len() <= MAX_URL && u.starts_with("https://") && !u.contains(char::is_whitespace)).map(str::to_owned)
}

/// The text a slot shows, or `None` when the track has nothing for it (an album-less single whose
/// line is set to "album" drops the line instead of showing a blank one).
fn text_for(slot: &str, t: &PresenceTrack) -> Option<String> {
    let title = non_empty(Some(&t.title));
    let artist = non_empty(Some(&t.artist));
    let album = non_empty(t.album.as_deref());
    match slot {
        "title" => title.map(clip),
        "artist" => artist.map(clip),
        "album" => album.map(clip),
        "artistAlbum" => match (artist, album) {
            (Some(a), Some(b)) => Some(clip(&format!("{a} \u{2014} {b}"))),
            (a, b) => a.or(b).map(clip),
        },
        _ => None,
    }
}

fn song_url(t: &PresenceTrack) -> Option<String> {
    clean_id(t.id.as_deref()).map(|id| format!("{YTM}watch?v={id}"))
}

fn artist_url(t: &PresenceTrack) -> Option<String> {
    clean_id(t.artist_id.as_deref()).map(|id| format!("{YTM}channel/{id}"))
}

fn album_url(t: &PresenceTrack) -> Option<String> {
    clean_id(t.album_id.as_deref()).map(|id| format!("{YTM}browse/{id}"))
}

fn button_for(kind: &str, t: &PresenceTrack) -> Option<(String, String)> {
    let label = |text: &str, fallback: &str| non_empty(Some(text)).unwrap_or(fallback).chars().take(MAX_LABEL).collect::<String>();
    match kind {
        "listen" => song_url(t).map(|u| (label(&t.labels.listen, "Listen"), u)),
        "album" => album_url(t).map(|u| (label(&t.labels.album, "View album"), u)),
        "artist" => artist_url(t).map(|u| (label(&t.labels.artist, "View artist"), u)),
        _ => None,
    }
}

impl Spec {
    /// The card for a track, or `None` when nothing should be shown.
    fn build(live: &Live, card: &Card) -> Option<Self> {
        let t = &*live.track;
        if t.title.trim().is_empty() || (t.paused && !card.show_paused) {
            return None;
        }
        if card.hide_details {
            return Some(Self::default());
        }
        // The first line is the one Discord insists on: it falls back to the title.
        let details = text_for(&card.line1, t).or_else(|| text_for("title", t));
        let state = text_for(&card.line2, t);
        let status = match card.status_line.as_str() {
            "line1" if details.is_some() => Status::Details,
            "line2" if state.is_some() => Status::State,
            _ => Status::App,
        };
        let mut buttons = Vec::new();
        for kind in [&card.button1, &card.button2] {
            if let Some(b) = button_for(kind, t) {
                if !buttons.contains(&b) {
                    buttons.push(b);
                }
            }
        }
        Some(Self {
            status,
            cover_url: (card.cover && card.link_cover).then(|| song_url(t)).flatten(),
            details,
            state,
            // Discord draws the third line only together with the artwork.
            large_text: card.cover.then(|| text_for(&card.line3, t)).flatten(),
            cover: card.cover.then(|| checked_https(t.cover.as_deref())).flatten(),
            buttons,
            times: (card.timestamps && !t.paused).then_some((live.start_ms, live.end_ms)),
        })
    }

    #[cfg(not(target_os = "android"))]
    fn activity(&self) -> Activity<'_> {
        let mut activity = Activity::new().activity_type(ActivityType::Listening).status_display_type(match self.status {
            Status::App => StatusDisplayType::Name,
            Status::Details => StatusDisplayType::Details,
            Status::State => StatusDisplayType::State,
        });
        if let Some(d) = &self.details {
            activity = activity.details(d.as_str());
        }
        if let Some(s) = &self.state {
            activity = activity.state(s.as_str());
        }
        if let Some((start, end)) = self.times {
            let mut timestamps = Timestamps::new().start(start);
            if let Some(end) = end {
                timestamps = timestamps.end(end);
            }
            activity = activity.timestamps(timestamps);
        }
        if self.cover.is_some() || self.large_text.is_some() {
            let mut assets = Assets::new();
            if let Some(c) = &self.cover {
                assets = assets.large_image(c.as_str());
            }
            if let Some(u) = &self.cover_url {
                assets = assets.large_url(u.as_str());
            }
            if let Some(text) = &self.large_text {
                assets = assets.large_text(text.as_str());
            }
            activity = activity.assets(assets);
        }
        if !self.buttons.is_empty() {
            activity = activity.buttons(self.buttons.iter().map(|(label, url)| Button::new(label.as_str(), url.as_str())).collect());
        }
        activity
    }
}

#[cfg(not(target_os = "android"))]
enum Msg {
    Track(Option<Live>),
    Card(Card),
    Enabled(bool),
}

/// Handle to the Discord thread, managed by Tauri.
#[cfg(not(target_os = "android"))]
pub struct Presence {
    tx: Mutex<Sender<Msg>>,
}

#[cfg(not(target_os = "android"))]
impl Presence {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        // If the thread cannot start there is simply no presence; nothing else depends on it.
        let _ = thread::Builder::new().name("discord-presence".into()).spawn(move || worker(rx));
        Self { tx: Mutex::new(tx) }
    }

    fn send(&self, msg: Msg) {
        let tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        let _ = tx.send(msg);
    }

    pub fn set_enabled(&self, on: bool) {
        self.send(Msg::Enabled(on));
    }

    pub fn set_card(&self, card: Card) {
        self.send(Msg::Card(card.fixed()));
    }

    pub fn set_track(&self, track: Option<PresenceTrack>) {
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        self.send(Msg::Track(track.map(|t| Live::at(t, now_ms))));
    }
}

#[cfg(target_os = "android")]
pub struct Presence;

#[cfg(target_os = "android")]
impl Presence {
    pub fn start() -> Self {
        Self
    }
    pub fn set_enabled(&self, _on: bool) {}
    pub fn set_card(&self, _card: Card) {}
    pub fn set_track(&self, _track: Option<PresenceTrack>) {}
}

impl Live {
    #[allow(dead_code)]
    fn at(track: PresenceTrack, now_ms: i64) -> Self {
        let position = if track.duration > 0 { track.position.min(track.duration) } else { track.position };
        let start_ms = now_ms - i64::from(position) * 1000;
        let end_ms = (track.duration > 0).then(|| start_ms + i64::from(track.duration) * 1000);
        Self { track: track.into(), start_ms, end_ms }
    }
}

#[cfg(not(target_os = "android"))]
fn worker(rx: mpsc::Receiver<Msg>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut live: Option<Live> = None;
    let mut card = Card::default();
    let mut enabled = false;
    // What Discord displays right now, so that nothing is sent twice.
    let mut shown: Option<Spec> = None;
    let mut dirty = false;
    let mut failed = false;

    loop {
        let wait = if dirty {
            SETTLE
        } else if failed {
            RETRY
        } else {
            IDLE
        };
        match rx.recv_timeout(wait) {
            Ok(Msg::Track(l)) => {
                live = l;
                dirty = true;
                continue;
            }
            Ok(Msg::Card(c)) => {
                card = c;
                dirty = true;
                continue;
            }
            Ok(Msg::Enabled(on)) => {
                enabled = on;
                dirty = true;
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        dirty = false;

        let target = if enabled { live.as_ref().and_then(|l| Spec::build(l, &card)) } else { None };
        if target == shown && (enabled || client.is_none()) {
            failed = false;
            continue;
        }
        let was_failing = failed;
        failed = match &target {
            Some(spec) => show(&mut client, spec).is_err(),
            None => hide(&mut client, !enabled).is_err(),
        };
        if failed != was_failing {
            if failed {
                log::info!("Discord is not reachable; retrying every {} s", RETRY.as_secs());
            } else {
                log::info!("Discord presence is working");
            }
        }
        shown = if failed { None } else { target };
    }
}

#[cfg(not(target_os = "android"))]
fn show(client: &mut Option<DiscordIpcClient>, spec: &Spec) -> Result<(), ()> {
    let app_id = discord_app_id();
    let had_existing = client.is_some();
    if client.is_none() {
        let mut fresh = DiscordIpcClient::new(&app_id);
        if let Err(err) = fresh.connect() {
            log::debug!("Discord IPC connect failed: {err}");
            return Err(());
        }
        *client = Some(fresh);
    }
    let first_err = match client.as_mut().map(|c| c.set_activity(spec.activity())) {
        Some(Ok(())) => return Ok(()),
        Some(Err(err)) => Some(err),
        None => None,
    };
    if let Some(mut stale) = client.take() {
        let _ = stale.close();
    }
    if had_existing {
        // Discord may have restarted while Seaow Music was open: retry once immediately on a fresh IPC pipe.
        let mut fresh = DiscordIpcClient::new(&app_id);
        if fresh.connect().is_ok() {
            if fresh.set_activity(spec.activity()).is_ok() {
                *client = Some(fresh);
                return Ok(());
            }
            let _ = fresh.close();
        }
    }
    if let Some(err) = first_err {
        log::debug!("Discord IPC set_activity failed: {err}");
    }
    Err(())
}

/// Clears the activity; `disconnect` also closes the connection (setting turned off).
#[cfg(not(target_os = "android"))]
fn hide(client: &mut Option<DiscordIpcClient>, disconnect: bool) -> Result<(), ()> {
    let Some(c) = client.as_mut() else { return Ok(()) };
    let cleared = c.clear_activity();
    if cleared.is_err() || disconnect {
        let _ = c.close();
        *client = None;
    }
    cleared.map_err(|_| ())
}

#[tauri::command]
pub fn presence_update(
    caller: tauri::WebviewWindow,
    presence: State<'_, Presence>,
    track: Option<PresenceTrack>,
) -> Result<(), String> {
    crate::require_main_window(&caller)?;
    presence.set_track(track);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> PresenceTrack {
        PresenceTrack {
            id: Some("abc123".into()),
            title: "Song".into(),
            artist: "Artist".into(),
            album: Some("Album".into()),
            artist_id: Some("UCartist".into()),
            album_id: Some("MPREb_album".into()),
            cover: Some("https://lh3.googleusercontent.com/x".into()),
            duration: 200,
            position: 50,
            paused: false,
            labels: ButtonLabels { listen: "Listen".into(), album: "Album".into(), artist: "Artist page".into() },
        }
    }

    fn spec(t: PresenceTrack, card: &Card) -> Option<Spec> {
        Spec::build(&Live::at(t, 1_000_000), card)
    }

    #[test]
    fn the_default_card_is_title_artist_album_and_cover() {
        let s = spec(track(), &Card::default()).unwrap();
        assert_eq!((s.details.as_deref(), s.state.as_deref(), s.large_text.as_deref()), (Some("Song"), Some("Artist"), Some("Album")));
        assert_eq!(s.cover.as_deref(), Some("https://lh3.googleusercontent.com/x"));
        assert_eq!(s.status, Status::Details, "the member list shows the title");
        assert_eq!(s.cover_url.as_deref(), Some("https://music.youtube.com/watch?v=abc123"), "the artwork opens the song");
        assert_eq!(s.buttons.len(), 1);
        assert_eq!(s.buttons[0].1, "https://music.youtube.com/watch?v=abc123");
        assert!(Card::default().is_valid());
    }

    #[test]
    fn the_lines_cannot_be_changed_from_a_settings_file() {
        let edited = Card { status_line: "app".into(), line1: "album".into(), line2: "off".into(), line3: "off".into(), ..Card::default() }.fixed();
        assert_eq!(edited, Card::default());
    }

    #[test]
    fn lines_can_be_reordered() {
        let card = Card { line1: "artist".into(), line2: "artistAlbum".into(), line3: "title".into(), ..Card::default() };
        let s = spec(track(), &card).unwrap();
        assert_eq!(s.details.as_deref(), Some("Artist"));
        assert_eq!(s.state.as_deref(), Some("Artist \u{2014} Album"));
        assert_eq!(s.large_text.as_deref(), Some("Song"));
    }

    #[test]
    fn a_line_with_nothing_to_show_is_dropped_but_the_first_falls_back_to_the_title() {
        let mut t = track();
        t.album = None;
        let card = Card { line1: "album".into(), line2: "album".into(), ..Card::default() };
        let s = spec(t, &card).unwrap();
        assert_eq!(s.details.as_deref(), Some("Song"));
        assert_eq!(s.state, None);
    }

    #[test]
    fn the_third_line_and_the_cover_go_together() {
        let card = Card { cover: false, ..Card::default() };
        let s = spec(track(), &card).unwrap();
        assert_eq!((s.cover, s.large_text), (None, None));
    }

    #[test]
    fn the_status_line_follows_the_chosen_slot_when_it_has_text() {
        let card = Card { status_line: "line2".into(), ..Card::default() };
        assert_eq!(spec(track(), &card).unwrap().status, Status::State);
        let card = Card { status_line: "line2".into(), line2: "off".into(), ..Card::default() };
        assert_eq!(spec(track(), &card).unwrap().status, Status::App);
        let card = Card { status_line: "line1".into(), ..Card::default() };
        assert_eq!(spec(track(), &card).unwrap().status, Status::Details);
    }

    #[test]
    fn the_artwork_opens_the_song_unless_it_is_turned_off() {
        let s = spec(track(), &Card::default()).unwrap();
        assert_eq!(s.cover_url.as_deref(), Some("https://music.youtube.com/watch?v=abc123"));
        let off = spec(track(), &Card { link_cover: false, ..Card::default() }).unwrap();
        assert_eq!(off.cover_url, None);
        let no_cover = spec(track(), &Card { cover: false, ..Card::default() }).unwrap();
        assert_eq!(no_cover.cover_url, None, "no artwork, nothing to click");
    }


    #[test]
    fn buttons_are_two_at_most_distinct_and_need_their_link() {
        let card = Card { button1: "album".into(), button2: "artist".into(), ..Card::default() };
        let s = spec(track(), &card).unwrap();
        assert_eq!(s.buttons.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), ["Album", "Artist page"]);
        let same = Card { button1: "listen".into(), button2: "listen".into(), ..Card::default() };
        assert_eq!(spec(track(), &same).unwrap().buttons.len(), 1);
        let mut t = track();
        t.album_id = None;
        assert!(spec(t, &card).unwrap().buttons.iter().all(|b| b.0 != "Album"), "no album page, no album button");
    }

    #[test]
    fn timestamps_follow_the_position_and_stop_when_paused() {
        let s = spec(track(), &Card::default()).unwrap();
        assert_eq!(s.times, Some((1_000_000 - 50_000, Some(1_000_000 - 50_000 + 200_000))));
        let mut t = track();
        t.duration = 0;
        assert_eq!(spec(t, &Card::default()).unwrap().times, Some((950_000, None)));
        let mut t = track();
        t.position = 999;
        assert_eq!(spec(t, &Card::default()).unwrap().times.unwrap().0, 1_000_000 - 200_000, "never past the end");
        assert_eq!(spec(track(), &Card { timestamps: false, ..Card::default() }).unwrap().times, None);
    }

    #[test]
    fn pause_clears_the_card_unless_asked_to_keep_it() {
        let mut t = track();
        t.paused = true;
        assert!(spec(t, &Card::default()).is_none());
        let mut t = track();
        t.paused = true;
        let kept = spec(t, &Card { show_paused: true, ..Card::default() }).unwrap();
        assert_eq!(kept.times, None, "a bar left running would lie");
        assert!(kept.details.is_some());
    }

    #[test]
    fn hiding_the_details_says_nothing_about_the_track() {
        let s = spec(track(), &Card { hide_details: true, ..Card::default() }).unwrap();
        assert_eq!(s, Spec::default());
    }

    #[test]
    fn only_https_covers_and_clean_ids_are_kept() {
        let mut t = track();
        t.cover = Some("http://example.com/c.jpg".into());
        t.id = Some("a b?x=1".into());
        t.artist_id = Some("../evil".into());
        let s = spec(t, &Card::default()).unwrap();
        assert_eq!(s.cover, None);
        assert!(s.buttons.is_empty(), "no song link, no listen button");
    }

    #[test]
    fn texts_respect_discords_limits() {
        let mut t = track();
        t.title = "x".repeat(300);
        t.artist = "a".into();
        let s = spec(t, &Card::default()).unwrap();
        assert_eq!(s.details.as_deref().unwrap().chars().count(), 128);
        assert!(s.details.as_deref().unwrap().ends_with('\u{2026}'));
        assert_eq!(s.state.as_deref().unwrap().chars().count(), 2);
    }

    #[test]
    fn a_track_without_title_is_nothing() {
        let mut t = track();
        t.title = "  ".into();
        assert!(spec(t, &Card::default()).is_none());
    }

    #[test]
    fn unknown_values_make_a_card_invalid() {
        assert!(!Card { line2: "genre".into(), ..Card::default() }.is_valid());
        assert!(!Card { button2: "buy".into(), ..Card::default() }.is_valid());
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn discord_app_id_parser_validates_numeric_snowflakes() {
        assert_eq!(parse_discord_app_id(Some(" 1557817028159610880 ".into())).as_deref(), Some("1557817028159610880"));
        assert_eq!(parse_discord_app_id(Some("".into())), None);
        assert_eq!(parse_discord_app_id(Some("1234abc".into())), None);
        assert_eq!(parse_discord_app_id(None), None);
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn discord_app_id_falls_back_cleanly_to_default_when_unset() {
        assert_eq!(resolve_discord_app_id(None, None, None, None), DEFAULT_DISCORD_APP_ID);
        assert_eq!(resolve_discord_app_id(Some("bad".into()), None, Some("111222"), None), "111222");
        assert_eq!(resolve_discord_app_id(Some("999".into()), Some("888".into()), Some("777"), None), "999");
        assert_eq!(resolve_discord_app_id(None, Some("888".into()), Some("777"), None), "888");
        assert_eq!(resolve_discord_app_id(None, None, None, Some("666")), "666");
    }
}
