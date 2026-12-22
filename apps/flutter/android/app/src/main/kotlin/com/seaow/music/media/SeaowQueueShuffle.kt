package com.seaow.music.media

import kotlin.random.Random

/**
 * Pure Fisher-Yates shuffle and unshuffle helpers for [SeaowNativePlayerController].
 * Keeps the active track uninterrupted at index 0 when shuffle is toggled on and
 * avoids leaving the old sequential next track at index 1 whenever >= 2 other tracks exist.
 */
internal object SeaowQueueShuffle {

    fun shuffleAll(
        source: List<NativePlayerTrack>,
        avoidFirstId: String? = null,
        random: Random = Random.Default
    ): List<NativePlayerTrack> {
        if (source.size <= 1) return source.toList()
        val out = source.toMutableList()
        for (i in out.lastIndex downTo 1) {
            val j = random.nextInt(i + 1)
            val tmp = out[i]
            out[i] = out[j]
            out[j] = tmp
        }
        if (!avoidFirstId.isNullOrBlank() && out.size >= 2 && out[0].id == avoidFirstId) {
            val swapIdx = 1 + random.nextInt(out.size - 1)
            val tmp = out[0]
            out[0] = out[swapIdx]
            out[swapIdx] = tmp
        }
        return out
    }

    fun shuffleKeepingAnchorAtZero(
        source: List<NativePlayerTrack>,
        anchorIndex: Int,
        random: Random = Random.Default
    ): List<NativePlayerTrack> {
        if (source.size <= 1) return source.toList()
        val safeAnchor = anchorIndex.coerceIn(0, source.lastIndex)
        val anchor = source[safeAnchor]
        val oldNextId = source.getOrNull(safeAnchor + 1)?.id
        val others = ArrayList<NativePlayerTrack>(source.size - 1)
        for (i in source.indices) {
            if (i != safeAnchor) others.add(source[i])
        }
        val shuffledOthers = shuffleAll(
            others,
            avoidFirstId = if (others.size >= 2) oldNextId else null,
            random = random
        )
        return buildList(source.size) {
            add(anchor)
            addAll(shuffledOthers)
        }
    }

    fun restoreUnshuffled(
        unshuffled: List<NativePlayerTrack>,
        currentQueue: List<NativePlayerTrack>,
        currentIndex: Int
    ): Pair<List<NativePlayerTrack>, Int> {
        if (currentQueue.isEmpty()) return emptyList<NativePlayerTrack>() to 0
        val safeCur = currentIndex.coerceIn(0, currentQueue.lastIndex)
        val active = currentQueue[safeCur]
        if (unshuffled.isEmpty()) return currentQueue to safeCur

        val remaining = LinkedHashMap<String, ArrayDeque<NativePlayerTrack>>()
        for (t in currentQueue) {
            remaining.getOrPut(t.id) { ArrayDeque() }.addLast(t)
        }
        val restored = ArrayList<NativePlayerTrack>(currentQueue.size)
        for (orig in unshuffled) {
            val bucket = remaining[orig.id]
            if (bucket != null && bucket.isNotEmpty()) {
                restored.add(bucket.removeFirst())
            }
        }
        for (t in currentQueue) {
            val bucket = remaining[t.id]
            if (bucket != null && bucket.isNotEmpty()) {
                restored.add(bucket.removeFirst())
            }
        }
        if (restored.isEmpty()) return currentQueue to safeCur
        val idx = restored.indexOfFirst { it.id == active.id }.let { if (it >= 0) it else 0 }
        return restored to idx
    }

    fun hasSameTrackMultiset(a: List<NativePlayerTrack>, b: List<NativePlayerTrack>): Boolean {
        if (a.size != b.size) return false
        val counts = HashMap<String, Int>(a.size)
        for (t in a) counts[t.id] = (counts[t.id] ?: 0) + 1
        for (t in b) {
            val c = counts[t.id] ?: return false
            if (c <= 1) counts.remove(t.id) else counts[t.id] = c - 1
        }
        return counts.isEmpty()
    }
}
