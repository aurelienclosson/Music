import 'package:flutter_test/flutter_test.dart';
import 'package:seaow_music/models/catalog.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/settings.dart';
import 'package:seaow_music/models/social.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/models/update_state.dart';
import 'package:seaow_music/l10n/seaow_strings.dart';

void main() {
  group('Domain models JSON round-trip and partial JSON safe defaults', () {
    test('TrackItem sanitizes Unicode spaces, synthesizes effectiveArtists, and defaults omitted keys', () {
      final minimal = TrackItem.fromJson(const <String, dynamic>{
        'id': 'vid1',
        'title': 'Écoute\u{202F}1\u{00A0}000\u{200B}',
        'artist': 'Riyu',
        'artistId': 'UC123',
      });

      expect(minimal.kind, CatalogItemKind.track);
      expect(minimal.isPlayable, isTrue);
      expect(minimal.title, 'Écoute 1 000');

      final explicitUnknown = TrackItem.fromJson(const <String, dynamic>{
        'kind': 'mystery_item',
        'id': 'unk1',
        'title': 'Unknown',
      });
      expect(explicitUnknown.kind, CatalogItemKind.other);
      expect(explicitUnknown.isPlayable, isFalse);
      expect(minimal.hasVideoClip, isFalse);
      expect(minimal.explicit, isFalse);
      expect(minimal.durationSeconds, 0);
      expect(minimal.artists, isEmpty);
      expect(minimal.effectiveArtists.length, 1);
      expect(minimal.effectiveArtists.first.name, 'Riyu');
      expect(minimal.effectiveArtists.first.id, 'UC123');

      final full = TrackItem.fromJson(const <String, dynamic>{
        'kind': 'track',
        'id': 'vid2',
        'title': 'Midnight Espresso',
        'subtitle': 'Single',
        'artist': 'Luna',
        'artistId': 'UC999',
        'album': 'Warm Brew',
        'albumId': 'MPREb_12345',
        'cover': 'https://lh3.googleusercontent.com/art',
        'duration': 215,
        'explicit': true,
        'hasVideoClip': true,
        'setVideoId': 'SET42',
      });
      final roundTrip = TrackItem.fromJson(full.toJson());
      expect(roundTrip, equals(full));
    });

    test('CatalogPage, SearchResults, LyricsData, and OfflineSnapshot round-trip cleanly', () {
      final emptyPage = CatalogPage.fromJson(const <String, dynamic>{});
      expect(emptyPage.isEmpty, isTrue);
      expect(emptyPage.tracks, isEmpty);
      expect(emptyPage.shelves, isEmpty);

      final page = CatalogPage.fromJson(<String, dynamic>{
        'header': <String, dynamic>{
          'title': 'Chill\u{202F}Mix',
          'subtitle': 'Riyu • 1\u{202F}506 titres',
          'inLibrary': true,
        },
        'tracks': <Map<String, dynamic>>[
          <String, dynamic>{'kind': 'track', 'id': 't1', 'title': 'Song A'},
        ],
        'shelves': <Map<String, dynamic>>[
          <String, dynamic>{
            'title': 'En rotation',
            'items': <Map<String, dynamic>>[
              <String, dynamic>{'kind': 'album', 'id': 'al1', 'title': 'Album 1'},
            ],
          },
        ],
        'continuation': 'tok_next',
      });
      expect(page.header?.title, 'Chill Mix');
      expect(page.header?.subtitle, 'Riyu • 1 506 titres');
      expect(page.shelves.first.entries.length, 1);
      expect(CatalogPage.fromJson(page.toJson()).continuation, 'tok_next');

      final offline = OfflineSnapshot.fromJson(const <String, dynamic>{});
      expect(offline.tracks, isEmpty);
      expect(offline.collections, isEmpty);
      expect(offline.totalBytes, 0);
    });

    test('AppSettings defaults closeToTray to false, serializes keepInTray, and parses bandsDb/bands/eqBands', () {
      final defaults = AppSettings.fromJson(const <String, dynamic>{});
      expect(defaults.closeToTray, isFalse);
      expect(defaults.themePreference, SeaowThemePreference.espresso);
      expect(defaults.locale, SeaowLocale.fr);
      expect(defaults.audio.bandsDb.length, 10);
      expect(defaults.audio.crossfadeSeconds, 4);
      expect(defaults.toJson()['keepInTray'], isFalse);

      // Verify bandsDb, bands, and eqBands aliases all clamp to [-12, +12]
      final fromBandsDb = AudioSettings.fromJson(<String, dynamic>{
        'bandsDb': <double>[99.0, -99.0, 3.5],
        'crossfadeSeconds': 50,
        'quality': 'low',
        'normalize': false,
      });
      expect(fromBandsDb.bandsDb.length, 10);
      expect(fromBandsDb.bandsDb[0], 12.0);
      expect(fromBandsDb.bandsDb[1], -12.0);
      expect(fromBandsDb.bandsDb[2], 3.5);
      expect(fromBandsDb.crossfadeSeconds, 12);
      expect(fromBandsDb.quality, StreamQuality.low);
      expect(fromBandsDb.normalize, isFalse);

      final fromEqBands = AudioSettings.fromJson(<String, dynamic>{
        'eqBands': <double>[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        'crossfadeEnabled': true,
        'loudnessNormalization': true,
      });
      expect(fromEqBands.bandsDb[9], 10.0);
      expect(fromEqBands.crossfade, isTrue);
      expect(fromEqBands.normalize, isTrue);

      final custom = AppSettings(
        themePreference: SeaowThemePreference.crema,
        locale: SeaowLocale.en,
        closeToTray: true,
        launchAtStartup: true,
        volume: 64,
      );
      final roundTrip = AppSettings.fromJson(custom.toJson());
      expect(roundTrip, equals(custom));
    });

    test('AudioOutputDevice sorts Bluetooth < Wired < Speaker and PlayerStateSnapshot clamps bounds', () {
      final sorted = AudioOutputDevice.sortedList(const <AudioOutputDevice>[
        AudioOutputDevice(
          id: 'spk',
          name: 'Phone Speaker',
          kind: AudioOutputKind.speaker,
          active: false,
        ),
        AudioOutputDevice(
          id: 'wired',
          name: 'USB-C Headphones',
          kind: AudioOutputKind.wired,
          active: false,
        ),
        AudioOutputDevice(
          id: 'bt_inactive',
          name: 'Zebra BT',
          kind: AudioOutputKind.bluetooth,
          active: false,
        ),
        AudioOutputDevice(
          id: 'bt_active',
          name: 'AirPods',
          kind: AudioOutputKind.bluetooth,
          active: true,
        ),
      ]);

      expect(sorted.map((d) => d.id).toList(), <String>[
        'bt_active',
        'bt_inactive',
        'wired',
        'spk',
      ]);

      final snapshot = PlayerStateSnapshot.fromNativeJson(<String, dynamic>{
        'queue': <Map<String, dynamic>>[
          <String, dynamic>{'id': 't1', 'title': 'A', 'duration': 120},
        ],
        'currentIndex': 99,
        'positionSeconds': 999.0,
        'durationSeconds': 120.0,
        'volume': 250,
      });
      expect(snapshot.currentIndex, 0);
      expect(snapshot.positionSeconds, 120.0);
      expect(snapshot.volume, 100);
      expect(snapshot.hasVideoClip, isFalse);
    });

    test('AuthSnapshot, Social, and UpdateState deserialize partial JSON cleanly', () {
      final auth = AuthSnapshot.fromJson(const <String, dynamic>{
        'signedIn': true,
        'fullName': 'Aurélien\u{202F}Closson',
        'plan': 'premium',
      });
      expect(auth.signedIn, isTrue);
      expect(auth.firstName, 'Aurélien');
      expect(auth.initials, 'AC');
      expect(auth.plan, SubscriptionPlan.premium);

      final availUpdate = UpdateState.fromJson(const <String, dynamic>{
        'stage': 'available',
        'availableUpdate': <String, dynamic>{
          'versionName': '2.4.1',
          'versionCode': 2040001,
          'releaseNotes': 'Bugfixes',
        },
      });
      expect(availUpdate.canStart, isTrue);
      expect(availUpdate.isVisibleBanner, isTrue);
      expect(availUpdate.availableVersion, '2.4.1');

      final downloading = availUpdate.copyWith(stage: UpdateStage.downloading);
      expect(downloading.canStart, isFalse);
      expect(downloading.isBusy, isTrue);

      final storeManaged = UpdateState.fromJson(const <String, dynamic>{
        'stage': 'available',
        'distributionFlavor': 'store',
      });
      expect(storeManaged.isStoreManaged, isTrue);
      expect(storeManaged.canStart, isFalse);
      expect(storeManaged.isVisibleBanner, isFalse);
    });

    test('ConnectPlaybackSnapshot round-trips repeat wire field and accepts repeatMode alias', () {
      const snapAll = ConnectPlaybackSnapshot(
        trackId: 't1',
        title: 'Espresso',
        artist: 'Luna',
        repeatMode: RepeatMode.all,
        shuffleMode: ShuffleMode.smart,
        positionSeconds: 42.5,
        durationSeconds: 180.0,
        volume: 85,
        queue: <TrackItem>[
          TrackItem(id: 't1', title: 'Espresso', artist: 'Luna'),
        ],
      );
      final encoded = snapAll.toJson();
      expect(encoded['repeat'], 'all');
      final decodedAll = ConnectPlaybackSnapshot.fromJson(encoded);
      expect(decodedAll.repeatMode, RepeatMode.all);
      expect(decodedAll.queue.single.kind, CatalogItemKind.track);
      expect(decodedAll.queue.single.isPlayable, isTrue);

      final decodedOne = ConnectPlaybackSnapshot.fromJson(const <String, dynamic>{
        'repeat': 'one',
      });
      expect(decodedOne.repeatMode, RepeatMode.one);

      final decodedAlias = ConnectPlaybackSnapshot.fromJson(const <String, dynamic>{
        'repeatMode': 'all',
      });
      expect(decodedAlias.repeatMode, RepeatMode.all);
    });

    test('All domain models survive hostile JSON types, NaN, and Infinity without throwing, preserving EQ band indices', () {
      expect(AudioSettings.bandFrequenciesHz, <int>[
        31,
        62,
        125,
        250,
        500,
        1000,
        2000,
        4000,
        8000,
        16000,
      ]);

      final eqWithNan = AudioSettings.fromJson(<String, dynamic>{
        'bandsDb': <Object?>[1.0, double.nan, 3.0, 'bad', double.infinity, -2.5],
        'crossfadeSeconds': double.nan,
      });
      expect(eqWithNan.bandsDb[0], 1.0);
      expect(eqWithNan.bandsDb[1], 0.0);
      expect(eqWithNan.bandsDb[2], 3.0);
      expect(eqWithNan.bandsDb[3], 0.0);
      expect(eqWithNan.bandsDb[4], 0.0);
      expect(eqWithNan.bandsDb[5], -2.5);
      expect(eqWithNan.crossfadeSeconds, 4);

      final eqBandNan = EqBand.fromJson(<String, dynamic>{
        'index': 'bad',
        'centerHz': double.nan,
        'gainDb': double.nan,
        'millibels': double.infinity,
      });
      expect(eqBandNan.index, 0);
      expect(eqBandNan.gainDb, 0.0);
      expect(eqBandNan.gainDb.isFinite, isTrue);

      final presetBad = EqPreset.fromJson(<String, dynamic>{
        'id': 'bass',
        'gainsDb': 'not_a_list',
      });
      expect(presetBad.gainsDb, isEmpty);
      final presetBadItems = EqPreset.fromJson(<String, dynamic>{
        'id': 'bass',
        'gainsDb': <Object?>['bad', double.nan, 4.5],
      });
      expect(presetBadItems.gainsDb, <double>[0.0, 0.0, 4.5]);

      final collapsedSettings = AppSettings(sidebarWidth: 68);
      expect(collapsedSettings.sidebarWidth, 68);

      final hostileScalars = <Object?>[
        'bad',
        double.nan,
        double.infinity,
        double.negativeInfinity,
        <String, dynamic>{},
        <Object>[],
      ];

      for (final bad in hostileScalars) {
        final track = TrackItem.fromJson(<String, dynamic>{'duration': bad});
        expect(track.durationSeconds, 0);
        expect(LyricLine.fromJson(<String, dynamic>{'startMs': bad}).startMs, isNull);
        final resolved = ResolvedAudioStream.fromJson(<String, dynamic>{
          'totalBytes': bad,
          'chunkSize': bad,
          'expiresAt': bad,
        });
        expect(resolved.totalBytes, isNull);
        expect(resolved.chunkSize, isNull);
        expect(resolved.expiresAt, isNull);

        final poll = DesktopAudioPollSnapshot.fromJson(<String, dynamic>{
          'positionSecs': bad,
          'durationSecs': bad,
          'volume': bad,
        });
        expect(poll.positionSeconds, 0.0);
        expect(poll.volume, 78);

        final playerSnap = PlayerStateSnapshot.fromNativeJson(<String, dynamic>{
          'currentIndex': bad,
          'positionSeconds': bad,
          'durationSeconds': bad,
          'sleepTimerRemainingSeconds': bad,
          'volume': bad,
        });
        expect(playerSnap.currentIndex, -1);
        expect(playerSnap.volume, 100);

        final loudness = LoudnessGain.fromJson(<String, dynamic>{
          'targetLufs': bad,
          'truePeakCeilingDb': bad,
          'gainDb': bad,
          'linearGain': bad,
        });
        expect(loudness.gainDb, 0.0);

        final cf = CrossfadePoint.fromJson(<String, dynamic>{
          'progress': bad,
          'elapsedSeconds': bad,
          'fadeOutGain': bad,
          'fadeInGain': bad,
        });
        expect(cf.fadeOutGain, 1.0);

        final appSettings = AppSettings.fromJson(<String, dynamic>{
          'sidebarWidth': bad,
          'volume': bad,
          'offlineStorageLimitMib': bad,
        });
        expect(appSettings.sidebarWidth, 244);
        expect(appSettings.volume, 78);

        final offTrack = OfflineTrack.fromJson(<String, dynamic>{
          'sizeBytes': bad,
          'downloadedAt': bad,
        });
        expect(offTrack.sizeBytes, 0);

        final offCol = OfflineCollection.fromJson(<String, dynamic>{
          'downloadedCount': bad,
          'totalCount': bad,
          'downloadedAt': bad,
          'lastSyncedAt': bad,
        });
        expect(offCol.downloadedCount, 0);

        final offSnap = OfflineSnapshot.fromJson(<String, dynamic>{
          'generation': bad,
          'revision': bad,
          'totalBytes': bad,
          'progress': <String, Object?>{'t1': bad},
        });
        expect(offSnap.generation, 0);
        expect(offSnap.progress, isEmpty);

        expect(AuthSnapshot.fromJson(<String, dynamic>{'sessionEpoch': bad}).sessionEpoch, 0);
        expect(SignOutResult.fromJson(<String, dynamic>{'sessionEpoch': bad}).sessionEpoch, 0);

        final connectSnap = ConnectPlaybackSnapshot.fromJson(<String, dynamic>{
          'hue': bad,
          'position': bad,
          'duration': bad,
          'volume': bad,
          'queueIndex': bad,
          'priorityCount': bad,
          'updatedAt': bad,
        });
        expect(connectSnap.positionSeconds, 0.0);
        expect(connectSnap.positionSeconds.isFinite, isTrue);
        expect(connectSnap.volume, 100);

        final dev = ConnectDevice.fromJson(<String, dynamic>{
          'createdAt': bad,
          'lastSeenAt': bad,
        });
        expect(dev.createdAt, isNull);

        expect(ConnectPairCreateResult.fromJson(<String, dynamic>{'expiresAt': bad, 'serverTime': bad}).expiresAt, 0);
        expect(ConnectPairClaimResult.fromJson(<String, dynamic>{'serverTime': bad}).serverTime, 0);
        expect(ConnectDevicesState.fromJson(<String, dynamic>{'serverTime': bad}).serverTime, 0);
        expect(LastFmStatus.fromJson(<String, dynamic>{'pendingScrobbles': bad}).pendingScrobbles, 0);

        final upd = UpdateState.fromJson(<String, dynamic>{
          'percent': bad,
          'gotBytes': bad,
          'totalBytes': bad,
          'availableVersionCode': bad,
        });
        expect(upd.percent, 0);
        expect(upd.availableVersionCode, isNull);
      }
    });
  });
}
