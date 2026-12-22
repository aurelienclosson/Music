import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/platform_channels.dart';
import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../l10n/seaow_strings.dart';
import '../models/social.dart';

/// Manages user authentication, Google sign-in dispatch, and sign-out cleanup.
class AuthController extends ChangeNotifier {
  AuthController({
    required this._bridge,
    required this._stringsProvider,
    required this.isDesktop,
    this._mobilePlatform,
    this.onSignedIn,
    this.onSignedOut,
  });

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final bool isDesktop;
  final MobilePlatformGateway? _mobilePlatform;

  Future<void> Function()? onSignedIn;
  Future<void> Function()? onSignedOut;
  void Function(AuthSnapshot snapshot)? onAuthSnapshotResolved;

  AuthSnapshot _snapshot = const AuthSnapshot();
  bool _initialized = false;
  bool _busy = false;
  String? _errorMessage;
  int _authEpoch = 0;
  bool _shutdownLocked = false;
  bool _disposed = false;

  AuthSnapshot get snapshot => _snapshot;
  bool get signedIn => _snapshot.signedIn;
  bool get initialized => _initialized;
  bool get busy => _busy;
  String? get errorMessage => _errorMessage;
  String get firstName => _snapshot.firstName;
  String get initials => _snapshot.initials;
  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Permanently invalidates in-flight auth operations during shutdown.
  void lockShutdown() {
    _shutdownLocked = true;
    _authEpoch++;
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  /// Hydrates a cached public display profile synchronously on cold start so
  /// the shell renders immediately while the live session verifies in background.
  void hydrateCachedSnapshot(AuthSnapshot cached) {
    if (_disposed || _initialized || !cached.signedIn) {
      return;
    }
    _snapshot = cached;
    _safeNotify();
  }

  /// Loads persisted authentication state and warms resolver when signed in.
  Future<void> bootstrap() async {
    if (_isInactive) {
      return;
    }
    final epoch = ++_authEpoch;
    final previousAccountId = _snapshot.accountId;
    final wasSignedIn = _snapshot.signedIn;
    try {
      final snapshot = await _bridge.authSnapshot();
      if (_isInactive || epoch != _authEpoch) {
        return;
      }
      _snapshot = snapshot;
      _errorMessage = null;
      onAuthSnapshotResolved?.call(snapshot);
    } catch (error) {
      if (!_isInactive && epoch == _authEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
    } finally {
      if (!_isInactive && epoch == _authEpoch) {
        _initialized = true;
        _safeNotify();
      }
    }

    if (_isInactive || epoch != _authEpoch) {
      return;
    }
    final switchedOrSignedOut =
        wasSignedIn &&
        (!_snapshot.signedIn ||
            (previousAccountId != null &&
                previousAccountId.isNotEmpty &&
                _snapshot.accountId != null &&
                _snapshot.accountId!.isNotEmpty &&
                previousAccountId != _snapshot.accountId));
    if (switchedOrSignedOut) {
      await onSignedOut?.call();
    }
    if (_snapshot.signedIn && !_isInactive && epoch == _authEpoch) {
      unawaited(_backgroundRefresh());
      await onSignedIn?.call();
    }
  }

  Future<void> _backgroundRefresh() async {
    if (_isInactive) {
      return;
    }
    final epoch = _authEpoch;
    final wasSignedIn = _snapshot.signedIn;
    try {
      final refreshed = await _bridge.refreshSession();
      if (_isInactive || epoch != _authEpoch) {
        return;
      }
      _snapshot = refreshed;
      _safeNotify();
      if (refreshed.signedIn) {
        if (_isInactive || epoch != _authEpoch) {
          return;
        }
        await _bridge.warmResolver();
      } else if (wasSignedIn) {
        if (_isInactive || epoch != _authEpoch) {
          return;
        }
        await onSignedOut?.call();
      }
    } catch (_) {
      // Background warm-up failures are non-fatal; surface only on user action.
    }
  }

  /// Initiates Google Sign-In on Mobile (ephemeral WebView) or Desktop (browser).
  Future<bool> signInWithGoogle({
    bool switchAccount = false,
    bool darkTheme = true,
  }) async {
    if (_isInactive || _busy) {
      return false;
    }
    final epoch = ++_authEpoch;
    _busy = true;
    _errorMessage = null;
    _safeNotify();

    try {
      if (!isDesktop && _mobilePlatform != null) {
        final result = await _mobilePlatform.startGoogleSignIn(
          darkTheme: darkTheme,
          lang: _bridge.languageCode,
          switchAccount: switchAccount,
        );
        if (_isInactive || epoch != _authEpoch) {
          return false;
        }
        if (result.cancelled) {
          _errorMessage = null;
          return false;
        }
        if (!result.ok) {
          _errorMessage = result.error != null
              ? ProtocolConstants.mapRawSentinel(
                  result.error!,
                  _stringsProvider(),
                )
              : _stringsProvider().errorAuthFailed;
          return false;
        }
        final fetched = await _bridge.authSnapshot();
        if (_isInactive || epoch != _authEpoch) {
          return false;
        }
        _snapshot = fetched;
      } else if (isDesktop) {
        final result = await _bridge.desktopGoogleAuthStart();
        if (_isInactive || epoch != _authEpoch) {
          return false;
        }
        final fetched = result.signedIn
            ? result
            : await _bridge.authSnapshot();
        if (_isInactive || epoch != _authEpoch) {
          return false;
        }
        _snapshot = fetched;
      } else {
        _errorMessage = _stringsProvider().errorAuthFailed;
        return false;
      }

      if (_snapshot.signedIn) {
        _errorMessage = null;
        onAuthSnapshotResolved?.call(_snapshot);
        unawaited(_bridge.warmResolver().catchError((_) {}));
        await onSignedIn?.call();
        return true;
      }
      _errorMessage = _stringsProvider().errorAuthFailed;
      return false;
    } catch (error) {
      if (!_isInactive && epoch == _authEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return false;
    } finally {
      if (!_disposed && epoch == _authEpoch) {
        _busy = false;
        _safeNotify();
      }
    }
  }

  /// Cancels an active Desktop browser sign-in flow.
  Future<void> cancelSignIn() async {
    if (_disposed) {
      return;
    }
    final epoch = ++_authEpoch;
    if (isDesktop && !_shutdownLocked && !_bridge.isDisposed) {
      try {
        await _bridge.desktopGoogleAuthCancel();
      } catch (_) {
        // Ignore cancellation errors if no flow is running.
      }
    }
    if (!_disposed && epoch == _authEpoch) {
      _busy = false;
      _errorMessage = null;
      _safeNotify();
    }
  }

  /// Signs out of the current account and notifies listeners to clear state.
  Future<SignOutResult?> signOut() async {
    if (_isInactive) {
      return null;
    }
    final epoch = ++_authEpoch;
    _busy = true;
    _errorMessage = null;
    _safeNotify();
    try {
      final result = await _bridge.signOut();
      if (_isInactive || epoch != _authEpoch) {
        return result;
      }
      _snapshot = const AuthSnapshot();
      await onSignedOut?.call();
      return result;
    } catch (error) {
      if (!_isInactive && epoch == _authEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
      return null;
    } finally {
      if (!_disposed && epoch == _authEpoch) {
        _busy = false;
        _safeNotify();
      }
    }
  }

  void clearError() {
    if (_errorMessage != null) {
      _errorMessage = null;
      _safeNotify();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _shutdownLocked = true;
    _authEpoch++;
    super.dispose();
  }
}
