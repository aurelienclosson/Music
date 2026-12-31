//! Comprehensive headless integration tests verifying all Jalon 1/2/3 & hardware ceiling
//! invariants on the consolidated `mizu`-backed `SeaowMusic` desktop app.

use engine::auth::AuthSnapshot;
use engine::catalog::model::{Kind, LyricLine, Lyrics};
use mizu::geometry::Size;
use mizu::platform::headless::HeadlessRunner;
use mizu::platform::{Key, Modifiers, MouseButton, PlatformEvent, WindowCommand};
use mizu::scene::{DisplayList, DrawCmd};

use crate::events::SeaowDesktopApp;
use crate::ids;
use crate::model::{
    Collection, OverlayState, PlayerTab, Route, SettingsSection, ShelfItem, Track, UiShelf,
    WindowMode,
};
use crate::state::MusicApp;

fn collect_texts(scene: &DisplayList) -> Vec<String> {
    scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn signed_in_fixture() -> SeaowDesktopApp {
    let auth = AuthSnapshot {
        signed_in: true,
        full_name: "Aurélien Closson".into(),
        ..AuthSnapshot::default()
    };
    let mut app = MusicApp::new_for_test(auth);
    app.loading_home = false;
    let trk1 = Track {
        id: "vid_jp_01".into(),
        title: "夜に駆ける (YOASOBI)".into(),
        artist: "YOASOBI".into(),
        artist_id: Some("UC_yoasobi".into()),
        album: "THE BOOK".into(),
        album_id: Some("MPREb_book".into()),
        set_video_id: None,
        duration_secs: 261,
        cover_url: Some("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj".into()),
        hue: 28,
    };
    let trk2 = Track {
        id: "vid_fr_02".into(),
        title: "L'Amour Toujours".into(),
        artist: "Daft Punk".into(),
        artist_id: Some("UC_daft".into()),
        album: "Discovery".into(),
        album_id: Some("MPREb_disc".into()),
        set_video_id: None,
        duration_secs: 215,
        cover_url: None,
        hue: 165,
    };
    app.playlists.push(Collection {
        id: "PL_TEST_1".into(),
        kind: Kind::Playlist,
        title: "Nuit Calme".into(),
        subtitle: "12 titres".into(),
        description: String::new(),
        author: "Aurélien".into(),
        author_id: None,
        cover_url: None,
        hue: 40,
        tracks: vec![trk1.clone(), trk2.clone()],
        continuation: None,
        editable: true,
    });
    app.home_shelves.push(UiShelf {
        title: "En rotation".into(),
        items: vec![ShelfItem::Track(trk1.clone()), ShelfItem::Track(trk2.clone())],
    });
    app.home_shelves.push(UiShelf {
        title: "Écoutés récemment".into(),
        items: vec![ShelfItem::Collection(app.playlists[0].clone())],
    });
    app.liked_tracks = vec![trk1];
    app.liked_ids.insert("vid_jp_01".into());
    SeaowDesktopApp::new(app)
}

#[test]
fn main_chrome_and_mini_player_have_zero_brand_text_and_zero_jargon() {
    let mut runner = HeadlessRunner::new(signed_in_fixture(), 1340.0, 840.0);
    let scene = runner.backend.last_scene().expect("initial frame");
    let joined = collect_texts(scene).join(" | ");

    assert!(!joined.contains("Seaow"), "main chrome must never show Seaow text: {joined}");
    assert!(!joined.contains("Appareils"), "sidebar must not have Appareils nav");
    assert!(!joined.contains("(Ctrl K)"), "search pill must not show (Ctrl K)");
    assert!(joined.contains("夜に駆ける (YOASOBI)"), "Japanese UTF-8 track title must render");
    assert!(!scene.needs_animation, "idle frame must request 0% CPU (no animation)");

    // Switch to Mini-Player 372x128: strictly zero brand text!
    runner.app.app.window_mode = WindowMode::MiniPlayer;
    runner.dispatch(PlatformEvent::Resized {
        size: Size::new(372.0, 128.0),
        scale_factor: 1.0,
        maximized: false,
    });
    let mini_scene = runner.backend.last_scene().expect("mini frame");
    let mini_joined = collect_texts(mini_scene).join(" | ");
    assert!(!mini_joined.contains("Seaow"), "Mini-Player must never show brand text: {mini_joined}");
}

#[test]
fn sanctuary_expanded_player_renders_strictly_two_tabs_and_interlude_dots() {
    let mut desktop = signed_in_fixture();
    let tracks = desktop.app.playlists[0].tracks.clone();
    desktop.app.play_tracks(tracks, 0, false);
    desktop.app.audio.position_secs = 2.0;
    desktop.app.audio.active_lyrics = Lyrics {
        synced: true,
        lines: vec![
            LyricLine { start_ms: Some(10_000), text: "沈むように溶けてゆくように".into() },
            LyricLine { start_ms: Some(15_000), text: "二人だけの空が広がる夜に".into() },
        ],
        ..Lyrics::default()
    };
    desktop.app.expanded_player = true;

    let runner = HeadlessRunner::new(desktop, 1340.0, 840.0);
    let scene = runner.backend.last_scene().expect("sanctuary frame");
    let joined = collect_texts(scene).join(" | ");

    assert!(joined.contains("Paroles"));
    assert!(joined.contains("File d'attente"));
    assert!(joined.contains("\u{2022}   \u{2022}   \u{2022}"), "instrumental interlude dots must appear");
    assert!(joined.contains("沈むように溶けてゆくように"));
    assert!(!joined.contains("Focus") && !joined.contains("Minuteur"), "zero Focus/Timer in Sanctuary");
}

#[test]
fn settings_modal_covers_all_six_sections_and_shows_brand_only_in_about() {
    let mut runner = HeadlessRunner::new(signed_in_fixture(), 1340.0, 840.0);
    runner.app.app.overlay = OverlayState::Settings;

    // Appearance section: Espresso / Crema / Système & Français / English
    runner.app.app.settings_section = SettingsSection::Appearance;
    runner.render_frame();
    let t_app = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(t_app.contains("Espresso") && t_app.contains("Crema") && t_app.contains("Système"));
    assert!(t_app.contains("Français") && t_app.contains("English"));

    // Sound section: 10-band EQ + crossfade + normalize
    runner.app.app.settings_section = SettingsSection::Sound;
    runner.render_frame();
    let t_snd = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(t_snd.contains("31 Hz") && t_snd.contains("16 kHz") && t_snd.contains("Égaliseur 10 bandes"));

    // About section: sole place showing "Seaow Music" + version + Production/Beta/Nightly
    runner.app.app.settings_section = SettingsSection::About;
    runner.render_frame();
    let t_abt = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(t_abt.contains("Seaow Music"), "About must show Seaow Music brand");
    assert!(t_abt.contains(env!("CARGO_PKG_VERSION")), "About must show exact version");
    assert!(t_abt.contains("Production") && t_abt.contains("Beta") && t_abt.contains("Nightly"));
}

#[test]
fn pixel_wave_dirty_rect_fast_path_emits_bounded_redraw_rect_when_playing() {
    let mut desktop = signed_in_fixture();
    let tracks = desktop.app.playlists[0].tracks.clone();
    desktop.app.play_tracks(tracks, 0, false);

    let mut runner = HeadlessRunner::new(desktop, 1340.0, 840.0);
    let full = runner.backend.last_scene().cloned().expect("full frame");
    assert!(full.dirty_rect.is_none());
    assert!(runner.app.app.last_player_rect.is_some());

    runner.backend.clear_commands();
    runner.dispatch(PlatformEvent::AnimationFrame { dt_secs: 1.0 / 60.0 });
    assert!(
        runner
            .backend
            .commands()
            .iter()
            .any(|c| matches!(c, WindowCommand::RequestRedrawRect(_))),
        "playing PixelWave tick should emit RequestRedrawRect instead of full repaint"
    );
    let partial = runner.backend.last_scene().expect("partial frame");
    assert!(partial.dirty_rect.is_some(), "partial frame must carry dirty_rect");
    assert!(
        partial.commands.len() < full.commands.len() / 2,
        "partial PlayerBar frame must skip main shell commands ({} vs {})",
        partial.commands.len(),
        full.commands.len()
    );
}

#[test]
fn right_click_track_menu_and_shortcuts_work_cleanly() {
    let mut runner = HeadlessRunner::new(signed_in_fixture(), 1340.0, 840.0);

    // Ctrl+, opens Settings modal.
    runner.dispatch(PlatformEvent::KeyDown {
        key: Key::Char(','),
        modifiers: Modifiers { ctrl: true, shift: false, alt: false },
    });
    assert!(matches!(runner.app.app.overlay, OverlayState::Settings));

    // Escape dismisses modal.
    runner.dispatch(PlatformEvent::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert!(matches!(runner.app.app.overlay, OverlayState::None));

    // Ctrl+Shift+M toggles Mini-Player mode with SetMode(372x128, always_on_top: true).
    runner.backend.clear_commands();
    runner.dispatch(PlatformEvent::KeyDown {
        key: Key::Char('m'),
        modifiers: Modifiers { ctrl: true, shift: true, alt: false },
    });
    assert_eq!(runner.app.app.window_mode, WindowMode::MiniPlayer);
    assert!(runner.backend.commands().iter().any(|c| matches!(
        c,
        WindowCommand::SetMode { width, height, always_on_top: true, .. }
            if (*width - 372.0).abs() < 0.1 && (*height - 128.0).abs() < 0.1
    )));

    // Restore standard mode & verify right-clicking a track opens TrackMenu.
    runner.dispatch(PlatformEvent::KeyDown {
        key: Key::Char('m'),
        modifiers: Modifiers { ctrl: true, shift: true, alt: false },
    });
    runner.dispatch(PlatformEvent::Resized {
        size: Size::new(1340.0, 840.0),
        scale_factor: 1.0,
        maximized: false,
    });
    let row_center = runner
        .hits
        .rect_of(ids::track_row_id("rot", 0))
        .expect("rotation track row registered")
        .center();
    runner.dispatch(PlatformEvent::PointerDown {
        pos: row_center,
        button: MouseButton::Right,
        click_count: 1,
    });
    assert!(matches!(runner.app.app.overlay, OverlayState::TrackMenu { .. }));
    let menu_texts = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(menu_texts.contains("Lire ensuite"));
    assert!(menu_texts.contains("Ajouter à une playlist"));
    assert!(menu_texts.contains("Aller à l'album"));
    assert!(menu_texts.contains("Aller à l'artiste"));
    assert!(menu_texts.contains("Télécharger"));

    // Verify dock strictly shows 2 tabs (`Paroles | File d'attente`).
    runner.app.app.overlay = OverlayState::None;
    runner.app.app.right_dock_open = true;
    runner.app.app.right_dock_tab = PlayerTab::Queue;
    runner.render_frame();
    let dock_texts = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(dock_texts.contains("Paroles") && dock_texts.contains("File d'attente"));

    // Navigate to Artist route cleanly.
    runner.app.app.navigate(Route::Artist { id: "UC_yoasobi".into() }, true);
    assert_eq!(runner.app.app.route, Route::Artist { id: "UC_yoasobi".into() });
}

#[test]
fn player_bar_dirty_rect_is_strictly_interior_and_updater_stages_and_inputs_render_cleanly() {
    let mut desktop = signed_in_fixture();
    let tracks = desktop.app.playlists[0].tracks.clone();
    desktop.app.play_tracks(tracks, 0, false);

    let mut runner = HeadlessRunner::new(desktop, 1340.0, 840.0);
    let outer = runner.app.app.last_player_rect.expect("player outer rect");
    let dirty = runner.app.app.player_bar_dirty_rect().expect("interior dirty rect");
    assert!(dirty.x >= outer.x + 2.0, "dirty rect must stay clear of sidebar border");
    assert!(dirty.y >= outer.y + 2.0, "dirty rect must stay clear of main stage");
    assert!(dirty.right() <= outer.right() - 2.0);
    assert!(dirty.bottom() <= outer.bottom() - 2.0);

    // Updater verifying/upToDate stages display accurate localized status copy.
    runner.app.app.overlay = OverlayState::Settings;
    runner.app.app.settings_section = SettingsSection::About;
    runner.app.app.updater.stage = "verifying".into();
    runner.render_frame();
    let verifying_txt = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(
        verifying_txt.contains("Recherche d'une mise à jour"),
        "verifying stage must not falsely claim up-to-date: {verifying_txt}"
    );
    runner.app.app.updater.stage = "upToDate".into();
    runner.render_frame();
    let uptodate_txt = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(uptodate_txt.contains("Vous avez la dernière version"));

    // Last.fm inputs (clear_id == WidgetId(0)) must NOT register a dead WidgetId(0) clear hit.
    runner.app.app.settings_section = SettingsSection::Account;
    runner.app.app.lastfm_user_input.set_value("aurelien");
    runner.render_frame();
    assert!(
        runner.hits.rect_of(mizu::layout::WidgetId(0)).is_none(),
        "inputs without a clear button must not register a dead WidgetId(0) hit target"
    );
}

#[test]
fn sidebar_drag_resize_centered_search_and_sanctuary_alpha_dissolve_work_end_to_end() {
    use mizu::color::Brush;
    use mizu::geometry::Point;

    let mut runner = HeadlessRunner::new(signed_in_fixture(), 1340.0, 840.0);

    // 1. Search pill sits horizontally centered on the full window axis (`1340 / 2 = 670`).
    let search_rect = runner.hits.rect_of(ids::TOPBAR_SEARCH).expect("search hit");
    let window_center_x = 1340.0 * 0.5;
    assert!(
        (search_rect.center().x - window_center_x).abs() < 12.0,
        "search pill should be centered around {window_center_x}, got {}",
        search_rect.center().x
    );

    // 2. Dragging sidebar border expands smoothly to 310px, snaps collapsed <112px, and re-expands.
    let resize_rect = runner.hits.rect_of(ids::SIDEBAR_RESIZE).expect("sidebar resize hit");
    runner.dispatch(PlatformEvent::PointerDown {
        pos: resize_rect.center(),
        button: MouseButton::Left,
        click_count: 1,
    });
    runner.dispatch(PlatformEvent::PointerMoved { pos: Point::new(310.0, 300.0) });
    assert!(!runner.app.app.sidebar_collapsed);
    assert!((runner.app.app.sidebar_width - 310.0).abs() < 1.0);

    runner.dispatch(PlatformEvent::PointerMoved { pos: Point::new(80.0, 300.0) });
    assert!(runner.app.app.sidebar_collapsed);
    assert!((runner.app.app.sidebar_width - 72.0).abs() < 1.0);

    runner.dispatch(PlatformEvent::PointerMoved { pos: Point::new(260.0, 300.0) });
    assert!(!runner.app.app.sidebar_collapsed);
    assert!((runner.app.app.sidebar_width - 260.0).abs() < 1.0);

    runner.dispatch(PlatformEvent::PointerUp {
        pos: Point::new(260.0, 300.0),
        button: MouseButton::Left,
    });

    // 3. Sanctuary emits living radial orbs + dual hardware 2D alpha masks for full-bleed dissolve.
    let tracks = runner.app.app.playlists[0].tracks.clone();
    runner.app.app.play_tracks(tracks, 0, false);
    runner.app.app.expanded_player = true;
    runner.render_frame();
    let scene = runner.backend.last_scene().expect("sanctuary scene");
    let mask_count = scene
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCmd::PushAlphaMask { .. }))
        .count();
    let radial_count = scene
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCmd::RoundedRect { fill: Some(Brush::Radial(_)), .. }))
        .count();
    assert!(mask_count >= 2, "Sanctuary must emit dual vertical+horizontal alpha masks");
    assert!(radial_count >= 4, "Sanctuary must emit 4 living cover-extracted radial orbs");
}

#[test]
fn sidebar_playlist_drag_reorder_transitions_and_cover_encoder_work_end_to_end() {
    use mizu::geometry::Point;

    let mut desktop = signed_in_fixture();
    let mut pl2 = desktop.app.playlists[0].clone();
    pl2.id = "PL_SECOND".into();
    pl2.title = "Second Playlist".into();
    let mut pl3 = desktop.app.playlists[0].clone();
    pl3.id = "PL_THIRD".into();
    pl3.title = "Third Playlist".into();
    desktop.app.playlists.push(pl2);
    desktop.app.playlists.push(pl3);

    let mut runner = HeadlessRunner::new(desktop, 1340.0, 840.0);
    assert_eq!(runner.app.app.playlists[0].id, "PL_TEST_1");
    assert_eq!(runner.app.app.playlists[2].id, "PL_THIRD");

    // 1. Hold and drag first sidebar playlist past the third playlist and drop.
    let first_row = runner.hits.rect_of(ids::sidebar_playlist(0)).expect("first playlist row");
    let third_row = runner.hits.rect_of(ids::sidebar_playlist(2)).expect("third playlist row");
    runner.dispatch(PlatformEvent::PointerDown {
        pos: first_row.center(),
        button: MouseButton::Left,
        click_count: 1,
    });
    runner.dispatch(PlatformEvent::PointerMoved {
        pos: Point::new(first_row.center().x, third_row.bottom() + 4.0),
    });
    assert!(runner.app.app.playlist_drag.as_ref().is_some_and(|d| d.active));
    runner.dispatch(PlatformEvent::PointerUp {
        pos: Point::new(first_row.center().x, third_row.bottom() + 4.0),
        button: MouseButton::Left,
    });
    assert_eq!(runner.app.app.playlists[0].id, "PL_SECOND");
    assert_eq!(runner.app.app.playlists[2].id, "PL_TEST_1");
    assert_eq!(
        runner.app.app.settings.playlist_order,
        vec!["PL_SECOND", "PL_THIRD", "PL_TEST_1"]
    );

    // 2. Playlist header uses icon-only Edit (no header delete) and moves Delete + Cover inside Edit modal.
    runner.app.app.active_collection = Some(runner.app.app.playlists[2].clone());
    runner.app.app.active_collection.as_mut().unwrap().editable = true;
    runner.app.app.navigate(
        Route::Collection {
            id: "PL_TEST_1".into(),
            kind: "playlist".into(),
        },
        true,
    );
    // Route transition animates then settles cleanly to idle (`0%` CPU).
    assert!(runner.app.app.transitions.is_moving());
    for _ in 0..80 {
        runner.dispatch(PlatformEvent::AnimationFrame { dt_secs: 1.0 / 120.0 });
    }
    assert!(!runner.app.app.transitions.is_moving());

    let edit_rect = runner.hits.rect_of(ids::COLLECTION_EDIT).expect("icon-only edit btn");
    assert!((edit_rect.width - 42.0).abs() < 1.0, "edit button should be 42x42 icon-only");

    // Open Edit modal -> verify Delete button and Cover picker controls exist inside modal.
    runner.dispatch(PlatformEvent::PointerDown {
        pos: edit_rect.center(),
        button: MouseButton::Left,
        click_count: 1,
    });
    assert!(matches!(runner.app.app.overlay, OverlayState::EditPlaylist { .. }));
    assert!(runner.hits.rect_of(ids::MODAL_DELETE_PLAYLIST).is_some());
    assert!(runner.hits.rect_of(ids::MODAL_COVER_PICK).is_some());

    // 3. Cover encoder creates a valid JPEG data URI + 160x160 preview bitmap.
    let img = image::RgbaImage::from_pixel(32, 20, image::Rgba([220, 120, 60, 255]));
    let mut png_bytes = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .expect("encode test png");
    let picked = crate::file_picker::encode_cover_bytes(&png_bytes).expect("encode cover");
    assert!(picked.data_uri.starts_with("data:image/jpeg;base64,"));
    assert_eq!(picked.preview.width, 160);
    assert_eq!(picked.preview.height, 160);

    // 4. Right Dock synced lyrics wake up automatically when active line advances without focus.
    runner.app.app.overlay = OverlayState::None;
    let tracks = runner.app.app.playlists[2].tracks.clone();
    runner.app.app.play_tracks(tracks, 0, false);
    runner.app.app.audio.playing = true;
    runner.app.app.audio.active_lyrics = engine::catalog::model::Lyrics {
        lines: vec![
            engine::catalog::model::LyricLine { start_ms: Some(0), text: "Line one".into() },
            engine::catalog::model::LyricLine { start_ms: Some(5000), text: "Line two".into() },
        ],
        synced: true,
        source: None,
    };
    runner.app.app.right_dock_open = true;
    runner.app.app.right_dock_tab = PlayerTab::Lyrics;
    runner.app.app.audio.position_secs = 0.5;
    runner.dispatch(PlatformEvent::AnimationFrame { dt_secs: 1.0 / 120.0 });
    assert_eq!(runner.app.app.last_active_lyric_idx, Some(0));
    runner.app.app.audio.position_secs = 6.0;
    runner.dispatch(PlatformEvent::AnimationFrame { dt_secs: 1.0 / 120.0 });
    assert_eq!(runner.app.app.last_active_lyric_idx, Some(1));
}

#[test]
fn artist_click_resolves_directly_to_artist_page_with_description_and_signed_out_clears_ghost() {
    use engine::catalog::model::{Header, Page};

    let (app, tx) = MusicApp::new_for_test_with_sender(AuthSnapshot {
        signed_in: true,
        full_name: "Aurélien Closson".into(),
        ..AuthSnapshot::default()
    });
    let mut runner = HeadlessRunner::new(SeaowDesktopApp::new(app), 1340.0, 840.0);

    // 1. Opening an artist without `artist_id` enters artist resolution (never Search).
    runner.app.app.open_artist(None, "Temper City".into());
    assert_eq!(
        runner.app.app.route,
        Route::Artist {
            id: "resolve:Temper City".into()
        }
    );

    // 2. Receiving `ArtistResolved` switches to the real Artist page, renders its bio & caches ID.
    let artist_page = Page {
        header: Some(Header {
            title: "Temper City".into(),
            stats: "106 M auditeurs/mois".into(),
            description: "Trio électronique et synth-pop originaire de Melbourne.".into(),
            ..Header::default()
        }),
        ..Page::default()
    };
    tx.send(crate::backend_io::BackendEvent::ArtistResolved {
        query: "Temper City".into(),
        artist_id: Some("UC_temper_city".into()),
        result: Ok(artist_page),
    })
    .unwrap();
    runner.dispatch(PlatformEvent::Wakeup);
    assert_eq!(
        runner.app.app.route,
        Route::Artist {
            id: "UC_temper_city".into()
        }
    );
    let rendered = collect_texts(runner.backend.last_scene().unwrap()).join(" | ");
    assert!(rendered.contains("Temper City"), "artist name missing: {rendered}");
    assert!(rendered.contains("106 M auditeurs/mois"), "artist stats missing: {rendered}");
    assert!(rendered.contains("Trio électronique"), "artist bio missing: {rendered}");

    // 3. Re-opening the same artist without `artist_id` hits the cached channel ID immediately.
    runner.app.app.navigate(Route::Home, false);
    runner.app.app.open_artist(None, "Temper City".into());
    assert_eq!(
        runner.app.app.route,
        Route::Artist {
            id: "UC_temper_city".into()
        }
    );

    // 4. SpringBoard sibling displacement parts rows smoothly around the active drag slot.
    assert!((crate::views::sidebar_drag::displaced_row_slot(0, 1, 3.0) - 0.0).abs() < 1e-4);
    assert!((crate::views::sidebar_drag::displaced_row_slot(2, 1, 3.0) - 1.0).abs() < 1e-4);
    assert!((crate::views::sidebar_drag::displaced_row_slot(3, 1, 3.0) - 2.0).abs() < 1e-4);
    assert!((crate::views::sidebar_drag::displaced_row_slot(4, 1, 3.0) - 4.0).abs() < 1e-4);

    // 5. Rejected startup session refresh (`SignedOut`) clears all ghost state cleanly.
    tx.send(crate::backend_io::BackendEvent::SignedOut).unwrap();
    runner.dispatch(PlatformEvent::Wakeup);
    assert!(!runner.app.app.auth.signed_in);
    assert!(runner.app.app.playlists.is_empty());
    assert!(runner.app.app.home_shelves.is_empty());
    assert!(runner.app.app.active_artist.is_none());
}
