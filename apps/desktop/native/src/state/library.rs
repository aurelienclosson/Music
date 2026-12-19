//! Desktop catalog, playlists, albums, artists, podcasts, liked songs, and `.seao` v2 offline
//! state backed by `seaowcore::catalog` and `seaowcore::offline`.

use seaowcore::catalog::model::Kind;
use seaowcore::offline::seao;

use super::player::{build_synced_lyrics, TrackItem};
use crate::theme::CoverPaletteSamples;

/// Album, Playlist, or Podcast collection card displayed in Home, Explore, Library, and Sidebar.
#[derive(Debug, Clone)]
pub struct CollectionCard {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub hue: u16,
    pub cover_override: Option<CoverPaletteSamples>,
    pub tracks: Vec<TrackItem>,
}

impl CollectionCard {
    pub fn cover_samples(&self) -> CoverPaletteSamples {
        self.cover_override
            .unwrap_or_else(|| CoverPaletteSamples::from_hue(self.hue))
    }
}

/// Artist profile page model.
#[derive(Debug, Clone)]
pub struct ArtistProfile {
    pub id: String,
    pub name: String,
    pub subscribers_label: String,
    pub bio: String,
    pub hue: u16,
    pub top_tracks: Vec<TrackItem>,
}

/// Ranked chart entry in the `Explore` view.
#[derive(Debug, Clone)]
pub struct ChartEntry {
    pub rank: u8,
    pub delta: i8,
    pub track: TrackItem,
}

/// Complete in-memory library & editorial catalog state for the Desktop v3 interface.
#[derive(Debug, Clone)]
pub struct LibraryState {
    pub hero_spotlight: CollectionCard,
    pub playlists: Vec<CollectionCard>,
    pub albums: Vec<CollectionCard>,
    pub podcasts: Vec<CollectionCard>,
    pub artists: Vec<ArtistProfile>,
    pub on_rotation: Vec<TrackItem>,
    pub recently_played: Vec<CollectionCard>,
    pub explore_spotlights: Vec<CollectionCard>,
    pub explore_charts: Vec<ChartEntry>,
    pub liked_ids: Vec<String>,
    pub playlist_saved_ids: Vec<String>,
    pub downloaded_ids: Vec<String>,
    /// Validated `.seao` v2 AEAD chunk size (`64 KiB`, `seaowcore::offline::seao`).
    pub offline_chunk_bytes: u32,
}

struct TrackSeed<'a> {
    id: &'a str,
    title: &'a str,
    artist: &'a str,
    artist_id: &'a str,
    album: &'a str,
    album_id: &'a str,
    duration_secs: u32,
    hue: u16,
    cover_override: Option<CoverPaletteSamples>,
    has_video_clip: bool,
    lyric_lines: &'a [&'a str],
}

fn make_track(seed: TrackSeed<'_>) -> TrackItem {
    TrackItem {
        id: seed.id.into(),
        title: seed.title.into(),
        artist: seed.artist.into(),
        artist_id: seed.artist_id.into(),
        album: seed.album.into(),
        album_id: seed.album_id.into(),
        duration_secs: seed.duration_secs,
        hue: seed.hue,
        cover_override: seed.cover_override,
        explicit: false,
        has_video_clip: seed.has_video_clip,
        stream_url: None,
        lyrics: build_synced_lyrics(seed.lyric_lines, seed.duration_secs),
    }
}

impl Default for LibraryState {
    fn default() -> Self {
        let silver_cover = Some(CoverPaletteSamples::uniform([205, 208, 212]));

        let t1 = make_track(TrackSeed {
            id: "trk_horizon_01",
            title: "Lueur Minuit",
            artist: "Aster",
            artist_id: "art_aster",
            album: "Horizon Nocturne",
            album_id: "alb_horizon",
            duration_secs: 218,
            hue: 346,
            cover_override: None,
            has_video_clip: true,
            lyric_lines: &[
                "Sous la verri\u{00e8}re calme les ondes s'\u{00e9}veillent",
                "Un sillage pourpre traverse l'obscurit\u{00e9}",
                "Chaque pulsation respire dans le silence",
                "L'horizon s'ouvre avant les premi\u{00e8}res lueurs",
                "Nous restons suspendus au bord du jour",
            ],
        });
        let t2 = make_track(TrackSeed {
            id: "trk_silver_02",
            title: "Ciel d'Argent",
            artist: "Nova",
            artist_id: "art_nova",
            album: "Miroir Polaire",
            album_id: "alb_silver",
            duration_secs: 196,
            hue: 210,
            cover_override: silver_cover,
            has_video_clip: true,
            lyric_lines: &[
                "Lumiere d'argent sur la brume claire",
                "Le givre dessine des lignes sans ombre",
                "Tout devient lisible dans l'\u{00e9}clat d'hiver",
                "Un cristal pur r\u{00e9}pond \u{00e0} l'\u{00e9}cho lointain",
            ],
        });
        let t3 = make_track(TrackSeed {
            id: "trk_maree_03",
            title: "Sillage Cobalt",
            artist: "Lune",
            artist_id: "art_lune",
            album: "Mar\u{00e9}es Hautes",
            album_id: "alb_marees",
            duration_secs: 242,
            hue: 224,
            cover_override: None,
            has_video_clip: false,
            lyric_lines: &[
                "Les courants profonds glissent sous la houle",
                "Deux phares lointains marquent la travers\u{00e9}e",
                "Le vent retient son souffle sur la falaise",
                "Jusqu'\u{00e0} l'aube bleue qui efface la rive",
            ],
        });
        let t4 = make_track(TrackSeed {
            id: "trk_quartz_04",
            title: "Vertige Velours",
            artist: "Orion",
            artist_id: "art_orion",
            album: "\u{00c9}tincelles",
            album_id: "alb_etincelles",
            duration_secs: 205,
            hue: 28,
            cover_override: None,
            has_video_clip: true,
            lyric_lines: &[
                "Une braise douce danse dans l'air ti\u{00e8}de",
                "Les cordes vibrent comme un souvenir proche",
                "Plus rien ne presse quand la nuit s'apaise",
            ],
        });
        let t5 = make_track(TrackSeed {
            id: "trk_derive_05",
            title: "Aube Magn\u{00e9}tique",
            artist: "Kalia",
            artist_id: "art_kalia",
            album: "Lignes de Fuite",
            album_id: "alb_lignes",
            duration_secs: 231,
            hue: 164,
            cover_override: None,
            has_video_clip: false,
            lyric_lines: &[
                "Les rails brillent sous la pluie fine",
                "Un accord grave traverse la ville endormie",
                "Chaque carrefour ouvre un nouveau rivage",
            ],
        });
        let t6 = make_track(TrackSeed {
            id: "trk_mirage_06",
            title: "Satellite Rouge",
            artist: "Sable",
            artist_id: "art_sable",
            album: "D\u{00e9}sert Rouge",
            album_id: "alb_desert",
            duration_secs: 189,
            hue: 12,
            cover_override: None,
            has_video_clip: true,
            lyric_lines: &[
                "Au-dessus des dunes le ciel vire au carmin",
                "Une orbite lente guide nos pas tranquilles",
                "Le silence porte plus loin que le vent",
            ],
        });

        let all_tracks = vec![
            t1.clone(),
            t2.clone(),
            t3.clone(),
            t4.clone(),
            t5.clone(),
            t6.clone(),
        ];

        let hero_spotlight = CollectionCard {
            id: "alb_horizon".into(),
            kind: Kind::Album,
            title: "Horizon Nocturne".into(),
            subtitle: "Editorial Spotlight \u{2022} Spatial Mastering".into(),
            author: "Aster".into(),
            hue: 346,
            cover_override: None,
            tracks: vec![t1.clone(), t4.clone(), t6.clone()],
        };

        let silver_album = CollectionCard {
            id: "alb_silver".into(),
            kind: Kind::Album,
            title: "Miroir Polaire".into(),
            subtitle: "Album \u{2022} Nova".into(),
            author: "Nova".into(),
            hue: 210,
            cover_override: silver_cover,
            tracks: vec![t2.clone(), t3.clone()],
        };

        let marees_album = CollectionCard {
            id: "alb_marees".into(),
            kind: Kind::Album,
            title: "Mar\u{00e9}es Hautes".into(),
            subtitle: "Album \u{2022} Lune".into(),
            author: "Lune".into(),
            hue: 224,
            cover_override: None,
            tracks: vec![t3.clone(), t5.clone()],
        };

        let etincelles_album = CollectionCard {
            id: "alb_etincelles".into(),
            kind: Kind::Album,
            title: "\u{00c9}tincelles".into(),
            subtitle: "Album \u{2022} Orion".into(),
            author: "Orion".into(),
            hue: 28,
            cover_override: None,
            tracks: vec![t4.clone(), t1.clone()],
        };

        let playlists = vec![
            CollectionCard {
                id: "pl_on_repeat".into(),
                kind: Kind::Playlist,
                title: "En boucle".into(),
                subtitle: "18 tracks \u{2022} Updated today".into(),
                author: "Personal Mix".into(),
                hue: 345,
                cover_override: None,
                tracks: all_tracks.clone(),
            },
            CollectionCard {
                id: "pl_nuits_blanches".into(),
                kind: Kind::Playlist,
                title: "Nuits blanches".into(),
                subtitle: "24 tracks \u{2022} Ambient & Synth".into(),
                author: "Editorial".into(),
                hue: 228,
                cover_override: None,
                tracks: vec![t1.clone(), t3.clone(), t5.clone()],
            },
            CollectionCard {
                id: "pl_verre_argent".into(),
                kind: Kind::Playlist,
                title: "Verre & Argent".into(),
                subtitle: "14 tracks \u{2022} Acoustic Clarity".into(),
                author: "Editorial".into(),
                hue: 205,
                cover_override: silver_cover,
                tracks: vec![t2.clone(), t4.clone()],
            },
            CollectionCard {
                id: "pl_route_66".into(),
                kind: Kind::Playlist,
                title: "Grandes Lignes".into(),
                subtitle: "32 tracks \u{2022} Night Drive".into(),
                author: "Personal Mix".into(),
                hue: 18,
                cover_override: None,
                tracks: vec![t6.clone(), t4.clone(), t1.clone()],
            },
        ];

        let podcasts = vec![
            CollectionCard {
                id: "pod_ondes".into(),
                kind: Kind::Podcast,
                title: "Ondes & Architecture".into(),
                subtitle: "Weekly \u{2022} Acoustic Design".into(),
                author: "Atelier Sonore".into(),
                hue: 172,
                cover_override: None,
                tracks: vec![t5.clone()],
            },
            CollectionCard {
                id: "pod_frequences".into(),
                kind: Kind::Podcast,
                title: "Fr\u{00e9}quences Libres".into(),
                subtitle: "Interviews \u{2022} Mastering Craft".into(),
                author: "Claire V.".into(),
                hue: 268,
                cover_override: None,
                tracks: vec![t3.clone()],
            },
        ];

        let artists = vec![
            ArtistProfile {
                id: "art_aster".into(),
                name: "Aster".into(),
                subscribers_label: "412K listeners".into(),
                bio: "French electronic composer blending warm analog tape loops with nocturnal strings.".into(),
                hue: 346,
                top_tracks: vec![t1.clone(), t4.clone()],
            },
            ArtistProfile {
                id: "art_nova".into(),
                name: "Nova".into(),
                subscribers_label: "295K listeners".into(),
                bio: "Minimalist northern duo crafting crystalline piano and silver-toned modular textures.".into(),
                hue: 210,
                top_tracks: vec![t2.clone(), t3.clone()],
            },
            ArtistProfile {
                id: "art_lune".into(),
                name: "Lune".into(),
                subscribers_label: "530K listeners".into(),
                bio: "Deep oceanic synthwave and wide-stage percussive atmospheres.".into(),
                hue: 224,
                top_tracks: vec![t3.clone(), t5.clone()],
            },
        ];

        let recently_played = vec![
            hero_spotlight.clone(),
            silver_album.clone(),
            playlists[0].clone(),
            marees_album.clone(),
        ];

        let explore_spotlights = vec![
            silver_album.clone(),
            playlists[1].clone(),
            etincelles_album.clone(),
        ];

        let explore_charts = vec![
            ChartEntry {
                rank: 1,
                delta: 2,
                track: t1.clone(),
            },
            ChartEntry {
                rank: 2,
                delta: 1,
                track: t2.clone(),
            },
            ChartEntry {
                rank: 3,
                delta: -1,
                track: t3.clone(),
            },
            ChartEntry {
                rank: 4,
                delta: 0,
                track: t4.clone(),
            },
            ChartEntry {
                rank: 5,
                delta: 3,
                track: t6.clone(),
            },
        ];

        let offline_chunk_bytes = if seao::SEAO_MAGIC.starts_with(b"SEAO") {
            seao::SEAO_CHUNK_SIZE
        } else {
            65_536
        };

        Self {
            hero_spotlight: hero_spotlight.clone(),
            playlists,
            albums: vec![hero_spotlight, silver_album, marees_album, etincelles_album],
            podcasts,
            artists,
            on_rotation: all_tracks,
            recently_played,
            explore_spotlights,
            explore_charts,
            liked_ids: vec![t1.id.clone(), t2.id.clone(), t3.id.clone()],
            playlist_saved_ids: vec![t1.id.clone(), t2.id.clone()],
            downloaded_ids: vec![t1.id.clone(), t3.id.clone()],
            offline_chunk_bytes,
        }
    }
}

impl LibraryState {
    pub fn is_liked(&self, track_id: &str) -> bool {
        self.liked_ids.iter().any(|id| id == track_id)
    }

    pub fn toggle_like(&mut self, track_id: &str) -> bool {
        if let Some(pos) = self.liked_ids.iter().position(|id| id == track_id) {
            self.liked_ids.remove(pos);
            false
        } else {
            self.liked_ids.insert(0, track_id.to_owned());
            true
        }
    }

    pub fn is_in_playlist(&self, track_id: &str) -> bool {
        self.playlist_saved_ids.iter().any(|id| id == track_id)
    }

    pub fn toggle_playlist_save(&mut self, track_id: &str) -> bool {
        if let Some(pos) = self.playlist_saved_ids.iter().position(|id| id == track_id) {
            self.playlist_saved_ids.remove(pos);
            false
        } else {
            self.playlist_saved_ids.push(track_id.to_owned());
            true
        }
    }

    pub fn is_downloaded(&self, track_id: &str) -> bool {
        self.downloaded_ids.iter().any(|id| id == track_id)
    }

    pub fn toggle_offline_download(&mut self, track_id: &str) -> bool {
        let _chunk = self.offline_chunk_bytes;
        if let Some(pos) = self.downloaded_ids.iter().position(|id| id == track_id) {
            self.downloaded_ids.remove(pos);
            false
        } else {
            self.downloaded_ids.push(track_id.to_owned());
            true
        }
    }

    pub fn purge_offline(&mut self) {
        self.downloaded_ids.clear();
    }

    pub fn liked_tracks(&self) -> Vec<TrackItem> {
        self.on_rotation
            .iter()
            .filter(|t| self.is_liked(&t.id))
            .cloned()
            .collect()
    }

    pub fn offline_tracks(&self) -> Vec<TrackItem> {
        self.on_rotation
            .iter()
            .filter(|t| self.is_downloaded(&t.id))
            .cloned()
            .collect()
    }

    pub fn find_track(&self, track_id: &str) -> Option<TrackItem> {
        self.on_rotation.iter().find(|t| t.id == track_id).cloned()
    }

    pub fn find_collection(&self, id: &str) -> Option<CollectionCard> {
        self.playlists
            .iter()
            .chain(self.albums.iter())
            .chain(self.podcasts.iter())
            .find(|c| c.id == id)
            .cloned()
    }

    pub fn find_artist(&self, id: &str) -> Option<ArtistProfile> {
        self.artists.iter().find(|a| a.id == id).cloned()
    }

    pub fn search_tracks(&self, query: &str) -> Vec<TrackItem> {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return self.on_rotation.clone();
        }
        self.on_rotation
            .iter()
            .filter(|t| {
                t.title.to_ascii_lowercase().contains(&q)
                    || t.artist.to_ascii_lowercase().contains(&q)
                    || t.album.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect()
    }
}
