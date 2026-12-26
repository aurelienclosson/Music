import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/platform_channels.dart';
import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/settings.dart';
import '../models/update_state.dart';

/// Unified OTA update controller for Mobile (Android direct/store) and Desktop.
class UpdateController extends ChangeNotifier {
  UpdateController({
    required this._bridge,
    required this._stringsProvider,
    required this.isDesktop,
    this.currentVersion = '2.4.10',
    this._mobilePlatform,
    this._channelProvider,
    SeaowAppChannel? installedChannel,
  }) : installedChannel = installedChannel ?? activeSeaowChannel() {
    if (!isDesktop && _mobilePlatform != null) {
      _updateSub = _mobilePlatform.updateEvents.listen(
        _onMobileUpdateEvent,
        onError: (Object _, StackTrace _) {},
      );
    }
  }

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final bool isDesktop;
  final String currentVersion;
  final MobilePlatformGateway? _mobilePlatform;
  final SeaowAppChannel Function()? _channelProvider;
  final SeaowAppChannel installedChannel;

  StreamSubscription<UpdateState>? _updateSub;
  UpdateState _state = const UpdateState();
  bool _launchCheckTriggered = false;
  bool _bannerDismissed = false;
  bool _shutdownLocked = false;
  bool _disposed = false;

  UpdateState get state => _state;
  SeaowAppChannel get selectedChannel =>
      _channelProvider?.call() ?? installedChannel;
  bool get isChannelSwitchPending => selectedChannel != installedChannel;
  bool get bannerDismissed => _bannerDismissed;
  bool get isBannerVisible => _state.isVisibleBanner && !_bannerDismissed;
  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Permanently halts update checks and installer launches during shutdown.
  void lockShutdown() {
    _shutdownLocked = true;
    unawaited(_updateSub?.cancel());
    _updateSub = null;
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  void _applyIncomingState(UpdateState next) {
    final versionChanged =
        next.availableVersion != null &&
        next.availableVersion != _state.availableVersion;
    final stageChangedToActive =
        next.stage != _state.stage &&
        next.stage != UpdateStage.idle &&
        next.stage != UpdateStage.checking;
    if (versionChanged || stageChangedToActive) {
      _bannerDismissed = false;
    }
    _state = next;
  }

  void _onMobileUpdateEvent(UpdateState next) {
    if (_isInactive) {
      return;
    }
    _applyIncomingState(next);
    _safeNotify();
  }

  /// Runs a single background update check on launch (guarded against repeats).
  Future<void> checkOnLaunchOnce() async {
    if (_isInactive || _launchCheckTriggered) {
      return;
    }
    _launchCheckTriggered = true;
    await checkForUpdates();
  }

  /// Switches the target update channel, clears stale channel state, and checks
  /// the newly selected feed immediately.
  Future<void> switchChannel(SeaowAppChannel next) async {
    if (_isInactive || _state.isStoreManaged) {
      return;
    }
    _bannerDismissed = false;
    _state = UpdateState(
      distributionFlavor: _state.distributionFlavor,
      isStoreManaged: _state.isStoreManaged,
      storeDisplayName: _state.storeDisplayName,
    );
    _safeNotify();
    await checkForUpdates(channelOverride: next);
  }

  /// Checks for an available update and stages it quietly on Desktop.
  Future<void> checkForUpdates({SeaowAppChannel? channelOverride}) async {
    if (_isInactive ||
        _state.isStoreManaged ||
        _state.checking ||
        (!isDesktop && _mobilePlatform == null)) {
      return;
    }
    final targetChannel = channelOverride ?? selectedChannel;
    _state = _state.copyWith(
      stage: UpdateStage.checking,
      checking: true,
      clearReason: true,
    );
    _safeNotify();

    try {
      if (!isDesktop && _mobilePlatform != null) {
        var next = await _mobilePlatform.updateCheck(
          channel: targetChannel.wireValue,
        );
        if (_isInactive) {
          return;
        }
        next ??= await _mobilePlatform.updateGetState();
        if (!_isInactive && next != null) {
          _applyIncomingState(next);
        }
      } else if (isDesktop) {
        final next = await _bridge.desktopUpdateCheckAndStage(
          currentVersion: currentVersion,
          channel: targetChannel.wireValue,
          installedChannel: installedChannel.wireValue,
        );
        if (!_isInactive) {
          _applyIncomingState(next);
        }
      }
    } catch (error) {
      if (!_isInactive) {
        _state = _state.copyWith(
          stage: UpdateStage.error,
          checking: false,
          reason: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
      }
    } finally {
      if (!_isInactive) {
        _state = _state.copyWith(checking: false);
        _safeNotify();
      }
    }
  }

  /// Refreshes current staged update status without initiating a network check.
  Future<void> refreshStatus() async {
    if (_isInactive) {
      return;
    }
    try {
      if (!isDesktop && _mobilePlatform != null) {
        final next = await _mobilePlatform.updateGetState();
        if (!_isInactive && next != null) {
          _applyIncomingState(next);
          _safeNotify();
        }
      } else if (isDesktop) {
        final next = await _bridge.desktopUpdateStatus();
        if (!_isInactive) {
          _applyIncomingState(next);
          _safeNotify();
        }
      }
    } catch (_) {
      // Status refresh is best-effort.
    }
  }

  /// Starts download or 1-click install when [UpdateState.canStart] is true.
  Future<bool> startOrInstallUpdate() async {
    if (_isInactive || _state.isStoreManaged || !_state.canStart) {
      return false;
    }
    try {
      if (!isDesktop && _mobilePlatform != null) {
        await _mobilePlatform.updateStart();
        return !_isInactive;
      } else if (isDesktop) {
        if (_state.stage == UpdateStage.ready) {
          return await _bridge.desktopUpdateInstallAndRestart();
        }
        final staged = await _bridge.desktopUpdateCheckAndStage(
          currentVersion: currentVersion,
          channel: selectedChannel.wireValue,
          installedChannel: installedChannel.wireValue,
        );
        if (_isInactive) {
          return false;
        }
        _applyIncomingState(staged);
        _safeNotify();
        if (_isInactive) {
          return false;
        }
        if (staged.stage == UpdateStage.ready) {
          return await _bridge.desktopUpdateInstallAndRestart();
        }
        return true;
      }
      return false;
    } catch (error) {
      if (!_isInactive) {
        _state = _state.copyWith(
          stage: UpdateStage.error,
          reason: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
        _safeNotify();
      }
      return false;
    }
  }

  Future<void> retryConfirmation() async {
    if (_isInactive || isDesktop || _mobilePlatform == null) {
      return;
    }
    await _mobilePlatform.updateRetryConfirmation();
  }

  Future<void> dismissBanner() async {
    if (_disposed) {
      return;
    }
    _bannerDismissed = true;
    _safeNotify();
    if (!isDesktop && _mobilePlatform != null && !_isInactive) {
      await _mobilePlatform.updateDismiss();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _shutdownLocked = true;
    unawaited(_updateSub?.cancel());
    super.dispose();
  }
}
