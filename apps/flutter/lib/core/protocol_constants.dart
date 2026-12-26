import '../l10n/seaow_strings.dart';
import 'seaow_core_exception.dart';

/// Platform channel names, URL scheme prefixes, and raw protocol sentinel
/// translations isolated inside `lib/core/`.
abstract final class ProtocolConstants {
  static const String androidPlatformChannel = 'com.seaow.music/platform';
  static const String androidPlayerEventsChannel =
      'com.seaow.music/player_events';
  static const String androidUpdateEventsChannel =
      'com.seaow.music/update_events';
  static const String androidAudioOutputEventsChannel =
      'com.seaow.music/audio_output_events';
  static const String androidDeeplinkEventsChannel =
      'com.seaow.music/deeplink_events';
  static const String androidVideoClipViewType = 'seaow/video_clip_view';

  static const String desktopWindowChannel = 'com.seaow.music/desktop_window';

  static const String seaoCoverScheme = 'seao://';
  static const String connectDeeplinkPrefix = 'seaow://connect/pair';

  /// Maps raw auth or runtime error strings / exceptions into plain,
  /// zero-jargon localized copy from [strings].
  static String mapErrorToConsumerMessage(
    Object error,
    SeaowStrings strings, {
    bool isLastFm = false,
  }) {
    if (error is SeaowCoreException) {
      return _mapCoreException(error, strings, isLastFm: isLastFm);
    }
    return mapRawSentinel(error.toString(), strings, isLastFm: isLastFm);
  }

  static String _mapCoreException(
    SeaowCoreException error,
    SeaowStrings strings, {
    required bool isLastFm,
  }) {
    switch (error.kind) {
      case SeaowCoreErrorKind.signInRequired:
        return strings.errorSignInRequired;
      case SeaowCoreErrorKind.premiumRequired:
        return strings.errorPremiumRequired;
      case SeaowCoreErrorKind.authRejected:
        return isLastFm ? strings.errorLastFmInvalid : strings.errorSessionExpired;
      case SeaowCoreErrorKind.network:
        return strings.errorNetwork;
      case SeaowCoreErrorKind.crypto:
        return strings.errorStorage;
      case SeaowCoreErrorKind.invalidArgument:
      case SeaowCoreErrorKind.invalidJson:
        if (error.op == 'derive_together_short_code') {
          return strings.errorInvalidInviteCode;
        }
        if (error.op == 'connect_pair_claim') {
          return strings.errorInvalidPairCode;
        }
        final mappedInvalid = _tryMapRawSentinel(
          error.message,
          strings,
          isLastFm: isLastFm,
        );
        return mappedInvalid ??
            _cleanOrFallback(error.message, strings.errorGeneric);
      case SeaowCoreErrorKind.runtime:
        final mappedRuntime = _tryMapRawSentinel(
          error.message,
          strings,
          isLastFm: isLastFm,
        );
        return mappedRuntime ??
            _cleanOrFallback(error.message, strings.errorGeneric);
    }
  }

  /// Translates raw backend or browser-auth sentinel strings into consumer copy.
  static String mapRawSentinel(
    String raw,
    SeaowStrings strings, {
    bool isLastFm = false,
  }) {
    final mapped = _tryMapRawSentinel(raw, strings, isLastFm: isLastFm);
    if (mapped != null) {
      return mapped;
    }
    return strings.errorGeneric;
  }

  static String? _tryMapRawSentinel(
    String raw,
    SeaowStrings strings, {
    required bool isLastFm,
  }) {
    final trimmed = raw.trim();
    if (trimmed.isEmpty) {
      return null;
    }
    final upper = trimmed.toUpperCase();
    final lower = trimmed.toLowerCase();
    if (upper.contains('NO_BROWSER_FOUND')) {
      return strings.errorAuthNoBrowser;
    }
    if (upper.contains('WINDOW_CLOSED') ||
        lower.contains('window closed') ||
        lower.contains('browser closed')) {
      return strings.errorAuthWindowClosed;
    }
    if (upper.contains('TIMEOUT') ||
        lower.contains('timed out') ||
        lower.contains('timeout') ||
        lower.contains('awaiting_result')) {
      return strings.errorAuthTimeout;
    }
    if (upper.contains('LAUNCH_FAILED')) {
      return strings.errorAuthLaunchFailed;
    }
    if (lower.contains('service_unavailable') ||
        lower.contains('network') ||
        lower.contains('socket') ||
        lower.contains('connection')) {
      return strings.errorNetwork;
    }
    if (lower.contains('account_mismatch') ||
        lower.contains('auth_rejected') ||
        lower.contains('invalid_credentials') ||
        lower.contains('unauthorized')) {
      return isLastFm ? strings.errorLastFmInvalid : strings.errorSessionExpired;
    }
    if (lower.contains('chunk_authentication_failed') ||
        lower.contains('blocked_stream_host')) {
      return strings.errorPlayback;
    }
    if (lower.contains('channel_downgrade_reinstall')) {
      return strings.aboutChannelDowngradeAndroid;
    }
    return null;
  }

  static String _cleanOrFallback(String message, String fallback) {
    final trimmed = message.trim();
    if (trimmed.isEmpty) {
      return fallback;
    }
    final lower = trimmed.toLowerCase();
    const technicalTokens = <String>[
      'ffi',
      'libmpv',
      'exoplayer',
      'media3',
      'innertube',
      '.seao',
      'chacha20',
      'poly1305',
      'aes-256',
      'minisign',
      'lufs',
      'lavfi',
      'tasteengine',
      'smart flow',
      'webview2',
      'authuser',
      '/data/user/',
      '%appdata%',
      'c:\\users\\',
    ];
    for (final token in technicalTokens) {
      if (lower.contains(token)) {
        return fallback;
      }
    }
    return trimmed;
  }
}
