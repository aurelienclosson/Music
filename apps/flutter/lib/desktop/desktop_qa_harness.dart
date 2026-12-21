import 'dart:io';

import '../core/fake_core_transport.dart';
import '../core/platform_channels.dart';
import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/player_state.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../state/app_controller.dart';
import '../state/catalog_controller.dart';
import '../state/player_controller.dart';
import 'desktop_nav_models.dart';
import 'desktop_qa_covers.dart';

export 'desktop_qa_covers.dart'
    show buildDesktopCoverAtlas, encodeSolidCoverPngBase64, qaSeedTracks;

/// Deterministic opt-in QA configuration parsed exclusively when
/// `SEAOW_QA_SCREEN` is non-empty. Has zero effect on standard user launches.
class DesktopQaConfig {
  const DesktopQaConfig({
    required this.screen,
    required this.themePreference,
    required this.locale,
  });

  final String screen;
  final SeaowThemePreference themePreference;
  final SeaowLocale locale;

  bool get isActive => screen.isNotEmpty;

  static DesktopQaConfig fromEnvironment() {
    final screen = _readEnv(
      'SEAOW_QA_SCREEN',
      const String.fromEnvironment('SEAOW_QA_SCREEN'),
    );
    final themeRaw = _readEnv(
      'SEAOW_QA_THEME',
      const String.fromEnvironment('SEAOW_QA_THEME'),
    );
    final langRaw = _readEnv(
      'SEAOW_QA_LANG',
      const String.fromEnvironment('SEAOW_QA_LANG'),
    );
    final theme = themeRaw == 'light' || themeRaw == 'crema'
        ? SeaowThemePreference.crema
        : SeaowThemePreference.espresso;
    final locale = langRaw == 'en' ? SeaowLocale.en : SeaowLocale.fr;
    return DesktopQaConfig(
      screen: screen,
      themePreference: theme,
      locale: locale,
    );
  }

  static String _readEnv(String key, String compileDefault) {
    try {
      final value = Platform.environment[key];
      if (value != null && value.trim().isNotEmpty) {
        return value.trim().toLowerCase();
      }
    } catch (_) {
      // Fallback to compile-time defines when Platform.environment is unavailable.
    }
    return compileDefault.trim().toLowerCase();
  }
}

/// Result of bootstrapping an isolated Desktop QA controller.
class DesktopQaBootstrap {
  const DesktopQaBootstrap({
    required this.controller,
    required this.initialEntry,
    this.initialSettingsTab,
  });

  final AppController controller;
  final DesktopNavEntry initialEntry;
  final DesktopSettingsTab? initialSettingsTab;
}

/// Builds an isolated offline-safe [AppController] for visual QA captures
/// without touching disk credentials or real network services.
Future<DesktopQaBootstrap> createDesktopQaBootstrap({
  required DesktopQaConfig config,
  DesktopWindowGateway? parentWindow,
}) async {
  final transport = FakeCoreTransport();
  final coverAtlas = buildDesktopCoverAtlas();
  seedDesktopQaTransport(
    transport,
    coverAtlas: coverAtlas,
    signedIn: config.screen != 'login' && config.screen != 'sign_in',
    theme: config.themePreference,
    locale: config.locale,
  );
  final bridge = SeaowCoreBridge(transport: transport);
  final windowProxy = parentWindow != null
      ? _NonOwningDesktopWindowProxy(parentWindow)
      : null;
  final controller = AppController(
    bridge: bridge,
    isDesktop: true,
    desktopWindow: windowProxy,
    localPlatform: ConnectPlatform.linux,
    initialSettings: AppSettings(
      themePreference: config.themePreference,
      locale: config.locale,
      sidebarWidth: 220,
      volume: 78,
    ),
  );
  await controller.initialize(
    localDir: '/tmp/qa_desktop_local',
    configDir: '/tmp/qa_desktop_config',
    enableBackgroundTimers: false,
  );

  final screen = config.screen;
  var initialEntry = const DesktopNavEntry(section: DesktopSection.home);
  DesktopSettingsTab? initialSettingsTab;

  if (controller.auth.signedIn) {
    await controller.player.loadQueue(
      qaSeedTracks(),
      startIndex: 0,
      autoPlay: true,
    );
    await controller.player.pollDesktopOnce();
  }

  switch (screen) {
    case 'explore':
      await controller.catalog.loadExplore(ExploreSection.featured);
      initialEntry = const DesktopNavEntry(section: DesktopSection.explore);
    case 'library':
      initialEntry = const DesktopNavEntry(section: DesktopSection.library);
    case 'detail':
    case 'playlist_detail':
      await controller.catalog.openCollection(
        id: 'PLqa9x8y7z6w5v',
        kind: 'playlist',
        seedTitle: 'Nuit calme',
        seedSubtitle: 'Par Aurélien Closson · 24 titres · 1 h 18',
        seedCover: 'seao://qa_cover_wave',
      );
      initialEntry = const DesktopNavEntry(
        section: DesktopSection.collection,
        targetId: 'PLqa9x8y7z6w5v',
        targetKind: 'playlist',
        seedTitle: 'Nuit calme',
        seedCover: 'seao://qa_cover_wave',
      );
    case 'sanctuary':
      controller.player.setDesktopTab(DesktopPlayerTab.lyrics);
      controller.player.setExpandedSanctuary(true);
    case 'sanctuary_queue':
      controller.player.setDesktopTab(DesktopPlayerTab.queue);
      controller.player.setExpandedSanctuary(true);
    case 'settings':
    case 'settings_account':
      await controller.social.createPairingCode();
      initialSettingsTab = DesktopSettingsTab.account;
    case 'settings_sound':
      initialSettingsTab = DesktopSettingsTab.sound;
    case 'settings_about':
      initialSettingsTab = DesktopSettingsTab.about;
    case 'mini':
    case 'mini_player':
      await controller.toggleMiniMode(enabled: true);
    default:
      initialEntry = const DesktopNavEntry(section: DesktopSection.home);
  }

  return DesktopQaBootstrap(
    controller: controller,
    initialEntry: initialEntry,
    initialSettingsTab: initialSettingsTab,
  );
}

/// Seeds [transport] with rich offline-safe fixtures and procedural cover PNGs.
void seedDesktopQaTransport(
  FakeCoreTransport transport, {
  required Map<String, String> coverAtlas,
  bool signedIn = true,
  SeaowThemePreference theme = SeaowThemePreference.espresso,
  SeaowLocale locale = SeaowLocale.fr,
}) {
  final tracks = qaSeedTracks();
  final playlists = <Map<String, dynamic>>[
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa9x8y7z6w5v',
      'title': 'Nuit calme',
      'subtitle': 'Par Aurélien Closson · 24 titres · 1 h 18',
      'cover': 'seao://qa_cover_wave',
    },
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa_octobre',
      'title': 'Pluie d\u2019octobre',
      'subtitle': '18 titres',
      'cover': 'seao://qa_cover_rain',
    },
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa_soleil',
      'title': 'Soleil bas',
      'subtitle': '31 titres',
      'cover': 'seao://qa_cover_sunset',
    },
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa_fleurs',
      'title': 'Fleurs de nuit',
      'subtitle': '42 titres',
      'cover': 'seao://qa_cover_moon',
    },
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa_horizon',
      'title': 'Horizon pâle',
      'subtitle': '19 titres',
      'cover': 'seao://qa_cover_mist',
    },
    <String, dynamic>{
      'kind': 'playlist',
      'id': 'PLqa_dunes',
      'title': 'Dunes d\u2019ambre',
      'subtitle': '27 titres',
      'cover': 'seao://qa_cover_dunes',
    },
  ];
  final albums = <Map<String, dynamic>>[
    <String, dynamic>{
      'kind': 'album',
      'id': 'MPREb_sakura',
      'title': 'Origami Master',
      'subtitle': 'Brandon Fiechter · Album',
      'cover': 'seao://qa_cover_moon',
    },
    <String, dynamic>{
      'kind': 'album',
      'id': 'MPREb_dunes',
      'title': 'Dunes d\u2019ambre',
      'subtitle': 'JVKE · Album',
      'cover': 'seao://qa_cover_dunes',
    },
  ];
  final artists = <Map<String, dynamic>>[
    <String, dynamic>{
      'kind': 'artist',
      'id': 'UCartist_brandon',
      'title': 'Brandon Fiechter',
      'subtitle': '420 k abonnés',
      'cover': 'seao://qa_cover_moon',
    },
    <String, dynamic>{
      'kind': 'artist',
      'id': 'UCartist_rosa',
      'title': 'Rosa Linn',
      'subtitle': '1,2 M abonnés',
      'cover': 'seao://qa_cover_sunset',
    },
  ];

  transport.registerHandler('desktop_settings_load', (_) {
    return AppSettings(
      themePreference: theme,
      locale: locale,
      sidebarWidth: 220,
      volume: 78,
    ).toJson();
  });
  transport.registerHandler('auth_snapshot', (_) {
    if (!signedIn) {
      return <String, dynamic>{
        'signedIn': false,
        'fullName': '',
        'plan': 'unknown',
      };
    }
    return <String, dynamic>{
      'signedIn': true,
      'accountId': 'acc_qa_01',
      'fullName': 'Aurélien Closson',
      'handle': '@aurelien',
      'plan': 'premium',
    };
  });
  transport.registerHandler('read_offline_cover', (args) {
    final key = (args['coverUrl']?.toString() ?? '').replaceFirst(
      'seao://',
      '',
    );
    final b64 = coverAtlas[key] ?? coverAtlas.values.first;
    return <String, dynamic>{'bytesBase64': b64, 'mimeType': 'image/png'};
  });
  transport.registerHandler('home', (_) {
    return <String, dynamic>{
      'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': 'Pour vous maintenant',
          'entries': <Map<String, dynamic>>[
            playlists[0],
            albums[0],
            playlists[1],
            playlists[2],
            playlists[4],
          ],
        },
        <String, dynamic>{
          'title': 'Écoutés récemment',
          'entries': <Map<String, dynamic>>[
            playlists[3],
            playlists[5],
            albums[1],
            playlists[1],
          ],
        },
      ],
    };
  });
  transport.registerHandler('taste_for_you_now', (_) {
    return tracks.map((t) => t.toJson()).toList(growable: false);
  });
  transport.registerHandler('browse', (_) {
    return <String, dynamic>{
      'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
      'shelves': <Map<String, dynamic>>[
        <String, dynamic>{
          'title': 'Sorties remarquées',
          'entries': <Map<String, dynamic>>[
            albums[0],
            playlists[0],
            albums[1],
            playlists[1],
          ],
        },
        <String, dynamic>{
          'title': 'Podcasts du moment',
          'entries': <Map<String, dynamic>>[
            <String, dynamic>{
              'kind': 'podcast',
              'id': 'POD_freq',
              'title': 'Fréquences Libres',
              'subtitle': 'Ép. 42 · Architecture du son · 38 min',
              'cover': 'seao://qa_cover_mist',
            },
            <String, dynamic>{
              'kind': 'podcast',
              'id': 'POD_studio',
              'title': 'Studio Minuit',
              'subtitle': 'Ép. 19 · Synthèses analogiques · 51 min',
              'cover': 'seao://qa_cover_rain',
            },
          ],
        },
      ],
    };
  });
  transport.registerHandler('library', (_) {
    return <Map<String, dynamic>>[...playlists, ...albums, ...artists];
  });
  transport.registerHandler('playlist_tracks', (_) {
    return tracks.map((t) => t.toJson()).toList(growable: false);
  });
  transport.registerHandler('offline_snapshot', (_) {
    final offlineTracks = tracks.where((t) => t.isOffline).toList();
    return <String, dynamic>{
      'tracks': offlineTracks
          .map(
            (t) => <String, dynamic>{
              'entry': t.toJson(),
              'sizeBytes': 6400000,
              'downloadedAt': 1760000000,
            },
          )
          .toList(growable: false),
      'collections': <Map<String, dynamic>>[
        <String, dynamic>{
          'id': 'PLqa9x8y7z6w5v',
          'kind': 'playlist',
          'title': 'Nuit calme',
          'cover': 'seao://qa_cover_wave',
          'downloadedCount': offlineTracks.length,
          'totalCount': tracks.length,
        },
      ],
      'totalBytes': offlineTracks.length * 6400000,
    };
  });
  transport.registerHandler('page', (args) {
    final kind = args['kind']?.toString() ?? 'playlist';
    if (kind == 'artist') {
      return <String, dynamic>{
        'header': <String, dynamic>{
          'title': 'Brandon Fiechter',
          'subtitle': '420 k abonnés',
          'description': 'Compositions orchestrales et ambiances nocturnes.',
          'cover': 'seao://qa_cover_moon',
          'subscribed': true,
        },
        'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
        'shelves': <Map<String, dynamic>>[
          <String, dynamic>{'title': 'Albums', 'entries': albums},
        ],
      };
    }
    return <String, dynamic>{
      'header': <String, dynamic>{
        'title': 'Nuit calme',
        'subtitle': 'Par Aurélien Closson · 24 titres · 1 h 18',
        'description':
            'Une sélection douce et chaleureuse pour se détendre en fin de soirée.',
        'cover': 'seao://qa_cover_wave',
        'artist': 'Aurélien Closson',
        'inLibrary': true,
      },
      'tracks': tracks.map((t) => t.toJson()).toList(growable: false),
      'shelves': const <Object>[],
    };
  });
  transport.registerHandler('lyrics', (_) {
    return <String, dynamic>{
      'synced': true,
      'lines': const <Map<String, dynamic>>[
        <String, dynamic>{
          'text': 'Un souffle d\u2019encre dans la nuit bleue',
          'startMs': 12000,
        },
        <String, dynamic>{
          'text': 'Sous la lune pâle des cerisiers',
          'startMs': 34000,
        },
        <String, dynamic>{
          'text': 'Le papier se plie au rythme du vent',
          'startMs': 62000,
        },
        <String, dynamic>{
          'text': 'Chaque note éclaire l\u2019instant présent',
          'startMs': 94000,
        },
        <String, dynamic>{
          'text': 'Et suspend le temps entre nos mains',
          'startMs': 118000,
        },
        <String, dynamic>{'text': '', 'startMs': 132000},
        <String, dynamic>{
          'text': 'Jusqu\u2019à la dernière lueur du matin',
          'startMs': 148000,
        },
        <String, dynamic>{
          'text': 'Où nos pas s\u2019effacent dans l\u2019aube claire',
          'startMs': 176000,
        },
        <String, dynamic>{
          'text': 'Et les cerisiers s\u2019endorment en silence',
          'startMs': 202000,
        },
      ],
    };
  });
  var qaPlaying = true;
  var qaPosition = 102.0;
  var qaVolume = 78;
  var qaMuted = false;

  transport.registerHandler('desktop_audio_set_playing', (args) {
    qaPlaying = args['playing'] == true;
    return <String, dynamic>{'playing': qaPlaying};
  });
  transport.registerHandler('desktop_audio_seek', (args) {
    final pos = args['positionSecs'] ?? args['positionSeconds'];
    if (pos is num && pos.isFinite) {
      qaPosition = pos.toDouble().clamp(0.0, 234.0);
    }
    return <String, dynamic>{
      'positionSecs': qaPosition,
      'positionSeconds': qaPosition,
    };
  });
  transport.registerHandler('desktop_audio_set_volume', (args) {
    final vol = args['volume'];
    if (vol is num) {
      qaVolume = vol.round().clamp(0, 100);
    }
    if (args['muted'] is bool) {
      qaMuted = args['muted'] as bool;
    }
    return <String, dynamic>{'volume': qaVolume, 'muted': qaMuted};
  });
  transport.registerHandler('desktop_audio_poll_state', (_) {
    return <String, dynamic>{
      'playing': qaPlaying,
      'buffering': false,
      'positionSecs': qaPosition,
      'positionSeconds': qaPosition,
      'durationSecs': 234.0,
      'durationSeconds': 234.0,
      'volume': qaVolume,
      'muted': qaMuted,
      'ended': false,
    };
  });
  const qaRemoteDevices = <Map<String, dynamic>>[
    <String, dynamic>{
      'deviceId': 'dev_pixel_9',
      'deviceName': 'Pixel 9 Pro',
      'platform': 'android',
      'online': true,
    },
    <String, dynamic>{
      'deviceId': 'dev_salon_pc',
      'deviceName': 'Salon Audio',
      'platform': 'windows',
      'online': false,
    },
  ];
  transport.registerHandler('connect_devices', (_) {
    return <String, dynamic>{
      'activeDeviceId': 'dev_pixel_9',
      'devices': qaRemoteDevices,
    };
  });
  transport.registerHandler('connect_pair_create', (args) {
    return <String, dynamic>{
      'groupId': 'grp_qa_01',
      'deviceId': args['deviceId']?.toString() ?? 'dev_local_qa',
      'deviceToken': 'tok_qa_01',
      'code': 'K7M4P9',
      'qrUri': 'seaow://connect/pair?code=K7M4P9&group=grp_qa_01',
      'expiresAt': 1900000000,
      'activeDeviceId': 'dev_pixel_9',
      'devices': qaRemoteDevices,
    };
  });
  transport.registerHandler('lastfm_status', (_) {
    return <String, dynamic>{
      'connected': false,
      'configured': true,
      'pendingScrobbles': 0,
    };
  });
}

/// Forwards native window commands without taking ownership of callbacks or
/// disposing the real [DesktopWindowGateway].
class _NonOwningDesktopWindowProxy implements DesktopWindowGateway {
  _NonOwningDesktopWindowProxy(this._inner);

  final DesktopWindowGateway _inner;

  @override
  void Function()? onCloseRequested;

  @override
  void Function()? onTrayOpen;

  @override
  void Function()? onTrayQuit;

  @override
  void Function(bool maximized)? onMaximizeChanged;

  @override
  Future<int> getNativeHandle() => _inner.getNativeHandle();

  @override
  Future<void> startDrag() => _inner.startDrag();

  @override
  Future<void> minimize() => _inner.minimize();

  @override
  Future<void> toggleMaximize() => _inner.toggleMaximize();

  @override
  Future<bool> isMaximized() => _inner.isMaximized();

  @override
  Future<void> closeWindow() => _inner.closeWindow();

  @override
  Future<void> forceQuit() => _inner.forceQuit();

  @override
  Future<void> setMiniMode({
    required bool enabled,
    required bool alwaysOnTop,
  }) => _inner.setMiniMode(enabled: enabled, alwaysOnTop: alwaysOnTop);

  @override
  Future<void> setAlwaysOnTop({required bool enabled}) =>
      _inner.setAlwaysOnTop(enabled: enabled);

  @override
  Future<void> showAndFocus() => _inner.showAndFocus();

  @override
  Future<bool> setTrayEnabled({
    required bool enabled,
    required String openLabel,
    required String quitLabel,
  }) => _inner.setTrayEnabled(
    enabled: enabled,
    openLabel: openLabel,
    quitLabel: quitLabel,
  );

  @override
  void dispose() {}
}
