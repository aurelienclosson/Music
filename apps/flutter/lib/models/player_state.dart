import 'package:flutter/foundation.dart';

import '../core/text_sanitizer.dart';
import 'json_parsers.dart';
import 'track.dart';

/// Queue repeat mode.
enum RepeatMode {
  off('off'),
  all('all'),
  one('one');

  const RepeatMode(this.wireValue);

  final String wireValue;

  static RepeatMode parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'all':
        return RepeatMode.all;
      case 'one':
        return RepeatMode.one;
      default:
        return RepeatMode.off;
    }
  }

  RepeatMode get next {
    switch (this) {
      case RepeatMode.off:
        return RepeatMode.all;
      case RepeatMode.all:
        return RepeatMode.one;
      case RepeatMode.one:
        return RepeatMode.off;
    }
  }
}

/// Queue shuffle mode.
enum ShuffleMode {
  off('off'),
  shuffle('shuffle'),
  smart('smart');

  const ShuffleMode(this.wireValue);

  final String wireValue;

  static ShuffleMode parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'shuffle':
        return ShuffleMode.shuffle;
      case 'smart':
        return ShuffleMode.smart;
      default:
        return ShuffleMode.off;
    }
  }
}

/// Desktop Sanctuary side-panel tabs (strictly 2 tabs: Lyrics and Queue).
enum DesktopPlayerTab { lyrics, queue }

/// Mobile local audio output categories ordered Bluetooth < Wired < Speaker.
enum AudioOutputKind {
  bluetooth('bluetooth', 0),
  wired('wired', 1),
  speaker('speaker', 2);

  const AudioOutputKind(this.wireValue, this.sortRank);

  final String wireValue;
  final int sortRank;

  static AudioOutputKind parse(String? raw) {
    switch (raw?.trim().toLowerCase()) {
      case 'bluetooth':
        return AudioOutputKind.bluetooth;
      case 'wired':
        return AudioOutputKind.wired;
      default:
        return AudioOutputKind.speaker;
    }
  }
}

/// Local hardware audio output device exposed by Android Bluetooth/audio router.
@immutable
class AudioOutputDevice implements Comparable<AudioOutputDevice> {
  const AudioOutputDevice({
    required this.id,
    required this.name,
    required this.kind,
    this.active = false,
  });

  factory AudioOutputDevice.fromJson(Map<String, dynamic> json) {
    return AudioOutputDevice(
      id: (json['id']?.toString() ?? '').trim(),
      name: sanitizeDisplayText(json['name']?.toString() ?? '').trim(),
      kind: AudioOutputKind.parse(json['kind']?.toString()),
      active: json['active'] == true,
    );
  }

  final String id;
  final String name;
  final AudioOutputKind kind;
  final bool active;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'id': id,
    'name': name,
    'kind': kind.wireValue,
    'active': active,
  };

  /// Deterministic sort: Bluetooth < Wired < Speaker, then active first, then name.
  @override
  int compareTo(AudioOutputDevice other) {
    final rankDiff = kind.sortRank.compareTo(other.kind.sortRank);
    if (rankDiff != 0) {
      return rankDiff;
    }
    if (active != other.active) {
      return active ? -1 : 1;
    }
    return name.toLowerCase().compareTo(other.name.toLowerCase());
  }

  static List<AudioOutputDevice> sortedList(
    Iterable<AudioOutputDevice> devices,
  ) {
    final sorted = devices.toList()..sort();
    return List<AudioOutputDevice>.unmodifiable(sorted);
  }

  @override
  bool operator ==(Object other) {
    return identical(this, other) ||
        other is AudioOutputDevice &&
            id == other.id &&
            name == other.name &&
            kind == other.kind &&
            active == other.active;
  }

  @override
  int get hashCode => Object.hash(id, name, kind, active);
}

/// Mobile sleep timer state (unused on Desktop).
@immutable
class SleepTimerState {
  const SleepTimerState({
    this.remainingSeconds,
    this.endOfTrack = false,
  });

  final int? remainingSeconds;
  final bool endOfTrack;

  bool get isActive =>
      endOfTrack || (remainingSeconds != null && remainingSeconds! > 0);

  SleepTimerState copyWith({
    int? remainingSeconds,
    bool clearRemaining = false,
    bool? endOfTrack,
  }) {
    return SleepTimerState(
      remainingSeconds: clearRemaining
          ? null
          : (remainingSeconds ?? this.remainingSeconds),
      endOfTrack: endOfTrack ?? this.endOfTrack,
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    if (remainingSeconds != null) 'remainingSeconds': remainingSeconds,
    'endOfTrack': endOfTrack,
  };
}

/// Lyrics loading and display state for the active track.
@immutable
class LyricsState {
  const LyricsState({
    this.trackId,
    this.data = const LyricsData(),
    this.loading = false,
    this.error,
  });

  final String? trackId;
  final LyricsData data;
  final bool loading;
  final String? error;

  LyricsState copyWith({
    String? trackId,
    LyricsData? data,
    bool? loading,
    String? error,
    bool clearError = false,
  }) {
    return LyricsState(
      trackId: trackId ?? this.trackId,
      data: data ?? this.data,
      loading: loading ?? this.loading,
      error: clearError ? null : (error ?? this.error),
    );
  }
}

/// Mobile video clip playback state (strictly disabled on Desktop).
@immutable
class VideoClipState {
  const VideoClipState({
    this.trackId,
    this.videoId,
    this.stream,
    this.loading = false,
    this.error,
  });

  final String? trackId;
  final String? videoId;
  final ResolvedVideoStream? stream;
  final bool loading;
  final String? error;
}

/// Snapshot returned by `desktop_audio_poll_state`.
@immutable
class DesktopAudioPollSnapshot {
  const DesktopAudioPollSnapshot({
    this.positionSeconds = 0.0,
    this.durationSeconds = 0.0,
    this.playing = false,
    this.buffering = false,
    this.ended = false,
    this.playbackError,
    this.playbackRestarted = false,
    this.volume = 78,
    this.muted = false,
    this.crossfading = false,
  });

  factory DesktopAudioPollSnapshot.fromJson(Map<String, dynamic> json) {
    final posRaw =
        json['positionSecs'] ?? json['positionSeconds'] ?? json['position_secs'];
    final durRaw =
        json['durationSecs'] ?? json['durationSeconds'] ?? json['duration_secs'];
    final pos = parseDouble(posRaw, fallback: 0.0, min: 0.0, max: 864000.0);
    final dur = parseDouble(durRaw, fallback: 0.0, min: 0.0, max: 864000.0);
    final vol = parseRoundedInt(json['volume'], fallback: 78, min: 0, max: 100);
    final errRaw = parseNullableString(json['playbackError']);

    return DesktopAudioPollSnapshot(
      positionSeconds: pos,
      durationSeconds: dur,
      playing: parseBool(json['playing']),
      buffering: parseBool(json['buffering']),
      ended: parseBool(json['ended']),
      playbackError: errRaw,
      playbackRestarted: parseBool(json['playbackRestarted']),
      volume: vol,
      muted: parseBool(json['muted']),
      crossfading: parseBool(json['crossfading']),
    );
  }

  final double positionSeconds;
  final double durationSeconds;
  final bool playing;
  final bool buffering;
  final bool ended;
  final String? playbackError;
  final bool playbackRestarted;
  final int volume;
  final bool muted;
  final bool crossfading;
}

/// Unified reactive player state shared across Mobile and Desktop shells.
@immutable
class PlayerStateSnapshot {
  const PlayerStateSnapshot({
    this.queue = const <TrackItem>[],
    this.currentIndex = -1,
    this.playing = false,
    this.buffering = false,
    this.positionSeconds = 0.0,
    this.durationSeconds = 0.0,
    this.repeatMode = RepeatMode.off,
    this.shuffleMode = ShuffleMode.off,
    this.focusMode = false,
    this.volume = 78,
    this.muted = false,
    this.localOutputs = const <AudioOutputDevice>[],
    this.activeOutputLabel,
    this.activeOutputKind,
    this.activeRemoteDeviceId,
    this.sleepTimer = const SleepTimerState(),
    this.lyrics = const LyricsState(),
    this.hasVideoClip = false,
    this.videoClipModeActive = false,
    this.videoClipState = const VideoClipState(),
    this.desktopTab = DesktopPlayerTab.lyrics,
    this.rightDockOpen = false,
    this.expandedSanctuary = false,
    this.playbackError,
  });

  factory PlayerStateSnapshot.fromNativeJson(Map<String, dynamic> json) {
    final queue = <TrackItem>[];
    for (final item in parseList(json['queue'])) {
      final map = parseMap(item);
      if (map != null) {
        queue.add(TrackItem.fromJson(map));
      }
    }

    final rawIndex = parseInt(json['currentIndex'], fallback: -1);
    final clampedIndex = queue.isEmpty
        ? -1
        : rawIndex.clamp(0, queue.length - 1);

    final durRaw = json['durationSeconds'] ?? json['durationSecs'];
    final duration = parseDouble(durRaw, fallback: 0.0, min: 0.0, max: 864000.0);
    final posRaw = json['positionSeconds'] ?? json['positionSecs'];
    final rawPos = parseDouble(posRaw, fallback: 0.0);
    final position = duration > 0
        ? rawPos.clamp(0.0, duration)
        : rawPos.clamp(0.0, 864000.0);

    final outputs = <AudioOutputDevice>[];
    for (final item in parseList(json['localOutputs'])) {
      final map = parseMap(item);
      if (map != null) {
        outputs.add(AudioOutputDevice.fromJson(map));
      }
    }

    final sleepRemaining = parseNullableInt(json['sleepTimerRemainingSeconds']);
    final sleepEnd = parseBool(json['sleepTimerEndOfTrack']);
    final currentTrack =
        clampedIndex >= 0 && clampedIndex < queue.length
            ? queue[clampedIndex]
            : null;

    return PlayerStateSnapshot(
      queue: List<TrackItem>.unmodifiable(queue),
      currentIndex: clampedIndex,
      playing: parseBool(json['playing']),
      buffering: parseBool(json['buffering']),
      positionSeconds: position,
      durationSeconds: duration,
      repeatMode: RepeatMode.parse(
        (json['repeatMode'] ?? json['repeat'])?.toString(),
      ),
      shuffleMode: ShuffleMode.parse(json['shuffleMode']?.toString()),
      focusMode: parseBool(json['focusMode']),
      volume: parseRoundedInt(json['volume'], fallback: 100, min: 0, max: 100),
      muted: parseBool(json['muted']),
      localOutputs: AudioOutputDevice.sortedList(outputs),
      activeOutputLabel: sanitizeNullableDisplayText(
        json['activeOutputLabel']?.toString(),
      ),
      activeOutputKind: json['activeOutputKind']?.toString(),
      activeRemoteDeviceId: json['activeRemoteDeviceId']?.toString(),
      sleepTimer: SleepTimerState(
        remainingSeconds: sleepRemaining,
        endOfTrack: sleepEnd,
      ),
      hasVideoClip:
          parseBool(json['hasVideoClip']) ||
          (currentTrack?.hasVideoClip ?? false),
      playbackError: sanitizeNullableDisplayText(
        json['playbackError']?.toString(),
      ),
    );
  }

  final List<TrackItem> queue;
  final int currentIndex;
  final bool playing;
  final bool buffering;
  final double positionSeconds;
  final double durationSeconds;
  final RepeatMode repeatMode;
  final ShuffleMode shuffleMode;
  final bool focusMode;
  final int volume;
  final bool muted;
  final List<AudioOutputDevice> localOutputs;
  final String? activeOutputLabel;
  final String? activeOutputKind;
  final String? activeRemoteDeviceId;
  final SleepTimerState sleepTimer;
  final LyricsState lyrics;
  final bool hasVideoClip;
  final bool videoClipModeActive;
  final VideoClipState videoClipState;
  final DesktopPlayerTab desktopTab;
  final bool rightDockOpen;
  final bool expandedSanctuary;
  final String? playbackError;

  TrackItem? get currentTrack {
    if (currentIndex < 0 || currentIndex >= queue.length) {
      return null;
    }
    return queue[currentIndex];
  }

  bool get hasTrack => currentTrack != null;

  double get progressFraction {
    if (durationSeconds <= 0.0 ||
        !durationSeconds.isFinite ||
        !positionSeconds.isFinite) {
      return 0.0;
    }
    return (positionSeconds / durationSeconds).clamp(0.0, 1.0);
  }

  PlayerStateSnapshot copyWith({
    List<TrackItem>? queue,
    int? currentIndex,
    bool? playing,
    bool? buffering,
    double? positionSeconds,
    double? durationSeconds,
    RepeatMode? repeatMode,
    ShuffleMode? shuffleMode,
    bool? focusMode,
    int? volume,
    bool? muted,
    List<AudioOutputDevice>? localOutputs,
    String? activeOutputLabel,
    String? activeOutputKind,
    String? activeRemoteDeviceId,
    bool clearActiveRemote = false,
    SleepTimerState? sleepTimer,
    LyricsState? lyrics,
    bool? hasVideoClip,
    bool? videoClipModeActive,
    VideoClipState? videoClipState,
    DesktopPlayerTab? desktopTab,
    bool? rightDockOpen,
    bool? expandedSanctuary,
    String? playbackError,
    bool clearPlaybackError = false,
  }) {
    final nextQueue = queue ?? this.queue;
    final rawIdx = currentIndex ?? this.currentIndex;
    final nextIdx = nextQueue.isEmpty ? -1 : rawIdx.clamp(0, nextQueue.length - 1);
    final rawDur = durationSeconds ?? this.durationSeconds;
    final nextDur = rawDur.isFinite ? rawDur.clamp(0.0, 864000.0) : 0.0;
    final rawPos = positionSeconds ?? this.positionSeconds;
    final finitePos = rawPos.isFinite ? rawPos : 0.0;
    final nextPos = nextDur > 0
        ? finitePos.clamp(0.0, nextDur)
        : finitePos.clamp(0.0, 864000.0);

    return PlayerStateSnapshot(
      queue: List<TrackItem>.unmodifiable(nextQueue),
      currentIndex: nextIdx,
      playing: playing ?? this.playing,
      buffering: buffering ?? this.buffering,
      positionSeconds: nextPos,
      durationSeconds: nextDur,
      repeatMode: repeatMode ?? this.repeatMode,
      shuffleMode: shuffleMode ?? this.shuffleMode,
      focusMode: focusMode ?? this.focusMode,
      volume: (volume ?? this.volume).clamp(0, 100),
      muted: muted ?? this.muted,
      localOutputs: localOutputs ?? this.localOutputs,
      activeOutputLabel: activeOutputLabel ?? this.activeOutputLabel,
      activeOutputKind: activeOutputKind ?? this.activeOutputKind,
      activeRemoteDeviceId: clearActiveRemote
          ? null
          : (activeRemoteDeviceId ?? this.activeRemoteDeviceId),
      sleepTimer: sleepTimer ?? this.sleepTimer,
      lyrics: lyrics ?? this.lyrics,
      hasVideoClip: hasVideoClip ?? this.hasVideoClip,
      videoClipModeActive: videoClipModeActive ?? this.videoClipModeActive,
      videoClipState: videoClipState ?? this.videoClipState,
      desktopTab: desktopTab ?? this.desktopTab,
      rightDockOpen: rightDockOpen ?? this.rightDockOpen,
      expandedSanctuary: expandedSanctuary ?? this.expandedSanctuary,
      playbackError: clearPlaybackError
          ? null
          : (playbackError ?? this.playbackError),
    );
  }

  Map<String, dynamic> toJson() => <String, dynamic>{
    'queue': queue.map((t) => t.toJson()).toList(growable: false),
    'currentIndex': currentIndex,
    'playing': playing,
    'buffering': buffering,
    'positionSeconds': positionSeconds,
    'durationSeconds': durationSeconds,
    'repeatMode': repeatMode.wireValue,
    'shuffleMode': shuffleMode.wireValue,
    'focusMode': focusMode,
    'volume': volume,
    'muted': muted,
    'localOutputs': localOutputs.map((o) => o.toJson()).toList(growable: false),
    if (activeOutputLabel != null) 'activeOutputLabel': activeOutputLabel,
    if (activeOutputKind != null) 'activeOutputKind': activeOutputKind,
    if (activeRemoteDeviceId != null)
      'activeRemoteDeviceId': activeRemoteDeviceId,
    if (sleepTimer.remainingSeconds != null)
      'sleepTimerRemainingSeconds': sleepTimer.remainingSeconds,
    'sleepTimerEndOfTrack': sleepTimer.endOfTrack,
    'hasVideoClip': hasVideoClip,
  };
}
