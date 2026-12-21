import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/catalog_controller.dart';
import 'package:seaow_music/state/library_controller.dart';

void main() {
  group('CatalogController F4-UI raw PL... title preservation, pagination, and search', () {
    test('Preserves real title/cover when header returns raw PL... ID and falls back to playlist_tracks', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('page', (args) {
        expect(args['id'], 'PLCsHQTaZQCjA');
        return <String, dynamic>{
          'header': <String, dynamic>{
            'title': 'PLCsHQTaZQCjA',
            'subtitle': '',
          },
          'tracks': const <Object>[],
          'shelves': const <Object>[],
          'continuation': 'page_2_tok',
        };
      });
      transport.registerHandler('playlist_tracks', (args) {
        expect(args['id'], 'PLCsHQTaZQCjA');
        return <Map<String, dynamic>>[
          <String, dynamic>{
            'kind': 'track',
            'id': 'trk_a',
            'title': 'Track Alpha',
            'artist': 'Artist One',
            'cover': 'https://lh3.googleusercontent.com/first_track_cover',
          },
        ];
      });
      transport.registerHandler('continue_page', (args) {
        expect(args['token'], 'page_2_tok');
        return <String, dynamic>{
          'tracks': <Map<String, dynamic>>[
            <String, dynamic>{
              'kind': 'track',
              'id': 'trk_b',
              'title': 'Track Beta',
              'artist': 'Artist Two',
            },
          ],
          'shelves': const <Object>[],
        };
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() {
        catalog.dispose();
        bridge.dispose();
      });

      await catalog.openCollection(
        id: 'VLVLPLCsHQTaZQCjA',
        kind: 'playlist',
        seedTitle: 'Mes favoris 2026',
        seedSubtitle: 'Riyu • 1\u{202F}506 titres',
      );

      final detail = catalog.activeCollection!;
      expect(detail.id, 'PLCsHQTaZQCjA');
      expect(detail.title, 'Mes favoris 2026');
      expect(detail.subtitle, 'Riyu • 1 506 titres');
      expect(detail.cover, 'https://lh3.googleusercontent.com/first_track_cover');
      expect(detail.tracks.length, 1);
      expect(detail.tracks.first.id, 'trk_a');

      await catalog.continueCollection();
      expect(catalog.activeCollection!.tracks.length, 2);
      expect(catalog.activeCollection!.tracks.last.id, 'trk_b');
      expect(catalog.activeCollection!.continuation, isNull);
    });

    test('Headerless/unseeded raw PL... collection displays localized fallback, never raw ID', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('page', (_) => <String, dynamic>{
        'header': <String, dynamic>{'title': 'VLPLCsHQTaZQCjA'},
        'tracks': const <Object>[],
        'shelves': const <Object>[],
      });

      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() {
        catalog.dispose();
        bridge.dispose();
      });

      await catalog.openCollection(id: 'PLCsHQTaZQCjA', kind: 'playlist');
      expect(catalog.activeCollection!.title, 'Playlist');

      await catalog.openCollection(id: 'OLAK5uy_999999999', kind: 'album');
      expect(catalog.activeCollection!.title, 'Album');
    });

    test('Search runs rerank and falls back gracefully to raw results on rerank error', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('search', (_) => <String, dynamic>{
        'entries': <Map<String, dynamic>>[
          <String, dynamic>{'kind': 'track', 'id': 's1', 'title': 'Song One'},
          <String, dynamic>{'kind': 'album', 'id': 'a1', 'title': 'Album One'},
        ],
      });
      transport.registerError(
        'taste_rerank_search',
        const SeaowCoreException(
          kind: SeaowCoreErrorKind.runtime,
          message: 'rerank unavailable',
        ),
      );

      final bridge = SeaowCoreBridge(transport: transport);
      final catalog = CatalogController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() {
        catalog.dispose();
        bridge.dispose();
      });

      await catalog.submitSearch('Daft Punk');
      expect(catalog.searchResults.entries.length, 2);
      expect(catalog.recentSearches, contains('Daft Punk'));

      catalog.setSearchFilter(SearchFilter.albums);
      expect(catalog.filteredSearchEntries.length, 1);
      expect(catalog.filteredSearchEntries.first.id, 'a1');
    });
  });

  group('LibraryController playlist CRUD, sort, and strict 2-step offline purge', () {
    test('Supports playlist CRUD, alphabetical sorting, and refuses unconfirmed purge_offline', () async {
      final transport = FakeCoreTransport();
      transport.registerHandler('library', (_) => <Map<String, dynamic>>[
        <String, dynamic>{'kind': 'playlist', 'id': 'pl_z', 'title': 'Zebra Mix'},
        <String, dynamic>{'kind': 'playlist', 'id': 'pl_a', 'title': 'Ambient'},
        <String, dynamic>{'kind': 'album', 'id': 'al_1', 'title': 'Warmth'},
      ]);
      transport.registerHandler('playlist_create', (_) => 'pl_new');
      transport.registerHandler('playlists_for', (_) => <Map<String, dynamic>>[
        <String, dynamic>{'id': 'pl_a', 'title': 'Ambient', 'contains': false},
      ]);

      final bridge = SeaowCoreBridge(transport: transport);
      final library = LibraryController(
        bridge: bridge,
        stringsProvider: () => SeaowStrings.of(SeaowLocale.fr),
      );
      addTearDown(() {
        library.dispose();
        bridge.dispose();
      });

      await library.refreshAll();
      expect(library.playlists.map((p) => p.id).toList(), <String>['pl_z', 'pl_a']);

      library.setSortMode(LibrarySortMode.alphabetical);
      expect(library.playlists.map((p) => p.id).toList(), <String>['pl_a', 'pl_z']);

      final created = await library.createPlaylist(
        title: 'Focus 2026',
        initialVideoId: 'trk1',
      );
      expect(created, 'pl_new');
      expect(library.playlists.any((p) => p.id == 'pl_new'), isTrue);

      await library.updatePlaylist(playlistId: 'pl_new', title: 'Focus Updated');
      expect(
        library.playlists.firstWhere((p) => p.id == 'pl_new').title,
        'Focus Updated',
      );

      await library.loadPlaylistsForTrack('trk1');
      await library.toggleTrackInPlaylist(
        playlistId: 'pl_a',
        videoId: 'trk1',
        add: true,
      );
      expect(library.pickerChoices.first.contains, isTrue);

      await library.deletePlaylist('pl_new');
      expect(library.playlists.any((p) => p.id == 'pl_new'), isFalse);

      // Strict 2-step purge_offline: calling confirm without request MUST NOT purge
      final premature = await library.confirmPurgeDownloads();
      expect(premature, isFalse);
      expect(transport.callsFor('purge_offline'), isEmpty);

      // Step 1 -> cancel -> confirm still refuses
      library.requestPurgeDownloads();
      expect(library.confirmPurgePending, isTrue);
      library.cancelPurgeDownloads();
      expect(library.confirmPurgePending, isFalse);
      expect(await library.confirmPurgeDownloads(), isFalse);
      expect(transport.callsFor('purge_offline'), isEmpty);

      // Step 1 -> Step 2 executes purge_offline once
      library.requestPurgeDownloads();
      expect(await library.confirmPurgeDownloads(), isTrue);
      expect(transport.callsFor('purge_offline').length, 1);

      // Like toggle works and records listening signal
      const track = TrackItem(id: 'trk_like', title: 'Liked One');
      expect(await library.toggleLike(track), isTrue);
      expect(library.isLiked('trk_like'), isTrue);
      expect(transport.callsFor('set_like').length, 1);
      expect(transport.callsFor('taste_record_signal').length, 1);
    });
  });
}
