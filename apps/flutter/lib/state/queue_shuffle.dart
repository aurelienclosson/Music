import 'dart:math' as math;

import '../models/track.dart';

/// Pure Fisher-Yates queue shuffle and unshuffle helpers shared across Mobile
/// and Desktop playback flows.
///
/// Guarantees that activating shuffle mid-playback keeps the active track
/// uninterrupted at index `0` while immediately picking a different upcoming
/// track at index `1` whenever at least 2 other tracks exist.
List<TrackItem> shuffleAllTracks(
  List<TrackItem> source, {
  String? avoidFirstId,
  math.Random? random,
}) {
  if (source.length <= 1) {
    return List<TrackItem>.unmodifiable(source);
  }
  final rng = random ?? math.Random();
  final out = List<TrackItem>.from(source);
  for (var i = out.length - 1; i > 0; i--) {
    final j = rng.nextInt(i + 1);
    final tmp = out[i];
    out[i] = out[j];
    out[j] = tmp;
  }
  if (avoidFirstId != null &&
      avoidFirstId.isNotEmpty &&
      out.length >= 2 &&
      out.first.id == avoidFirstId) {
    final swapIdx = 1 + rng.nextInt(out.length - 1);
    final tmp = out[0];
    out[0] = out[swapIdx];
    out[swapIdx] = tmp;
  }
  return List<TrackItem>.unmodifiable(out);
}

/// Keeps `source[anchorIndex]` uninterrupted at index `0` and Fisher-Yates
/// shuffles every other track right after it, avoiding leaving the old
/// sequential next track at index `1` whenever at least 2 other tracks exist.
List<TrackItem> shuffleKeepingAnchorAtZero(
  List<TrackItem> source, {
  required int anchorIndex,
  math.Random? random,
}) {
  if (source.length <= 1) {
    return List<TrackItem>.unmodifiable(source);
  }
  final safeAnchor = anchorIndex.clamp(0, source.length - 1);
  final anchor = source[safeAnchor];
  final oldNextId = (safeAnchor + 1 < source.length)
      ? source[safeAnchor + 1].id
      : null;
  final others = <TrackItem>[
    for (var i = 0; i < source.length; i++)
      if (i != safeAnchor) source[i],
  ];
  final shuffledOthers = shuffleAllTracks(
    others,
    avoidFirstId: others.length >= 2 ? oldNextId : null,
    random: random,
  );
  return List<TrackItem>.unmodifiable(<TrackItem>[anchor, ...shuffledOthers]);
}

/// Restores the original unshuffled queue order while preserving user queue
/// edits (added/removed tracks) and keeping the currently playing track active
/// without restarting playback.
({List<TrackItem> queue, int currentIndex}) restoreUnshuffledOrder({
  required List<TrackItem> unshuffled,
  required List<TrackItem> currentQueue,
  required int currentIndex,
}) {
  if (currentQueue.isEmpty) {
    return (queue: const <TrackItem>[], currentIndex: -1);
  }
  final safeCurrent = currentIndex.clamp(0, currentQueue.length - 1);
  final activeTrack = currentQueue[safeCurrent];
  if (unshuffled.isEmpty) {
    return (
      queue: List<TrackItem>.unmodifiable(currentQueue),
      currentIndex: safeCurrent,
    );
  }

  // Count how many times each track ID currently remains in currentQueue so
  // removals are honored and newly appended tracks are preserved cleanly.
  final remainingById = <String, List<TrackItem>>{};
  for (final t in currentQueue) {
    remainingById.putIfAbsent(t.id, () => <TrackItem>[]).add(t);
  }

  final restored = <TrackItem>[];
  for (final orig in unshuffled) {
    final bucket = remainingById[orig.id];
    if (bucket != null && bucket.isNotEmpty) {
      restored.add(bucket.removeAt(0));
    }
  }
  // Append any tracks that were added after shuffle was enabled.
  for (final t in currentQueue) {
    final bucket = remainingById[t.id];
    if (bucket != null && bucket.isNotEmpty) {
      restored.add(bucket.removeAt(0));
    }
  }

  if (restored.isEmpty) {
    return (
      queue: List<TrackItem>.unmodifiable(currentQueue),
      currentIndex: safeCurrent,
    );
  }
  final restoredIdx = restored.indexWhere((TrackItem t) => t.id == activeTrack.id);
  return (
    queue: List<TrackItem>.unmodifiable(restored),
    currentIndex: restoredIdx >= 0 ? restoredIdx : 0,
  );
}
