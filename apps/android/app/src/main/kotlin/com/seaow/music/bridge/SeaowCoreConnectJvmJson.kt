package com.seaow.music.bridge

/**
 * Pure-Kotlin Seaow Connect playback snapshot and command envelope JSON serializer/parser matching
 * `core/src/ffi/platform.rs` (`LinkedDevicePlayback` wire format) for [SeaowCoreJvmFallback].
 */
internal object SeaowCoreConnectJvmJson {
    private val ALLOWED_CONNECT_COMMANDS = setOf(
        "play",
        "pause",
        "toggle",
        "next",
        "prev",
        "seek",
        "volume",
        "transfer",
        "play_tracks",
        "play_next",
        "enqueue",
        "queue_jump",
        "queue_remove",
        "queue_clear",
        "shuffle",
        "repeat",
        "activate"
    )

    fun serializeConnectSnapshot(snapshot: FfiConnectPlaybackSnapshot): String {
        val cleanQueue = snapshot.queue.mapNotNull(::sanitizeConnectTrack)
        val maxIdx = if (cleanQueue.isEmpty()) 0u else (cleanQueue.size - 1).toUInt()
        val idx = if (cleanQueue.isEmpty()) 0u else minOf(snapshot.queueIndex, maxIdx)
        val cleanCover = snapshot.cover?.trim()?.takeIf { it.startsWith("https://") }
        val cleanTrackId = snapshot.trackId?.trim()?.takeIf { it.isNotEmpty() }

        return buildString {
            append('{')
            append("\"trackId\":").append(cleanTrackId?.let { "\"${escapeJson(it)}\"" } ?: "null").append(',')
            append("\"title\":\"").append(escapeJson(snapshot.title.trim())).append("\",")
            append("\"artist\":\"").append(escapeJson(snapshot.artist.trim())).append("\",")
            append("\"album\":\"").append(escapeJson(snapshot.album.trim())).append("\",")
            if (cleanCover != null) {
                append("\"cover\":\"").append(escapeJson(cleanCover)).append("\",")
            }
            append("\"playing\":").append(snapshot.playing).append(',')
            append("\"position\":").append(formatNum(snapshot.positionSeconds)).append(',')
            append("\"duration\":").append(formatNum(snapshot.durationSeconds)).append(',')
            append("\"volume\":").append(minOf(snapshot.volumePercent, 100u)).append(',')
            append("\"shuffleMode\":\"").append(normalizeShuffle(snapshot.shuffleMode)).append("\",")
            append("\"repeat\":\"").append(normalizeRepeat(snapshot.repeatMode)).append("\",")
            append("\"outputName\":\"").append(escapeJson(snapshot.outputName.trim())).append("\",")
            append("\"queue\":[")
            cleanQueue.forEachIndexed { i, t ->
                if (i > 0) append(',')
                appendConnectTrackJson(this, t)
            }
            append("],")
            append("\"queueIndex\":").append(idx).append(',')
            append("\"priorityCount\":").append(snapshot.priorityCount).append(',')
            append("\"updatedAt\":").append(snapshot.updatedAtMs)
            append('}')
        }
    }

    fun parseConnectSnapshot(rawJson: String): FfiConnectPlaybackSnapshot {
        val obj = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val queue = ((obj["queue"] as? List<*>).orEmpty())
            .mapNotNull { parseConnectTrackMap(it as? Map<*, *>) }
            .mapNotNull(::sanitizeConnectTrack)
        val maxIdx = if (queue.isEmpty()) 0u else (queue.size - 1).toUInt()
        val rawIdx = (obj["queueIndex"] as? Number)?.toLong()?.coerceAtLeast(0L)?.toUInt() ?: 0u

        return FfiConnectPlaybackSnapshot(
            trackId = asNonEmptyString(obj["trackId"]),
            title = asString(obj["title"]),
            artist = asString(obj["artist"]),
            album = asString(obj["album"]),
            cover = asNonEmptyString(obj["cover"])?.takeIf { it.startsWith("https://") },
            playing = (obj["playing"] as? Boolean) ?: false,
            positionSeconds = asNonNegativeDouble(obj["position"]),
            durationSeconds = asNonNegativeDouble(obj["duration"]),
            volumePercent = minOf(((obj["volume"] as? Number)?.toInt()?.coerceAtLeast(0) ?: 0).toUInt(), 100u),
            shuffleMode = normalizeShuffle(asString(obj["shuffleMode"])),
            repeatMode = normalizeRepeat(asString(obj["repeat"])),
            outputName = asString(obj["outputName"]),
            queue = queue,
            queueIndex = if (queue.isEmpty()) 0u else minOf(rawIdx, maxIdx),
            priorityCount = ((obj["priorityCount"] as? Number)?.toInt()?.coerceAtLeast(0) ?: 0).toUInt(),
            updatedAtMs = ((obj["updatedAt"] as? Number)?.toLong()?.coerceAtLeast(0L) ?: 0L).toULong()
        )
    }

    fun serializeConnectCommand(envelope: FfiConnectCommandEnvelope): String {
        val target = envelope.targetDeviceId.trim()
        if (target.isEmpty()) {
            throw FfiException.InvalidArgument("target_device_id must not be empty")
        }
        val cmd = envelope.command.trim()
        if (cmd !in ALLOWED_CONNECT_COMMANDS) {
            throw FfiException.InvalidArgument("unsupported_connect_command: $cmd")
        }
        val payloadParts = ArrayList<String>()
        envelope.seekSeconds?.takeIf { it.isFinite() }?.let {
            payloadParts.add("\"seconds\":${formatNum(it.coerceAtLeast(0.0))}")
        }
        envelope.volumePercent?.let {
            payloadParts.add("\"volume\":${minOf(it, 100u)}")
        }
        envelope.shuffleMode?.let {
            payloadParts.add("\"mode\":\"${normalizeShuffle(it)}\"")
        }
        envelope.repeatMode?.let {
            payloadParts.add("\"repeat\":\"${normalizeRepeat(it)}\"")
        }
        val tracks = envelope.tracks.mapNotNull(::sanitizeConnectTrack)
        if (tracks.isNotEmpty()) {
            val arr = buildString {
                append('[')
                tracks.forEachIndexed { idx, tr ->
                    if (idx > 0) append(',')
                    appendConnectTrackJson(this, tr)
                }
                append(']')
            }
            payloadParts.add("\"tracks\":$arr")
        }
        envelope.queueIndex?.let { payloadParts.add("\"index\":$it") }
        envelope.trackId?.trim()?.takeIf { it.isNotEmpty() }?.let {
            payloadParts.add("\"trackId\":\"${escapeJson(it)}\"")
        }
        envelope.playing?.let { payloadParts.add("\"playing\":$it") }
        envelope.positionSeconds?.takeIf { it.isFinite() }?.let {
            payloadParts.add("\"position\":${formatNum(it.coerceAtLeast(0.0))}")
        }

        return "{\"targetDeviceId\":\"${escapeJson(target)}\",\"command\":\"${escapeJson(cmd)}\",\"payload\":{${payloadParts.joinToString(",")}}}"
    }

    fun parseConnectCommand(rawJson: String): FfiConnectCommandEnvelope {
        val obj = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val cmd = asString(obj["command"])
        if (cmd !in ALLOWED_CONNECT_COMMANDS) {
            throw FfiException.InvalidArgument("unsupported_connect_command: $cmd")
        }
        val payload = obj["payload"] as? Map<*, *>
        val tracks = ((payload?.get("tracks") as? List<*>).orEmpty())
            .mapNotNull { parseConnectTrackMap(it as? Map<*, *>) }
            .mapNotNull(::sanitizeConnectTrack)

        return FfiConnectCommandEnvelope(
            targetDeviceId = asString(obj["targetDeviceId"]),
            command = cmd,
            seekSeconds = (payload?.get("seconds") as? Number)?.toDouble(),
            volumePercent = (payload?.get("volume") as? Number)?.toInt()?.coerceIn(0, 100)?.toUInt(),
            shuffleMode = (payload?.get("mode") as? String)?.let(::normalizeShuffle),
            repeatMode = (payload?.get("repeat") as? String)?.let(::normalizeRepeat),
            tracks = tracks,
            queueIndex = (payload?.get("index") as? Number)?.toLong()?.takeIf { it >= 0L }?.toUInt(),
            trackId = asNonEmptyString(payload?.get("trackId")),
            playing = payload?.get("playing") as? Boolean,
            positionSeconds = (payload?.get("position") as? Number)?.toDouble()
        )
    }

    private fun parseConnectTrackMap(map: Map<*, *>?): FfiConnectTrack? {
        if (map == null) return null
        val id = asString(map["id"])
        if (id.isEmpty()) return null
        return FfiConnectTrack(
            id = id,
            title = asString(map["title"]),
            artist = asString(map["artist"]),
            album = asString(map["album"]),
            cover = asNonEmptyString(map["cover"]),
            durationSeconds = ((map["duration"] as? Number ?: map["durationSeconds"] as? Number)?.toInt()?.coerceAtLeast(0) ?: 0).toUInt(),
            hue = ((map["hue"] as? Number)?.toInt()?.coerceAtLeast(0) ?: 0).toUInt()
        )
    }

    private fun sanitizeConnectTrack(track: FfiConnectTrack): FfiConnectTrack? {
        val id = track.id.trim().take(64)
        if (id.isEmpty()) return null
        val title = track.title.trim().ifEmpty { id }.take(140)
        val hue = if (track.hue >= 360u) hashHue(id) else track.hue
        return FfiConnectTrack(
            id = id,
            title = title,
            artist = track.artist.trim().take(140),
            album = track.album.trim().take(140),
            cover = track.cover?.trim()?.takeIf { it.startsWith("https://") },
            durationSeconds = track.durationSeconds,
            hue = hue
        )
    }

    private fun hashHue(seed: String): UInt {
        var h = 0u
        for (ch in seed) {
            h = (h * 31u + ch.code.toUInt()) % 360u
        }
        return h
    }

    private fun appendConnectTrackJson(sb: StringBuilder, t: FfiConnectTrack) {
        sb.append('{')
        sb.append("\"id\":\"").append(escapeJson(t.id)).append("\",")
        sb.append("\"title\":\"").append(escapeJson(t.title)).append("\",")
        sb.append("\"artist\":\"").append(escapeJson(t.artist)).append("\",")
        sb.append("\"album\":\"").append(escapeJson(t.album)).append("\",")
        if (t.cover != null) {
            sb.append("\"cover\":\"").append(escapeJson(t.cover)).append("\",")
        }
        sb.append("\"duration\":").append(t.durationSeconds).append(',')
        sb.append("\"hue\":").append(t.hue)
        sb.append('}')
    }

    private fun normalizeShuffle(mode: String): String = when (mode.trim()) {
        "shuffle" -> "shuffle"
        "smart" -> "smart"
        else -> "off"
    }

    private fun normalizeRepeat(mode: String): String = when (mode.trim()) {
        "all" -> "all"
        "one" -> "one"
        else -> "off"
    }

    private fun asString(v: Any?): String = (v as? String)?.trim().orEmpty()
    private fun asNonEmptyString(v: Any?): String? = asString(v).takeIf { it.isNotEmpty() }
    private fun asNonNegativeDouble(v: Any?): Double =
        (v as? Number)?.toDouble()?.takeIf { it.isFinite() && it >= 0.0 } ?: 0.0

    private fun formatNum(v: Double): String {
        if (!v.isFinite()) return "0.0"
        val asLong = v.toLong()
        return if (v == asLong.toDouble()) "$asLong.0" else v.toString()
    }

    private fun escapeJson(raw: String): String = buildString(raw.length + 8) {
        for (ch in raw) {
            when (ch) {
                '"' -> append("\\\"")
                '\\' -> append("\\\\")
                '\n' -> append("\\n")
                '\r' -> append("\\r")
                '\t' -> append("\\t")
                else -> append(ch)
            }
        }
    }
}
