package com.seaow.music

import com.seaow.music.bridge.FfiAudioSettings
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeRepeatMode
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowPlayerSnapshot

/**
 * Pure wire-format converters between Flutter `MethodChannel` / `EventChannel` maps and
 * Seaow Android native models (`SeaowPlayerSnapshot`, `AudioOutputDevice`, `UpdateUiState`).
 */
internal object FlutterChannelPayloads {

    fun parseTracks(rawTracks: Any?): List<NativePlayerTrack> {
        val list = rawTracks as? List<*> ?: return emptyList()
        val result = ArrayList<NativePlayerTrack>(list.size)
        for (entry in list) {
            val map = entry as? Map<*, *> ?: continue
            val id = map["id"]?.toString()?.trim().orEmpty()
            if (id.isEmpty()) continue
            val title = map["title"]?.toString().orEmpty()
            val artist = map["artist"]?.toString().orEmpty()
            val album = map["album"]?.toString().orEmpty()
            val cover = map["cover"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            val durationSeconds = numberToInt(map["durationSeconds"] ?: map["duration"], 0).coerceAtLeast(0)
            val hue = numberToDouble(map["hue"], stableHueForId(id).toDouble()).toFloat()
            val artistId = map["artistId"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            val albumId = map["albumId"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            val setVideoId = map["setVideoId"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            val isLiked = map["isLiked"] == true
            val hasVideoClip = map["hasVideoClip"] == true
            val offlinePath = (map["offlinePath"] ?: map["offlineSeaoPath"])
                ?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            val streamUrl = map["streamUrl"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
            result.add(
                NativePlayerTrack(
                    id = id,
                    title = title,
                    artist = artist,
                    album = album,
                    cover = cover,
                    durationSeconds = durationSeconds,
                    hue = hue,
                    streamUrl = streamUrl,
                    offlineSeaoPath = offlinePath,
                    isLiked = isLiked,
                    artistId = artistId,
                    albumId = albumId,
                    setVideoId = setVideoId,
                    hasVideoClip = hasVideoClip
                )
            )
        }
        return result
    }

    fun parseStreamQuality(raw: Any?): FfiStreamQuality = when (raw?.toString()?.trim()?.lowercase()) {
        "low" -> FfiStreamQuality.LOW
        "normal" -> FfiStreamQuality.NORMAL
        else -> FfiStreamQuality.HIGH
    }

    fun parseRepeatMode(raw: Any?): NativeRepeatMode = when (raw?.toString()?.trim()?.lowercase()) {
        "all" -> NativeRepeatMode.ALL
        "one" -> NativeRepeatMode.ONE
        else -> NativeRepeatMode.OFF
    }

    fun parseShuffleMode(enabled: Boolean, rawMode: Any?): NativeShuffleMode {
        val modeStr = rawMode?.toString()?.trim()?.lowercase().orEmpty()
        return when (modeStr) {
            "off" -> NativeShuffleMode.OFF
            "shuffle", "standard" -> NativeShuffleMode.STANDARD
            "smart" -> NativeShuffleMode.SMART
            else -> if (enabled) NativeShuffleMode.STANDARD else NativeShuffleMode.OFF
        }
    }

    fun parseAudioSettings(args: Map<*, *>): FfiAudioSettings {
        val rawBands = (args["eqBands"] ?: args["bandsDb"] ?: args["bands"]) as? List<*>
        val bands = List(10) { idx ->
            val v = numberToDouble(rawBands?.getOrNull(idx), 0.0)
            if (v.isFinite()) v.coerceIn(-12.0, 12.0) else 0.0
        }
        val normalize = (args["loudnessNormalization"] ?: args["normalize"]) == true
        val crossfade = (args["crossfadeEnabled"] ?: args["crossfade"]) == true
        val crossfadeSecs = numberToInt(args["crossfadeSeconds"], 4).coerceIn(1, 12).toUInt()
        val quality = parseStreamQuality(args["quality"])
        return FfiAudioSettings(
            bandsDb = bands,
            crossfade = crossfade,
            crossfadeSeconds = crossfadeSecs,
            quality = quality,
            normalize = normalize
        )
    }

    fun playerSnapshotToMap(
        snapshot: SeaowPlayerSnapshot,
        playbackError: String?,
        sleepTimerRemainingSeconds: Int?,
        sleepTimerEndOfTrack: Boolean
    ): Map<String, Any?> {
        val queueMaps = snapshot.queue.map { track ->
            buildMap<String, Any?> {
                put("kind", "track")
                put("id", track.id)
                put("title", track.title)
                put("artist", track.artist)
                put("album", track.album)
                if (track.cover != null) put("cover", track.cover)
                put("durationSeconds", track.durationSeconds)
                if (track.artistId != null) put("artistId", track.artistId)
                if (track.albumId != null) put("albumId", track.albumId)
                if (track.setVideoId != null) put("setVideoId", track.setVideoId)
                put("isLiked", track.isLiked)
                put("hasVideoClip", track.hasVideoClip)
                put("isOffline", track.isDownloadedOffline)
                if (track.offlineSeaoPath != null) put("offlinePath", track.offlineSeaoPath)
            }
        }
        val currentIdx = if (snapshot.queue.isEmpty()) -1 else snapshot.currentIndex
        return buildMap {
            put("queue", queueMaps)
            put("currentIndex", currentIdx)
            put("playing", snapshot.playing)
            put("buffering", snapshot.buffering)
            put("positionSeconds", snapshot.positionSeconds)
            put("durationSeconds", snapshot.durationSeconds)
            put("repeatMode", snapshot.repeatMode.wireName)
            put("shuffleMode", snapshot.shuffleMode.wireName)
            put("focusMode", snapshot.focusMode)
            put("volume", 100)
            put("muted", false)
            put("localOutputs", audioOutputsToList(snapshot.sortedAudioOutputs))
            put("activeOutputLabel", snapshot.activeOutputLabel)
            put("activeOutputKind", snapshot.activeOutputKind)
            if (snapshot.activeRemoteDeviceId != null) {
                put("activeRemoteDeviceId", snapshot.activeRemoteDeviceId)
            }
            if (sleepTimerRemainingSeconds != null) {
                put("sleepTimerRemainingSeconds", sleepTimerRemainingSeconds)
            }
            put("sleepTimerEndOfTrack", sleepTimerEndOfTrack)
            put("hasVideoClip", snapshot.currentTrack?.hasVideoClip == true)
            if (!playbackError.isNullOrBlank()) {
                put("playbackError", playbackError)
            }
        }
    }

    fun audioOutputsToList(outputs: List<AudioOutputDevice>): List<Map<String, Any>> {
        return outputs.sortedWith(
            compareBy<AudioOutputDevice> { it.kind.priorityRank }.thenByDescending { it.active }
        ).map { device ->
            mapOf(
                "id" to device.id,
                "name" to device.name,
                "kind" to device.kind.wireKind,
                "active" to device.active
            )
        }
    }

    fun updateStateToMap(state: UpdateUiState): Map<String, Any?> {
        val avail = state.availableUpdate
        return buildMap {
            put("stage", state.stage)
            put("percent", state.percent)
            put("gotBytes", state.gotBytes)
            put("totalBytes", state.totalBytes)
            if (!state.reason.isNullOrBlank()) put("reason", state.reason)
            put("canCancel", state.canCancel)
            put("checking", state.checking)
            put("upToDate", state.upToDate)
            if (avail != null) {
                put("availableVersion", avail.versionName)
                put("availableVersionCode", avail.versionCode)
                put("releaseNotes", avail.releaseNotes)
            } else {
                put("releaseNotes", "")
            }
            put("distributionFlavor", state.distributionFlavor)
            put("isStoreManaged", state.isStoreManaged)
            put("storeDisplayName", state.storeDisplayName)
        }
    }

    fun buildShareUrl(rawId: String): String? {
        val clean = rawId.trim()
        if (clean.isEmpty()) return null
        return when {
            clean.startsWith("VL") && clean.length > 2 ->
                "https://music.youtube.com/playlist?list=${clean.removePrefix("VL")}"
            clean.startsWith("PL") || clean.startsWith("OLAK") || clean.startsWith("RD") ->
                "https://music.youtube.com/playlist?list=$clean"
            clean.startsWith("MPREb_") || clean.startsWith("UC") || clean.startsWith("FEmusic_") ->
                "https://music.youtube.com/browse/$clean"
            else ->
                "https://music.youtube.com/watch?v=$clean"
        }
    }

    fun numberToInt(raw: Any?, fallback: Int): Int = when (raw) {
        is Int -> raw
        is Long -> raw.toInt()
        is Double -> if (raw.isFinite()) raw.toInt() else fallback
        is Float -> if (raw.isFinite()) raw.toInt() else fallback
        is Number -> raw.toInt()
        is String -> raw.trim().toIntOrNull() ?: fallback
        else -> fallback
    }

    fun numberToDouble(raw: Any?, fallback: Double): Double = when (raw) {
        is Double -> if (raw.isFinite()) raw else fallback
        is Float -> if (raw.isFinite()) raw.toDouble() else fallback
        is Number -> raw.toDouble()
        is String -> raw.trim().toDoubleOrNull()?.takeIf { it.isFinite() } ?: fallback
        else -> fallback
    }

    private fun stableHueForId(id: String): Float {
        var h = 2166136261u
        for (ch in id) {
            h = (h xor ch.code.toUInt()) * 16777619u
        }
        return (h % 360u).toFloat()
    }
}
