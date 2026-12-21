import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:seaow_music/core/fake_core_transport.dart';
import 'package:seaow_music/core/fake_platform_gateways.dart';
import 'package:seaow_music/core/platform_channels.dart';
import 'package:seaow_music/core/seaow_core_bridge.dart';
import 'package:seaow_music/mobile/mobile_shell_entry.dart';
import 'package:seaow_music/models/track.dart';
import 'package:seaow_music/state/app_controller.dart';
import 'package:seaow_music/theme/seaow_theme.dart';

/// Sample track fixtures reused across mobile widget tests.
Map<String, dynamic> sampleTrackJson(
  String id,
  String title,
  String artist, {
  String album = 'Midnight Brew',
  int duration = 210,
  bool isOffline = false,
}) => <String, dynamic>{
  'kind': 'track',
  'id': id,
  'title': title,
  'artist': artist,
  'artistId': 'UC_artist_1',
  'album': album,
  'duration': duration,
  'isOffline': isOffline,
};

Map<String, dynamic> sampleCollectionJson(
  String kind,
  String id,
  String title, {
  String subtitle = '1\u{202F}506 titres',
}) => <String, dynamic>{
  'kind': kind,
  'id': id,
  'title': title,
  'subtitle': subtitle,
};

/// Rich default catalog, library, search, detail, and offline fixtures for
/// hermetic mobile shell widget tests.
void registerRichMobileFixtures(FakeCoreTransport transport) {
  transport.registerHandler(
    'home',
    (_) => <String, dynamic>{
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': 'Écoutés récemment',
          'entries': <Map<String, dynamic>>[
            sampleCollectionJson(
              'playlist',
              'PLCsHQTaZQCjA',
              'Mes favoris',
              subtitle: '1\u{202F}506 écoutes',
            ),
            sampleCollectionJson('album', 'MPREb_alb1', 'Velvet Espresso'),
            sampleCollectionJson(
              'artist',
              'UC_artist_1',
              'Lina Vance',
              subtitle: 'Artiste',
            ),
          ],
        },
        <String, dynamic>{
          'title': 'Nouvelles ambiances',
          'entries': <Map<String, dynamic>>[
            sampleTrackJson('vid_h1', 'Velvet Café', 'Lina Vance'),
            sampleTrackJson('vid_h2', 'Warm Roaster', 'Milo Sol'),
          ],
        },
      ],
    },
  );

  transport.registerHandler(
    'taste_for_you_now',
    (_) => <Map<String, dynamic>>[
      sampleTrackJson('vid_fy1', 'Morning Crema', 'Lina Vance'),
      sampleTrackJson('vid_fy2', 'Amber Vinyl', 'Soren K'),
    ],
  );

  transport.registerHandler('browse', (Map<String, dynamic> args) {
    final section = args['section']?.toString() ?? 'explore';
    return <String, dynamic>{
      'header': <String, dynamic>{
        'title': section == 'charts' ? 'Top Tendances' : 'Tendances',
      },
      'tracks': <Map<String, dynamic>>[
        sampleTrackJson('vid_tr1', 'Trend One', 'Artist A'),
        sampleTrackJson('vid_tr2', 'Trend Two', 'Artist B'),
        sampleTrackJson('vid_tr3', 'Trend Three', 'Artist C'),
      ],
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': section == 'podcasts' ? 'Podcasts du moment' : 'À découvrir',
          'entries': <Map<String, dynamic>>[
            sampleCollectionJson(
              section == 'podcasts' ? 'podcast' : 'album',
              'MPREb_exp1',
              section == 'podcasts' ? 'Café & Sons' : 'Golden Pour',
              subtitle: '2026',
            ),
          ],
        },
      ],
    };
  });

  transport.registerHandler(
    'suggest',
    (_) => <String>['daft punk', 'daft punk live'],
  );

  transport.registerHandler(
    'search',
    (_) => <String, dynamic>{
      'entries': <Map<String, dynamic>>[
        sampleTrackJson('vid_s1', 'Instant Crush', 'Daft Punk'),
        sampleCollectionJson('album', 'MPREb_ram', 'Random Access Memories'),
        sampleCollectionJson('artist', 'UC_dp', 'Daft Punk'),
        sampleCollectionJson('playlist', 'PL_dp_mix', 'Daft Mix'),
      ],
    },
  );

  transport.registerHandler(
    'library',
    (_) => <Map<String, dynamic>>[
      sampleCollectionJson(
        'playlist',
        'PLCsHQTaZQCjA',
        'Mes favoris',
        subtitle: '12 titres',
      ),
      sampleCollectionJson(
        'playlist',
        'PL_alpha_a',
        'Aube Calme',
        subtitle: '8 titres',
      ),
      sampleCollectionJson(
        'album',
        'MPREb_alb1',
        'Velvet Espresso',
        subtitle: 'Lina Vance',
      ),
      sampleCollectionJson(
        'artist',
        'UC_artist_1',
        'Lina Vance',
        subtitle: 'Artiste',
      ),
    ],
  );

  transport.registerHandler(
    'playlist_tracks',
    (_) => <Map<String, dynamic>>[
      sampleTrackJson('vid_like_1', 'Zebra Groove', 'Lina Vance'),
      sampleTrackJson('vid_like_2', 'Alpha Rain', 'Milo Sol'),
    ],
  );

  transport.registerHandler(
    'offline_snapshot',
    (_) => <String, dynamic>{
      'tracks': <Map<String, dynamic>>[
        <String, dynamic>{
          'entry': sampleTrackJson(
            'vid_off_1',
            'Offline Acoustic',
            'Lina Vance',
            isOffline: true,
          ),
          'sizeBytes': 4200000,
          'downloadedAt': 1700000000,
        },
      ],
      'collections': <Map<String, dynamic>>[
        <String, dynamic>{
          'id': 'PLCsHQTaZQCjA',
          'kind': 'playlist',
          'title': 'Mes favoris',
          'downloadedCount': 2,
          'totalCount': 2,
        },
      ],
      'totalBytes': 4200000,
    },
  );

  transport.registerHandler('page', (Map<String, dynamic> args) {
    final kind = args['kind']?.toString() ?? 'playlist';
    final id = args['id']?.toString() ?? '';
    if (kind == 'artist') {
      return <String, dynamic>{
        'header': <String, dynamic>{
          'title': 'Lina Vance',
          'subtitle': '120\u{202F}000 auditeurs',
          'description': 'Chanteuse soul espresso.',
          'subscribed': false,
        },
        'tracks': List<Map<String, dynamic>>.generate(
          7,
          (int i) => sampleTrackJson('vid_art_$i', 'Top Song $i', 'Lina Vance'),
        ),
        'shelves': <Map<String, dynamic>>[
          <String, dynamic>{
            'title': 'Albums',
            'entries': <Map<String, dynamic>>[
              sampleCollectionJson(
                'album',
                'MPREb_alb2',
                'Roast Sessions',
                subtitle: '2025',
              ),
            ],
          },
        ],
      };
    }
    return <String, dynamic>{
      'header': <String, dynamic>{
        // Intentionally return raw playlist ID to verify UI title preservation!
        'title': id,
        'artist': 'Lina Vance',
        'artistId': 'UC_artist_1',
        'subtitle': 'Playlist · 1\u{202F}506 titres',
        'description': 'Une sélection chaleureuse pour travailler.',
        'inLibrary': false,
      },
      'tracks': <Map<String, dynamic>>[
        sampleTrackJson('vid_col_1', 'First Espresso', 'Lina Vance'),
        sampleTrackJson('vid_col_2', 'Second Roast', 'Milo Sol'),
      ],
      'continuation': 'cont_page_2',
    };
  });

  transport.registerHandler(
    'continue_page',
    (_) => <String, dynamic>{
      'tracks': <Map<String, dynamic>>[
        sampleTrackJson('vid_col_3', 'Third Pour', 'Soren K'),
      ],
    },
  );

  transport.registerHandler(
    'playlists_for',
    (_) => <Map<String, dynamic>>[
      <String, dynamic>{
        'id': 'PLCsHQTaZQCjA',
        'title': 'Mes favoris',
        'contains': false,
      },
    ],
  );

  transport.registerHandler('playlist_create', (_) => 'PL_created_1');
  transport.registerHandler('playlist_edit', (_) => null);
  transport.registerHandler('playlist_update', (_) => null);
  transport.registerHandler('playlist_delete', (_) => null);
  transport.registerHandler('save_to_library', (_) => null);
  transport.registerHandler('toggle_subscribe', (_) => null);
  transport.registerHandler('set_like', (_) => null);
  transport.registerHandler('download_collection', (_) => <String, dynamic>{});
  transport.registerHandler(
    'remove_offline_collection',
    (_) => <String, dynamic>{},
  );
}

/// Creates a hermetic mobile [AppController] + fakes ready for widget tests.
Future<
  ({
    FakeCoreTransport transport,
    FakeMobilePlatformGateway mobile,
    AppController app,
  })
>
createMobileHarness({
  bool initialize = true,
  bool signedIn = true,
  String fullName = 'Aurélien Closson',
  String? avatarUrl,
  String? accountId,
  int sessionEpoch = 1,
  String distribution = 'direct',
  void Function(FakeCoreTransport transport)? configureTransport,
}) async {
  final transport = FakeCoreTransport();
  transport.registerHandler(
    'auth_snapshot',
    (_) => <String, dynamic>{
      'signedIn': signedIn,
      'accountId': ?accountId,
      'fullName': signedIn ? fullName : '',
      if (signedIn && avatarUrl != null) 'avatarUrl': avatarUrl,
      'plan': signedIn ? 'premium' : 'unknown',
      'sessionEpoch': sessionEpoch,
    },
  );
  registerRichMobileFixtures(transport);
  configureTransport?.call(transport);

  final mobile = FakeMobilePlatformGateway(
    appInfo: MobileAppInfo(distribution: distribution),
  );
  final bridge = SeaowCoreBridge(transport: transport);
  final app = AppController(
    bridge: bridge,
    isDesktop: false,
    mobilePlatform: mobile,
  );
  if (initialize) {
    await app.initialize(enableBackgroundTimers: false);
  }
  return (transport: transport, mobile: mobile, app: app);
}

/// Configures mobile viewport (default `412×915`) and registers clean teardown.
void configureMobileViewport(
  WidgetTester tester, {
  Size size = const Size(412.0, 915.0),
}) {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1.0;
  addTearDown(tester.view.resetPhysicalSize);
  addTearDown(tester.view.resetDevicePixelRatio);
}

/// Wraps [MobileShell] inside a reactive [MaterialApp] mirroring `SeaowApp`.
Widget wrapMobileShellForTest({
  required AppController app,
  Size viewportSize = const Size(412.0, 915.0),
  EdgeInsets viewInsets = EdgeInsets.zero,
  double textScale = 1.0,
  TargetPlatform? platform,
  int? currentHourOverride,
  MobileNowPlayingBuilder? nowPlayingBuilder,
  MobileOverlaySheetBuilder? devicesSheetBuilder,
  MobileOverlaySheetBuilder? settingsSheetBuilder,
  MobileTrackOverflowBuilder? overflowSheetBuilder,
  MobileOverlaySheetBuilder? sleepTimerSheetBuilder,
  VoidCallback? onNowPlayingRequested,
  VoidCallback? onDevicesRequested,
  VoidCallback? onSettingsRequested,
  ValueChanged<TrackItem>? onTrackOverflowRequested,
  VoidCallback? onSleepTimerRequested,
}) {
  return ListenableBuilder(
    listenable: app.settings,
    builder: (BuildContext context, Widget? _) {
      final light = buildCremaLightTheme();
      final dark = buildEspressoDarkTheme();
      return MediaQuery(
        data: MediaQueryData(
          size: viewportSize,
          viewInsets: viewInsets,
          textScaler: TextScaler.linear(textScale),
        ),
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: platform != null ? light.copyWith(platform: platform) : light,
          darkTheme: platform != null
              ? dark.copyWith(platform: platform)
              : dark,
          themeMode: resolveThemeMode(app.settings.themePreference),
          locale: Locale(app.strings.locale.code),
          localizationsDelegates: GlobalMaterialLocalizations.delegates,
          supportedLocales: const <Locale>[Locale('fr'), Locale('en')],
          home: MobileShell(
            controller: app,
            currentHourOverride: currentHourOverride,
            nowPlayingBuilder: nowPlayingBuilder,
            devicesSheetBuilder: devicesSheetBuilder,
            settingsSheetBuilder: settingsSheetBuilder,
            overflowSheetBuilder: overflowSheetBuilder,
            sleepTimerSheetBuilder: sleepTimerSheetBuilder,
            onNowPlayingRequested: onNowPlayingRequested,
            onDevicesRequested: onDevicesRequested,
            onSettingsRequested: onSettingsRequested,
            onTrackOverflowRequested: onTrackOverflowRequested,
            onSleepTimerRequested: onSleepTimerRequested,
          ),
        ),
      );
    },
  );
}

/// Asserts zero `Scrollbar`, zero `RawScrollbar`, and zero `'seaow'` text.
void expectCleanMobileChrome(WidgetTester tester) {
  expect(find.byType(Scrollbar), findsNothing);
  expect(find.byType(RawScrollbar), findsNothing);
  for (final Text t in tester.widgetList<Text>(find.byType(Text))) {
    expect(
      t.data?.toLowerCase().contains('seaow') ?? false,
      isFalse,
      reason: 'Unexpected brand text in main chrome: "${t.data}"',
    );
  }
}

/// Helper to create a lightweight track object for playback tests.
TrackItem makeTestTrack(
  String id,
  String title,
  String artist, {
  bool isOffline = false,
}) => TrackItem(
  id: id,
  title: title,
  artist: artist,
  durationSeconds: 195,
  isOffline: isOffline,
);
