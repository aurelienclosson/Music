import 'dart:math' as math;

import '../models/social.dart';
import '../models/track.dart';

/// Classifies a track playback transition into a listening feedback signal.
ListeningSignalKind? classifyTrackTransition({
  required double listenedSeconds,
  required double durationSeconds,
  required bool naturalEnd,
  bool isReplay = false,
}) {
  if (isReplay) {
    return ListeningSignalKind.replayed;
  }
  if (naturalEnd) {
    return ListeningSignalKind.completed;
  }
  final safeListened = listenedSeconds.isFinite
      ? math.max(0.0, listenedSeconds)
      : 0.0;
  final safeDuration = durationSeconds.isFinite
      ? math.max(0.0, durationSeconds)
      : 0.0;

  if (safeDuration <= 0.0) {
    if (safeListened >= 180.0) {
      return ListeningSignalKind.completed;
    }
    if (safeListened > 0.0 && safeListened < 12.0) {
      return ListeningSignalKind.fastSkip;
    }
    return null;
  }

  final ratio = safeListened / safeDuration;
  if (ratio >= 0.80 || safeListened >= 180.0) {
    return ListeningSignalKind.completed;
  }
  if (safeListened < 12.0 || ratio < 0.15) {
    return ListeningSignalKind.fastSkip;
  }
  if (ratio >= 0.60) {
    return ListeningSignalKind.lateSkip;
  }
  return null;
}

/// Returns true when Last.fm scrobble criteria are met (`duration >= 30s` and
/// `listened >= min(duration * 0.5, 240s)`).
bool shouldScrobbleTrack({
  required double listenedSeconds,
  required double durationSeconds,
}) {
  if (!listenedSeconds.isFinite || !durationSeconds.isFinite) {
    return false;
  }
  if (durationSeconds < 30.0) {
    return false;
  }
  final threshold = math.min(durationSeconds * 0.5, 240.0);
  return listenedSeconds >= threshold;
}

/// Finds the active synced lyric line index for [positionSeconds], or `-1`.
int findActiveLyricIndex(List<LyricLine> lines, double positionSeconds) {
  if (lines.isEmpty || !positionSeconds.isFinite || positionSeconds < 0.0) {
    return -1;
  }
  final posMs = (positionSeconds * 1000.0).round();
  var active = -1;
  for (var i = 0; i < lines.length; i++) {
    final start = lines[i].startMs;
    if (start != null && start <= posMs) {
      active = i;
    }
  }
  return active;
}

/// Formats seconds as `m:ss` (or `h:mm:ss` for >= 1 hour) with safe clamping.
String formatDurationSeconds(double seconds) {
  if (!seconds.isFinite || seconds <= 0.0) {
    return '0:00';
  }
  final total = seconds.floor();
  final hours = total ~/ 3600;
  final minutes = (total % 3600) ~/ 60;
  final secs = total % 60;
  final secStr = secs.toString().padLeft(2, '0');
  if (hours > 0) {
    final minStr = minutes.toString().padLeft(2, '0');
    return '$hours:$minStr:$secStr';
  }
  return '$minutes:$secStr';
}

/// Inserts [track] immediately after [currentIndex] (or at index 0 if empty).
List<TrackItem> insertPlayNext(
  List<TrackItem> queue,
  int currentIndex,
  TrackItem track,
) {
  final next = List<TrackItem>.from(queue);
  if (next.isEmpty) {
    next.add(track);
    return List<TrackItem>.unmodifiable(next);
  }
  final insertAt = (currentIndex + 1).clamp(0, next.length);
  next.insert(insertAt, track);
  return List<TrackItem>.unmodifiable(next);
}

/// Appends [track] at the end of [queue].
List<TrackItem> appendToQueue(List<TrackItem> queue, TrackItem track) {
  return List<TrackItem>.unmodifiable(<TrackItem>[...queue, track]);
}

/// Removes the item at [index] safely and computes the adjusted current index.
({List<TrackItem> queue, int currentIndex}) removeQueueItem(
  List<TrackItem> queue,
  int currentIndex,
  int index,
) {
  if (index < 0 || index >= queue.length) {
    return (queue: queue, currentIndex: currentIndex);
  }
  final next = List<TrackItem>.from(queue)..removeAt(index);
  if (next.isEmpty) {
    return (queue: const <TrackItem>[], currentIndex: -1);
  }
  var nextIndex = currentIndex;
  if (index < currentIndex) {
    nextIndex = currentIndex - 1;
  } else if (nextIndex >= next.length) {
    nextIndex = next.length - 1;
  }
  return (queue: List<TrackItem>.unmodifiable(next), currentIndex: nextIndex);
}

/// Moves a queue item from [oldIndex] to [newIndex] keeping [currentIndex] aligned.
({List<TrackItem> queue, int currentIndex}) moveQueueItem(
  List<TrackItem> queue,
  int currentIndex,
  int oldIndex,
  int newIndex,
) {
  if (oldIndex < 0 ||
      oldIndex >= queue.length ||
      newIndex < 0 ||
      newIndex >= queue.length ||
      oldIndex == newIndex) {
    return (queue: queue, currentIndex: currentIndex);
  }
  final next = List<TrackItem>.from(queue);
  final moved = next.removeAt(oldIndex);
  next.insert(newIndex, moved);

  var nextCurrent = currentIndex;
  if (currentIndex == oldIndex) {
    nextCurrent = newIndex;
  } else if (oldIndex < currentIndex && newIndex >= currentIndex) {
    nextCurrent = currentIndex - 1;
  } else if (oldIndex > currentIndex && newIndex <= currentIndex) {
    nextCurrent = currentIndex + 1;
  }
  return (
    queue: List<TrackItem>.unmodifiable(next),
    currentIndex: nextCurrent,
  );
}
