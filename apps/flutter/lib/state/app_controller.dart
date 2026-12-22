import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../core/cover_disk_cache.dart';
import '../core/platform_channels.dart';
import '../core/seaow_core_bridge.dart';
import '../core/startup_cache.dart';
import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../models/social.dart';
import 'auth_controller.dart';
import 'catalog_controller.dart';
import 'library_controller.dart';
import 'player_controller.dart';
import 'settings_controller.dart';
import 'social_controller.dart';
import 'update_controller.dart';

/// Top-level application state facade coordinating all domain controllers,
/// platform lifecycle hooks, Desktop mini-mode/close-to-tray behavior, and
/// deterministic FFI Worker Isolate teardown.
class AppController extends ChangeNotifier {
  AppController({
    required this.bridge,
    required this.isDesktop,
    this.mobilePlatform,
    this.desktopWindow,
    AppSettings? initialSettings,
    String localDeviceId = 'local_device',
    String localDeviceName = 'Device',
    ConnectPlatform? localPlatform,
    this.enableDiskCoverCache = false,
    this._wakeupPollInterval = const Duration(milliseconds: 500),
    Duration desktopAudioPollInterval = const Duration(milliseconds: 250),
  }) {
    settings = SettingsController(
      bridge: bridge,
      isDesktop: isDesktop,
      initialSettings: initialSettings,
    );
    auth = AuthController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
      isDesktop: isDesktop,
      mobilePlatform: mobilePlatform,
    );
    catalog = CatalogController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
    );
    library = LibraryController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
      qualityProvider: () => settings.settings.audio.quality,
      onEntriesLoaded: catalog.indexEntries,
    );
    player = PlayerController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
      settingsProvider: () => settings.settings,
      isDesktop: isDesktop,
      mobilePlatform: mobilePlatform,
      desktopPollInterval: desktopAudioPollInterval,
    );
    social = SocialController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
      localDeviceId: localDeviceId,
      localDeviceName: localDeviceName,
      localPlatform:
          localPlatform ??
          (isDesktop ? ConnectPlatform.linux : ConnectPlatform.android),
    );
    updates = UpdateController(
      bridge: bridge,
      stringsProvider: () => settings.strings,
      isDesktop: isDesktop,
      mobilePlatform: mobilePlatform,
    );

    _wireControllers();
  }

  final SeaowCoreBridge bridge;
  final bool isDesktop;
  final MobilePlatformGateway? mobilePlatform;
  final DesktopWindowGateway? desktopWindow;
  final bool enableDiskCoverCache;
  final Duration _wakeupPollInterval;

  late final SettingsController settings;
  late final AuthController auth;
  late final CatalogController catalog;
  late final LibraryController library;
  late final PlayerController player;
  late final SocialController social;
  late final UpdateController updates;

  String? _localStorageDir;
  StartupCacheStore? _startupCache;
  bool _initialized = false;
  bool _isSecondaryInstance = false;
  bool _isMiniMode = false;
  bool _miniAlwaysOnTop = true;
  bool _isWindowMaximized = false;
  bool _hiddenToTray = false;
  bool _sanctuaryBeforeMini = false;
  bool _disposed = false;
  bool _shutdownComplete = false;

  Timer? _wakeupTimer;
  StreamSubscription<String>? _deeplinkSub;

  bool get initialized => _initialized;
  bool get isSecondaryInstance => _isSecondaryInstance;
  bool get isMiniMode => _isMiniMode;
  bool get miniAlwaysOnTop => _miniAlwaysOnTop;
  bool get isWindowMaximized => _isWindowMaximized;
  bool get hiddenToTray => _hiddenToTray;
  bool get isDisposed => _disposed;
  SeaowStrings get strings => settings.strings;
  bool get _isInactive => _disposed || _shutdownComplete || bridge.isDisposed;

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  void _cancelAllTimers({required bool lockShutdown}) {
    _wakeupTimer?.cancel();
    _wakeupTimer = null;
    catalog.cancelPendingTimers(lockShutdown: lockShutdown);
    player.stopPolling(lockShutdown: lockShutdown);
    social.stopAllPolling(lockShutdown: lockShutdown);
    if (lockShutdown) {
      settings.lockShutdown();
      auth.lockShutdown();
      library.lockShutdown();
      updates.lockShutdown();
    }
  }

  void _wireControllers() {
    auth.onSignedIn = () async {
      if (_isInactive) {
        return;
      }
      await Future.wait<void>(<Future<void>>[
        catalog.loadHome(),
        library.refreshAll(),
        social.refreshLastFmStatus(),
      ]);
    };

    auth.onAuthSnapshotResolved = (AuthSnapshot snap) {
      _startupCache?.writeAuthSync(snap);
    };

    catalog.onHomeLoaded = (page, forYou) {
      if (auth.signedIn) {
        _startupCache?.writeHomeSync(
          accountKey: StartupCacheStore.accountKeyFor(auth.snapshot),
          lang: settings.locale.code,
          homePage: page,
          forYouNow: forYou,
        );
      }
    };

    library.onLibraryRefreshed = (entries, liked) {
      if (auth.signedIn) {
        _startupCache?.writeLibrarySync(
          accountKey: StartupCacheStore.accountKeyFor(auth.snapshot),
          entries: entries,
          likedTracks: liked,
        );
      }
    };

    library.onPlaylistOrderChanged = _savePersistedPlaylistOrder;

    auth.onSignedOut = () async {
      _startupCache?.clearAllSync();
      if (_isInactive) {
        return;
      }
      await player.stopAndClear();
      if (_isInactive) {
        return;
      }
      catalog.clearSessionData();
      library.clearSessionData();
      await social.clearSessionData();
    };

    settings.onLanguageChanged = (SeaowLocale locale) async {
      if (_isInactive) {
        return;
      }
      if (_hiddenToTray && isDesktop && desktopWindow != null) {
        await desktopWindow!.setTrayEnabled(
          enabled: true,
          openLabel: settings.strings.trayOpen,
          quitLabel: settings.strings.trayQuit,
        );
        if (_isInactive) {
          return;
        }
      }
      if (auth.signedIn) {
        await Future.wait<void>(<Future<void>>[
          catalog.reloadForLanguage(),
          library.refreshAll(),
        ]);
      }
      _safeNotify();
    };

    settings.onAudioSettingsChanged = (AudioSettings audio) async {
      if (_isInactive) {
        return;
      }
      await player.applyAudioSettings(audio);
    };

    settings.onRecommendationsReset = () async {
      if (_isInactive) {
        return;
      }
      await catalog.refreshForYouNow();
    };

    player.onNowPlayingChanged = (track) async {
      if (_isInactive) {
        return;
      }
      if (settings.settings.lastfmScrobbling) {
        await social.updateNowPlaying(track);
      }
    };

    player.onScrobbleReady = (track, timestampSecs) async {
      if (_isInactive) {
        return;
      }
      if (settings.settings.lastfmScrobbling) {
        await social.scrobbleTrack(track, timestampSecs);
      }
    };

    if (isDesktop) {
      player.onVolumeChanged = (int volume, bool muted) async {
        if (_isInactive) {
          return;
        }
        await settings.setVolumeAndMute(volume: volume, muted: muted);
      };
    }

    social.onLastFmAuthChanged = (bool connected, String? username) async {
      if (_isInactive) {
        return;
      }
      await settings.setLastFmScrobbling(
        connected,
        username: username,
        clearUsername: !connected,
      );
    };

    social.onLastFmStatusHydrated = (LastFmStatus status) async {
      if (_isInactive) {
        return;
      }
      if (!isDesktop) {
        await settings.setLastFmScrobbling(
          status.connected,
          username: status.username,
          clearUsername: !status.connected,
        );
        return;
      }
      if (!status.connected) {
        if (settings.settings.lastfmScrobbling ||
            settings.settings.lastfmUsername.isNotEmpty) {
          await settings.setLastFmScrobbling(false, clearUsername: true);
        }
      } else if (settings.settings.lastfmUsername.isEmpty) {
        await settings.setLastFmScrobbling(true, username: status.username);
      } else if (status.username != null &&
          status.username!.isNotEmpty &&
          settings.settings.lastfmUsername != status.username) {
        await settings.setLastFmScrobbling(
          settings.settings.lastfmScrobbling,
          username: status.username,
        );
      }
    };

    if (!isDesktop && mobilePlatform != null) {
      _deeplinkSub = mobilePlatform!.deeplinkEvents.listen(
        (uri) {
          if (!_isInactive) {
            unawaited(social.handleDeeplink(uri));
          }
        },
        onError: (Object _, StackTrace _) {},
      );
    }

    if (isDesktop && desktopWindow != null) {
      desktopWindow!.onCloseRequested = () {
        if (!_isInactive) {
          unawaited(handleDesktopCloseRequested());
        }
      };
      desktopWindow!.onTrayOpen = () {
        if (!_isInactive) {
          unawaited(restoreFromTray());
        }
      };
      desktopWindow!.onTrayQuit = () {
        if (!_disposed) {
          unawaited(quitApplication());
        }
      };
      desktopWindow!.onMaximizeChanged = (bool maximized) {
        if (!_disposed && _isWindowMaximized != maximized) {
          _isWindowMaximized = maximized;
          _safeNotify();
        }
      };
    }
  }

  /// Opens the core runtime (if unopened), registers Desktop OS services,
  /// loads persisted settings, bootstraps auth, and checks for OTA updates.
  Future<void> initialize({
    String? localDir,
    String? configDir,
    bool enableBackgroundTimers = true,
  }) async {
    if (_disposed || _shutdownComplete || _initialized) {
      return;
    }

    var resolvedLocal = localDir;
    var resolvedConfig = configDir;
    var resolvedCache = '';

    if (resolvedLocal == null || resolvedConfig == null) {
      if (isDesktop) {
        try {
          final paths = await bridge.desktopStoragePaths();
          resolvedLocal ??= paths.localDir;
          resolvedConfig ??= paths.configDir;
        } catch (_) {}
      } else if (mobilePlatform != null) {
        final paths = await mobilePlatform!.getStoragePaths();
        resolvedLocal ??= paths.localDir;
        resolvedConfig ??= paths.configDir;
        resolvedCache = paths.cacheDir;
      }
    }
    if (_disposed || _shutdownComplete || bridge.isDisposed) {
      return;
    }
    if (resolvedCache.isEmpty && resolvedLocal != null && resolvedLocal.isNotEmpty) {
      resolvedCache = '$resolvedLocal${Platform.pathSeparator}cache';
    }
    final mobileSettingsDir = (resolvedConfig != null && resolvedConfig.isNotEmpty)
        ? resolvedConfig
        : resolvedLocal;
    if (enableDiskCoverCache && resolvedCache.isNotEmpty) {
      SeaowCoverDiskCache.configure('$resolvedCache${Platform.pathSeparator}seaow_covers');
    }
    if (!isDesktop && mobileSettingsDir != null && mobileSettingsDir.isNotEmpty) {
      settings.hydrateMobileSettingsSync(mobileSettingsDir);
    }
    if (resolvedLocal != null && resolvedLocal.isNotEmpty) {
      _localStorageDir = resolvedLocal;
      await _loadPersistedPlaylistOrder(resolvedLocal);
    }
    if (resolvedCache.isNotEmpty) {
      final cache = StartupCacheStore(resolvedCache);
      _startupCache = cache;
      final cachedAuth = cache.readAuthSync();
      if (cachedAuth != null) {
        final key = StartupCacheStore.accountKeyFor(cachedAuth);
        auth.hydrateCachedSnapshot(cachedAuth);
        final cachedHome = cache.readHomeSync(accountKey: key, lang: settings.locale.code);
        if (cachedHome != null) {
          catalog.hydrateCachedHome(cachedHome.homePage, cachedHome.forYouNow);
        }
        final cachedLib = cache.readLibrarySync(accountKey: key);
        if (cachedLib != null) {
          library.hydrateCachedLibrary(cachedLib.entries, cachedLib.likedTracks);
        }
      }
    }

    if (!bridge.isOpen &&
        resolvedLocal != null &&
        resolvedLocal.isNotEmpty &&
        resolvedConfig != null &&
        resolvedConfig.isNotEmpty) {
      await bridge.open(localDir: resolvedLocal, configDir: resolvedConfig);
    }
    if (_disposed || _shutdownComplete || bridge.isDisposed) {
      return;
    }
    if (isDesktop) {
      await _initDesktopPlatform(enableBackgroundTimers: enableBackgroundTimers);
      if (_disposed || _shutdownComplete || bridge.isDisposed) {
        return;
      }
    }

    if (isDesktop) {
      await settings.load();
      if (_disposed || _shutdownComplete || bridge.isDisposed) {
        return;
      }
      if (!_isSecondaryInstance) {
        player.syncPersistedVolume(
          volume: settings.settings.volume,
          muted: settings.settings.muted,
        );
        await auth.bootstrap();
      }
    } else if (!_isSecondaryInstance) {
      await Future.wait<void>(<Future<void>>[
        settings.load(mobileStorageDir: mobileSettingsDir),
        player.applyAudioSettings(settings.settings.audio),
        auth.bootstrap(),
      ]);
    }
    if (_disposed || _shutdownComplete || bridge.isDisposed) {
      return;
    }

    _initialized = true;
    _safeNotify();
    if (!_isSecondaryInstance) {
      unawaited(updates.checkOnLaunchOnce());
    }
  }

  File _playlistOrderFile(String dir) =>
      File('$dir${Platform.pathSeparator}playlist_order.json');

  Future<void> _loadPersistedPlaylistOrder(String dir) async {
    try {
      final file = _playlistOrderFile(dir);
      if (!file.existsSync()) {
        return;
      }
      final raw = file.readAsStringSync();
      final decoded = jsonDecode(raw);
      if (decoded is List<dynamic> && !_disposed) {
        library.setCustomPlaylistOrder(
          decoded.map((dynamic e) => e?.toString() ?? ''),
        );
      }
    } catch (_) {
      // Ignore corrupt or unavailable playlist order file.
    }
  }

  Future<void> _savePersistedPlaylistOrder(List<String> orderedIds) async {
    final dir = _localStorageDir?.trim() ?? '';
    if (dir.isEmpty || _isInactive) {
      return;
    }
    try {
      final target = _playlistOrderFile(dir);
      target.parent.createSync(recursive: true);
      final tmp = File('${target.path}.tmp');
      tmp.writeAsStringSync(jsonEncode(orderedIds), flush: true);
      tmp.renameSync(target.path);
    } catch (_) {
      // Non-fatal if storage directory is unavailable in headless/test runs.
    }
  }

  Future<void> _initDesktopPlatform({
    required bool enableBackgroundTimers,
  }) async {
    if (_isInactive) {
      return;
    }
    var acquired = true;
    try {
      acquired = await bridge.desktopInstanceAcquire();
    } catch (_) {
      // Non-fatal if instance lock op is unavailable.
    }
    if (_isInactive) {
      return;
    }
    if (!acquired) {
      _isSecondaryInstance = true;
      _safeNotify();
      return;
    }

    if (desktopWindow != null) {
      _isWindowMaximized = await desktopWindow!.isMaximized();
      if (_isInactive) {
        return;
      }
      final hwnd = await desktopWindow!.getNativeHandle();
      if (_isInactive) {
        return;
      }
      if (hwnd != 0) {
        try {
          await bridge.desktopMediaBindHwnd(hwnd);
        } catch (_) {}
      }
    }

    if (enableBackgroundTimers && !_isInactive) {
      _wakeupTimer?.cancel();
      _wakeupTimer = Timer.periodic(_wakeupPollInterval, (_) {
        unawaited(_pollWakeupOnce());
      });
    }
  }

  Future<void> _pollWakeupOnce() async {
    if (_isInactive || !isDesktop) {
      _wakeupTimer?.cancel();
      _wakeupTimer = null;
      return;
    }
    try {
      final woke = await bridge.desktopInstancePollWakeup();
      if (woke && !_isInactive) {
        await restoreFromTray();
      }
    } catch (_) {
      // Ignore transient wakeup poll errors.
    }
  }

  /// Handles Desktop window Close (`X`) button clicks:
  /// - When `closeToTray == false` (default): quits cleanly.
  /// - When `closeToTray == true`: hides ONLY if a real native tray icon is
  ///   active; otherwise quits cleanly to prevent unreachable zombie windows.
  Future<void> handleDesktopCloseRequested() async {
    if (_disposed || !isDesktop) {
      return;
    }
    final window = desktopWindow;
    if (settings.settings.closeToTray && window != null) {
      final trayActive = await window.setTrayEnabled(
        enabled: true,
        openLabel: settings.strings.trayOpen,
        quitLabel: settings.strings.trayQuit,
      );
      if (trayActive) {
        _hiddenToTray = true;
        _safeNotify();
        await window.closeWindow();
        return;
      }
    }
    await quitApplication();
  }

  Future<void> restoreFromTray() async {
    if (_disposed) {
      return;
    }
    _hiddenToTray = false;
    _safeNotify();
    await desktopWindow?.showAndFocus();
  }

  /// Enters or exits Desktop `372x128` Mini-Player while preserving Sanctuary state.
  Future<void> toggleMiniMode({bool? enabled}) async {
    if (_disposed || !isDesktop) {
      return;
    }
    final target = enabled ?? !_isMiniMode;
    if (target == _isMiniMode) {
      return;
    }
    if (target) {
      _sanctuaryBeforeMini = player.state.expandedSanctuary;
      if (_sanctuaryBeforeMini) {
        player.setExpandedSanctuary(false);
      }
    }
    _isMiniMode = target;
    _safeNotify();
    await desktopWindow?.setMiniMode(
      enabled: target,
      alwaysOnTop: _miniAlwaysOnTop,
    );
    if (!target && _sanctuaryBeforeMini) {
      player.setExpandedSanctuary(true);
    }
  }

  Future<void> setMiniAlwaysOnTop(bool alwaysOnTop) async {
    if (_disposed || !isDesktop || _miniAlwaysOnTop == alwaysOnTop) {
      return;
    }
    _miniAlwaysOnTop = alwaysOnTop;
    _safeNotify();
    if (_isMiniMode) {
      await desktopWindow?.setAlwaysOnTop(enabled: alwaysOnTop);
    }
  }

  /// Performs clean async teardown and requests process exit on Desktop.
  Future<void> quitApplication() async {
    await shutdown();
    await desktopWindow?.forceQuit();
  }

  /// Idempotent async shutdown releasing Desktop services, closing the FFI
  /// handle, and shutting down the background worker Isolate cleanly.
  Future<void> shutdown() async {
    if (_shutdownComplete) {
      return;
    }
    _shutdownComplete = true;
    _cancelAllTimers(lockShutdown: true);
    await _deeplinkSub?.cancel();
    _deeplinkSub = null;

    try {
      if (!bridge.isDisposed) {
        try {
          await bridge.connectWsStop();
        } catch (_) {}
        try {
          await bridge.togetherWsStop();
        } catch (_) {}
      }

      if (isDesktop && !bridge.isDisposed) {
        try {
          await bridge.desktopAudioStop();
        } catch (_) {}
        try {
          await bridge.desktopMediaStop();
        } catch (_) {}
        try {
          await bridge.desktopDiscordDisconnect();
        } catch (_) {}
        if (!_isSecondaryInstance) {
          try {
            await bridge.desktopInstanceRelease();
          } catch (_) {}
        }
      }

      if (!bridge.isDisposed) {
        await bridge.dispose();
      }
    } finally {
      _cancelAllTimers(lockShutdown: true);
    }
  }

  @override
  void dispose() {
    if (_disposed) {
      return;
    }
    _disposed = true;
    _wakeupTimer?.cancel();
    _wakeupTimer = null;
    unawaited(_deeplinkSub?.cancel());
    _deeplinkSub = null;

    auth.dispose();
    catalog.dispose();
    library.dispose();
    player.dispose();
    social.dispose();
    settings.dispose();
    updates.dispose();
    desktopWindow?.dispose();

    if (!_shutdownComplete && !bridge.isDisposed) {
      _shutdownComplete = true;
      unawaited(bridge.dispose());
    }
    super.dispose();
  }
}
