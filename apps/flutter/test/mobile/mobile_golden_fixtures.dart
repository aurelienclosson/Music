import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' hide RepeatMode;
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/mobile/mobile_shell_entry.dart';
import 'package:seaow_music/models/player_state.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/state/player_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';
import 'package:seaow_music/theme/seaow_typography.dart';

bool _mobileGoldenFontsLoaded = false;

/// Loads all four bundled static Google Sans TTF weights into Skia for goldens.
Future<void> ensureMobileGoldenFontsLoaded() async {
  if (_mobileGoldenFontsLoaded) {
    return;
  }
  final loader = FontLoader(SeaowTypography.fontFamily);
  for (final name in const <String>[
    'google_sans_regular.ttf',
    'google_sans_medium.ttf',
    'google_sans_semibold.ttf',
    'google_sans_bold.ttf',
  ]) {
    final direct = File('assets/fonts/$name');
    final file = direct.existsSync()
        ? direct
        : File('apps/flutter/assets/fonts/$name');
    final bytes = await file.readAsBytes();
    loader.addFont(Future<ByteData>.value(ByteData.sublistView(bytes)));
  }
  await loader.load();
  _mobileGoldenFontsLoaded = true;
}

/// Pure-RAM procedural Retina PNG cover atlas served via `seao://` URIs.
Map<String, String> buildMobileGoldenCoverAtlas() {
  return <String, String>{
    'qa_cover_moon': _encodeProceduralPng(
      top: const <int>[116, 134, 174],
      bottom: const <int>[154, 146, 166],
      orbColor: const <int>[248, 212, 224],
      orbCenterX: 0.50,
      orbCenterY: 0.42,
      orbRadius: 0.30,
      wave: false,
    ),
    'qa_cover_sunset': _encodeProceduralPng(
      top: const <int>[214, 114, 72],
      bottom: const <int>[92, 54, 46],
      orbColor: const <int>[250, 198, 126],
      orbCenterX: 0.54,
      orbCenterY: 0.48,
      orbRadius: 0.32,
      wave: false,
    ),
    'qa_cover_mist': _encodeProceduralPng(
      top: const <int>[208, 220, 226],
      bottom: const <int>[114, 152, 160],
      orbColor: const <int>[240, 246, 248],
      orbCenterX: 0.50,
      orbCenterY: 0.30,
      orbRadius: 0.40,
      wave: false,
    ),
    'qa_cover_wave': _encodeProceduralPng(
      top: const <int>[46, 56, 108],
      bottom: const <int>[42, 34, 68],
      orbColor: const <int>[132, 214, 248],
      orbCenterX: 0.56,
      orbCenterY: 0.46,
      orbRadius: 0.34,
      wave: true,
    ),
    'qa_cover_rain': _encodeProceduralPng(
      top: const <int>[64, 78, 96],
      bottom: const <int>[48, 42, 52],
      orbColor: const <int>[228, 126, 144],
      orbCenterX: 0.48,
      orbCenterY: 0.46,
      orbRadius: 0.28,
      wave: true,
    ),
    'qa_cover_dunes': _encodeProceduralPng(
      top: const <int>[162, 126, 152],
      bottom: const <int>[118, 86, 68],
      orbColor: const <int>[242, 194, 144],
      orbCenterX: 0.58,
      orbCenterY: 0.58,
      orbRadius: 0.38,
      wave: true,
    ),
  };
}

List<Map<String, dynamic>> _goldenTracksJson() => <Map<String, dynamic>>[
  <String, dynamic>{
    'kind': 'track',
    'id': 'trk_origami',
    'title': 'Origami Master',
    'artist': 'Brandon Fiechter',
    'artistId': 'UC_brandon',
    'album': 'Sakura Skies',
    'albumId': 'MPREb_sakura',
    'cover': 'seao://qa_cover_moon',
    'duration': 321,
    'hasVideoClip': true,
    'isLiked': true,
    'isOffline': true,
  },
  <String, dynamic>{
    'kind': 'track',
    'id': 'trk_snap',
    'title': 'SNAP',
    'artist': 'Rosa Linn',
    'artistId': 'UC_rosa',
    'album': 'SNAP',
    'albumId': 'MPREb_snap',
    'cover': 'seao://qa_cover_sunset',
    'duration': 179,
    'isLiked': true,
    'isOffline': true,
  },
  <String, dynamic>{
    'kind': 'track',
    'id': 'trk_hold',
    'title': 'Hold My Hand',
    'artist': 'Lady Gaga',
    'artistId': 'UC_gaga',
    'album': 'Horizon',
    'albumId': 'MPREb_mist',
    'cover': 'seao://qa_cover_mist',
    'duration': 225,
  },
  <String, dynamic>{
    'kind': 'track',
    'id': 'trk_echo',
    'title': 'Midnight Echo',
    'artist': 'Koda',
    'artistId': 'UC_koda',
    'album': 'Nocturnes',
    'albumId': 'MPREb_wave',
    'cover': 'seao://qa_cover_wave',
    'duration': 252,
    'isOffline': true,
  },
  <String, dynamic>{
    'kind': 'track',
    'id': 'trk_dunes',
    'title': 'Golden Hour',
    'artist': 'JVKE',
    'artistId': 'UC_jvke',
    'album': 'Warm Dusk',
    'albumId': 'MPREb_dunes',
    'cover': 'seao://qa_cover_dunes',
    'duration': 209,
  },
];

/// Creates a rich hermetic mobile [AppController] with zero network requests.
Future<AppController> createMobileGoldenApp({
  required SeaowThemePreference theme,
  bool signedIn = true,
  bool preloadPlayback = true,
  bool generatePairCode = false,
}) async {
  final coverAtlas = buildMobileGoldenCoverAtlas();
  final tracksJson = _goldenTracksJson();
  final transport = FakeCoreTransport();

  transport.registerHandler('read_offline_cover', (Map<String, dynamic> args) {
    final key = (args['coverUrl']?.toString() ?? '').replaceFirst('seao://', '');
    return <String, dynamic>{
      'bytesBase64': coverAtlas[key] ?? coverAtlas['qa_cover_moon']!,
      'mimeType': 'image/png',
    };
  });

  transport.registerHandler(
    'auth_snapshot',
    (_) => <String, dynamic>{
      'signedIn': signedIn,
      'accountId': signedIn ? 'acc_aurelien' : null,
      'fullName': signedIn ? 'Aurélien Closson' : '',
      'handle': signedIn ? '@aurelien' : null,
      'plan': signedIn ? 'premium' : 'unknown',
      'sessionEpoch': 1,
    },
  );

  transport.registerHandler(
    'home',
    (_) => <String, dynamic>{
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': 'Écoutés récemment',
          'entries': <Map<String, dynamic>>[
            <String, dynamic>{
              'kind': 'playlist',
              'id': 'PL_nuit_calme',
              'title': 'Nuit calme',
              'subtitle': '24 titres',
              'cover': 'seao://qa_cover_moon',
            },
            <String, dynamic>{
              'kind': 'album',
              'id': 'MPREb_sunset',
              'title': 'Sunset Roast',
              'subtitle': 'Rosa Linn',
              'cover': 'seao://qa_cover_sunset',
            },
            <String, dynamic>{
              'kind': 'album',
              'id': 'MPREb_mist',
              'title': 'Morning Mist',
              'subtitle': 'Koda',
              'cover': 'seao://qa_cover_mist',
            },
          ],
        },
        <String, dynamic>{
          'title': 'Vos ambiances',
          'entries': <Map<String, dynamic>>[
            <String, dynamic>{
              'kind': 'playlist',
              'id': 'PL_dunes',
              'title': 'Sables dorés',
              'subtitle': '18 titres',
              'cover': 'seao://qa_cover_dunes',
            },
            <String, dynamic>{
              'kind': 'playlist',
              'id': 'PL_rain',
              'title': 'Pluie sur Tokyo',
              'subtitle': '32 titres',
              'cover': 'seao://qa_cover_rain',
            },
          ],
        },
      ],
    },
  );

  transport.registerHandler('taste_for_you_now', (_) => tracksJson);

  transport.registerHandler(
    'browse',
    (_) => <String, dynamic>{
      'header': const <String, dynamic>{'title': 'Tendances'},
      'tracks': tracksJson,
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': 'À découvrir',
          'entries': <Map<String, dynamic>>[
            <String, dynamic>{
              'kind': 'album',
              'id': 'MPREb_wave',
              'title': 'Nocturnes',
              'subtitle': 'Koda',
              'cover': 'seao://qa_cover_wave',
            },
            <String, dynamic>{
              'kind': 'album',
              'id': 'MPREb_dunes',
              'title': 'Warm Dusk',
              'subtitle': 'JVKE',
              'cover': 'seao://qa_cover_dunes',
            },
          ],
        },
      ],
    },
  );

  transport.registerHandler(
    'library',
    (_) => <Map<String, dynamic>>[
      <String, dynamic>{
        'kind': 'playlist',
        'id': 'PL_nuit_calme',
        'title': 'Nuit calme',
        'subtitle': '24 titres',
        'cover': 'seao://qa_cover_moon',
      },
      <String, dynamic>{
        'kind': 'playlist',
        'id': 'PL_espresso',
        'title': 'Espresso Focus',
        'subtitle': '16 titres',
        'cover': 'seao://qa_cover_sunset',
      },
      <String, dynamic>{
        'kind': 'playlist',
        'id': 'PL_mist',
        'title': 'Aube douce',
        'subtitle': '12 titres',
        'cover': 'seao://qa_cover_mist',
      },
      <String, dynamic>{
        'kind': 'playlist',
        'id': 'PL_dunes',
        'title': 'Sables dorés',
        'subtitle': '18 titres',
        'cover': 'seao://qa_cover_dunes',
      },
    ],
  );

  transport.registerHandler('playlist_tracks', (_) => tracksJson);

  transport.registerHandler(
    'page',
    (_) => <String, dynamic>{
      'header': const <String, dynamic>{
        'title': 'Nuit calme',
        'artist': 'Aurélien Closson',
        'artistId': 'UC_brandon',
        'subtitle': 'Playlist · 5 titres',
        'cover': 'seao://qa_cover_moon',
        'inLibrary': true,
      },
      'tracks': tracksJson,
    },
  );

  transport.registerHandler(
    'offline_snapshot',
    (_) => <String, dynamic>{
      'tracks': <Map<String, dynamic>>[
        <String, dynamic>{
          'entry': tracksJson[0],
          'sizeBytes': 6400000,
          'downloadedAt': 1700000000,
        },
        <String, dynamic>{
          'entry': tracksJson[1],
          'sizeBytes': 4800000,
          'downloadedAt': 1700000001,
        },
      ],
      'collections': <Map<String, dynamic>>[
        <String, dynamic>{
          'id': 'PL_nuit_calme',
          'kind': 'playlist',
          'title': 'Nuit calme',
          'downloadedCount': 2,
          'totalCount': 5,
        },
      ],
      'totalBytes': 11200000,
    },
  );

  transport.registerHandler('has_video_clip', (_) => true);
  transport.registerHandler(
    'lyrics',
    (_) => <String, dynamic>{
      'synced': true,
      'lines': <Map<String, dynamic>>[
        <String, dynamic>{
          'text': 'Underneath the silver lantern sky',
          'startMs': 20000,
        },
        <String, dynamic>{
          'text': 'Paper cranes drift gently in the breeze',
          'startMs': 85000,
        },
        <String, dynamic>{
          'text': 'Folded shadows dancing on the moon',
          'startMs': 152000,
        },
        <String, dynamic>{'text': '', 'startMs': 186000},
        <String, dynamic>{
          'text': 'Quiet embers glowing through the night',
          'startMs': 210000,
        },
        <String, dynamic>{
          'text': 'Every melody returns to calm',
          'startMs': 250000,
        },
      ],
    },
  );

  transport.registerHandler(
    'lastfm_status',
    (_) => const <String, dynamic>{
      'connected': true,
      'username': 'aurelien',
      'configured': true,
      'pendingScrobbles': 0,
    },
  );

  final remoteList = <Map<String, dynamic>>[
    <String, dynamic>{
      'deviceId': 'dev_pc',
      'deviceName': 'ROG-B550A',
      'platform': 'windows',
      'online': true,
    },
    <String, dynamic>{
      'deviceId': 'dev_mac',
      'deviceName': 'MacBook Air · Salon',
      'platform': 'macos',
      'online': false,
    },
  ];
  transport.registerHandler(
    'connect_devices',
    (_) => <String, dynamic>{
      'activeDeviceId': null,
      'devices': remoteList,
      'serverTime': 1700000000,
    },
  );
  transport.registerHandler(
    'connect_pair_create',
    (_) => <String, dynamic>{
      'groupId': 'grp_1',
      'deviceId': 'dev_local',
      'deviceToken': 'tok_1',
      'code': 'ABC123',
      'qrUri': 'seaow://connect/pair?code=ABC123',
      'expiresAt': 1900000000,
      'devices': remoteList,
    },
  );

  final mobile = FakeMobilePlatformGateway(
    appInfo: const MobileAppInfo(distribution: 'direct'),
    initialOutputs: const <AudioOutputDevice>[
      AudioOutputDevice(
        id: 'bt_buds',
        name: 'Pixel Buds Pro',
        kind: AudioOutputKind.bluetooth,
        active: true,
      ),
      AudioOutputDevice(
        id: 'bt_jbl',
        name: 'Enceinte JBL Flip 6',
        kind: AudioOutputKind.bluetooth,
        active: false,
      ),
      AudioOutputDevice(
        id: 'speaker',
        name: 'Ce téléphone · Pixel 8 Pro',
        kind: AudioOutputKind.speaker,
        active: false,
      ),
    ],
  );

  final bridge = SeaowCoreBridge(transport: transport);
  final app = AppController(
    bridge: bridge,
    isDesktop: false,
    mobilePlatform: mobile,
  );
  await app.initialize(enableBackgroundTimers: false);
  await app.settings.setThemePreference(theme);
  await app.player.refreshAudioOutputs();
  await app.social.refreshDevices();
  if (generatePairCode) {
    await app.social.createPairingCode();
  }
  if (signedIn && preloadPlayback) {
    final tracks = tracksJson
        .map(TrackItem.fromJson)
        .toList(growable: false);
    await app.player.loadQueue(tracks, startIndex: 0, autoPlay: true);
    await app.player.seek(159.0);
  }
  return app;
}

/// Pumps the Mobile shell at `412x915` logical dp @ `2.0x` Retina (`824x1830`).
Future<void> pumpMobileGoldenShell(
  WidgetTester tester, {
  required AppController app,
  int currentHourOverride = 10,
}) async {
  tester.view.devicePixelRatio = 2.0;
  tester.view.physicalSize = const Size(824.0, 1830.0);
  tester.view.padding = const FakeViewPadding(top: 48.0, bottom: 32.0);
  addTearDown(() {
    tester.view.resetPadding();
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    PaintingBinding.instance.imageCache.clear();
    PaintingBinding.instance.imageCache.clearLiveImages();
  });

  await tester.pumpWidget(
    ListenableBuilder(
      listenable: app.settings,
      builder: (BuildContext context, Widget? _) {
        return MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: buildCremaLightTheme(),
          darkTheme: buildEspressoDarkTheme(),
          themeMode: resolveThemeMode(app.settings.themePreference),
          locale: Locale(app.strings.locale.code),
          localizationsDelegates: GlobalMaterialLocalizations.delegates,
          supportedLocales: const <Locale>[Locale('fr'), Locale('en')],
          home: MobileShell(
            controller: app,
            currentHourOverride: currentHourOverride,
          ),
        );
      },
    ),
  );
  await pumpMobileBoundedFrames(tester);
}

/// Deterministically precaches all visible `Image` providers and pumps bounded
/// animation ticks without calling `pumpAndSettle` on infinite wave loops.
Future<void> pumpMobileBoundedFrames(
  WidgetTester tester, {
  int ticks = 4,
}) async {
  final seen = <ImageProvider<Object>>{};
  for (var pass = 0; pass < 3; pass++) {
    final pending = <(Element, ImageProvider<Object>)>[];
    for (final el in tester.elementList(find.byType(Image))) {
      if (!el.mounted) {
        continue;
      }
      final w = el.widget;
      if (w is Image && seen.add(w.image)) {
        pending.add((el, w.image));
      }
    }
    if (pending.isEmpty) {
      break;
    }
    await tester.runAsync(() async {
      await Future.wait<void>(
        pending.map((e) => precacheImage(e.$2, e.$1, onError: (_, _) {})),
      );
    });
    await tester.pump();
  }
  for (var i = 0; i < ticks; i++) {
    await tester.pump(const Duration(milliseconds: 90));
  }
}

String _encodeProceduralPng({
  required List<int> top,
  required List<int> bottom,
  required List<int> orbColor,
  required double orbCenterX,
  required double orbCenterY,
  required double orbRadius,
  required bool wave,
  int size = 128,
}) {
  final raw = BytesBuilder(copy: false);
  for (var y = 0; y < size; y++) {
    raw.addByte(0);
    final ny = y / (size - 1);
    for (var x = 0; x < size; x++) {
      final nx = x / (size - 1);
      var r = top[0] + (bottom[0] - top[0]) * ny;
      var g = top[1] + (bottom[1] - top[1]) * ny;
      var b = top[2] + (bottom[2] - top[2]) * ny;

      final dx = nx - orbCenterX;
      final dy = ny - orbCenterY;
      final dist = math.sqrt(dx * dx + dy * dy);
      final glow = math.max(0.0, 1.0 - dist / (orbRadius * 1.45));
      final glowCurve = glow * glow;
      r += (orbColor[0] - r) * glowCurve * 0.85;
      g += (orbColor[1] - g) * glowCurve * 0.85;
      b += (orbColor[2] - b) * glowCurve * 0.85;

      if (wave) {
        final band =
            0.5 +
            0.16 * math.sin(nx * math.pi * 3.0) +
            0.06 * math.cos(nx * math.pi * 5.0);
        final dBand = (ny - band).abs();
        final ribbon = math.max(0.0, 1.0 - dBand / 0.14);
        final boost = ribbon * ribbon * 0.65;
        r += (orbColor[0] - r) * boost;
        g += (orbColor[1] - g) * boost;
        b += (orbColor[2] - b) * boost;
      }

      raw.addByte(r.round().clamp(16, 250));
      raw.addByte(g.round().clamp(14, 248));
      raw.addByte(b.round().clamp(14, 248));
    }
  }
  return base64Encode(_wrapPng(size, size, raw.toBytes()));
}

Uint8List _wrapPng(int width, int height, Uint8List scanlines) {
  final out = BytesBuilder(copy: false);
  out.add(const <int>[137, 80, 78, 71, 13, 10, 26, 10]);

  final ihdr = ByteData(13)
    ..setUint32(0, width)
    ..setUint32(4, height)
    ..setUint8(8, 8)
    ..setUint8(9, 2)
    ..setUint8(10, 0)
    ..setUint8(11, 0)
    ..setUint8(12, 0);
  _writeChunk(out, 'IHDR', ihdr.buffer.asUint8List());
  _writeChunk(out, 'IDAT', Uint8List.fromList(zlib.encode(scanlines)));
  _writeChunk(out, 'IEND', Uint8List(0));
  return out.toBytes();
}

void _writeChunk(BytesBuilder out, String type, Uint8List data) {
  final len = ByteData(4)..setUint32(0, data.length);
  out.add(len.buffer.asUint8List());
  final typeBytes = ascii.encode(type);
  out.add(typeBytes);
  out.add(data);
  var crc = 0xFFFFFFFF;
  for (final byte in typeBytes) {
    crc = _crcUpdate(crc, byte);
  }
  for (final byte in data) {
    crc = _crcUpdate(crc, byte);
  }
  final crcBuf = ByteData(4)..setUint32(0, crc ^ 0xFFFFFFFF);
  out.add(crcBuf.buffer.asUint8List());
}

int _crcUpdate(int crc, int byte) {
  var c = (crc ^ byte) & 0xFFFFFFFF;
  for (var i = 0; i < 8; i++) {
    c = (c & 1) != 0 ? (0xEDB88320 ^ (c >>> 1)) : (c >>> 1);
  }
  return c;
}
