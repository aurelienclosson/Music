package com.seaow.music

/** Pure-Kotlin media notification, lifecycle dispatch, and WakeLock/WifiLock grace policy. */
internal object AndroidMediaPolicy {
    const val IDLE_LOCK_GRACE_MS = 3500L
    const val PAUSE_REASSERT_DELAY_MS = 200L
    const val PENDING_MEDIA_ACTION_TTL_MS = 10_000L
    const val PERSISTED_SESSION_TTL_MS = 12 * 60 * 60 * 1000L
    const val POST_CALL_RECENT_PLAYBACK_WINDOW_MS = 4_000L

    // Pure-Kotlin KeyEvent keycode constants (kept independent of android.jar for standalone kotlinc tests).
    const val KEYCODE_HEADSETHOOK = 79
    const val KEYCODE_MEDIA_PLAY_PAUSE = 85
    const val KEYCODE_MEDIA_STOP = 86
    const val KEYCODE_MEDIA_NEXT = 87
    const val KEYCODE_MEDIA_PREVIOUS = 88
    const val KEYCODE_MEDIA_PLAY = 126
    const val KEYCODE_MEDIA_PAUSE = 127

    const val SERVICE_ACTION_PLAY = "com.seaow.music.action.PLAY"

    const val BROWSE_ROOT_ID = "__SEAOW_ROOT__"
    const val BROWSE_LIKED_ID = "liked"
    const val BROWSE_PLAYLISTS_ID = "playlists"
    const val BROWSE_DOWNLOADS_ID = "downloads"
    const val BROWSE_RECENT_ID = "recent"
    const val BROWSE_QUEUE_ID = "queue"

    private val WAKE_MEDIA_ACTIONS = setOf(
        "play",
        "toggle",
        "next",
        "previous",
        "play_media_id",
        "play_search",
        "queue_index"
    )

    private val ALLOWED_BROWSER_PACKAGES = setOf(
        "com.seaow.music",
        "com.android.systemui",
        "com.android.bluetooth",
        "com.google.android.bluetooth",
        "com.google.android.projection.gearhead",
        "com.google.android.googlequicksearchbox",
        "com.google.android.wearable.app",
        "com.google.android.autosimulator",
        "com.android.car.media",
        "com.samsung.android.mdx",
        "com.samsung.android.app.aodservice",
        "com.samsung.android.app.routines"
    )

    enum class ServiceDispatchMode {
        FOREGROUND,
        BACKGROUND_ONLY,
        SKIP
    }

    enum class LockTransition {
        ACQUIRE,
        HOLD_IN_GRACE,
        RELEASE_NOW
    }

    enum class InvalidMediaButtonAction {
        STOP_AND_REMOVE_FOREGROUND,
        REPUBLISH_SESSION_NOTIFICATION,
        KEEP_AS_IS
    }

    data class MediaPayload(
        val title: String,
        val artist: String,
        val album: String,
        val cover: String?,
        val durationSec: Double,
        val positionSec: Double,
        val playing: Boolean,
        val buffering: Boolean = false
    )

    data class CatalogItem(
        val mediaId: String,
        val title: String,
        val subtitle: String,
        val cover: String?,
        val browsable: Boolean
    )

    data class MediaCatalog(
        val liked: List<CatalogItem> = emptyList(),
        val playlists: List<CatalogItem> = emptyList(),
        val downloads: List<CatalogItem> = emptyList(),
        val recent: List<CatalogItem> = emptyList(),
        val queue: List<CatalogItem> = emptyList()
    )

    fun parseMediaPayload(raw: String?): MediaPayload? {
        if (raw.isNullOrBlank()) return null
        val obj = parseJsonObject(raw) ?: return null
        val title = (obj["title"] as? String) ?: ""
        val artist = (obj["artist"] as? String) ?: ""
        val album = (obj["album"] as? String) ?: ""
        val cover = (obj["cover"] as? String)?.takeIf { it.isNotBlank() }
        val durationSec = asFiniteNonNegativeDouble(obj["duration"])
        val positionSec = asFiniteNonNegativeDouble(obj["position"])
        val playing = (obj["playing"] as? Boolean) ?: false
        val buffering = (obj["buffering"] as? Boolean) ?: false
        return MediaPayload(
            title = title,
            artist = artist,
            album = album,
            cover = cover,
            durationSec = durationSec,
            positionSec = positionSec,
            playing = playing,
            buffering = buffering
        )
    }

    fun parseMediaCatalog(raw: String?): MediaCatalog {
        if (raw.isNullOrBlank()) return MediaCatalog()
        val obj = parseJsonObject(raw) ?: return MediaCatalog()
        return MediaCatalog(
            liked = parseCatalogList(obj["liked"], defaultBrowsable = false),
            playlists = parseCatalogList(obj["playlists"], defaultBrowsable = false),
            downloads = parseCatalogList(obj["downloads"], defaultBrowsable = false),
            recent = parseCatalogList(obj["recent"], defaultBrowsable = false),
            queue = parseCatalogList(obj["queue"], defaultBrowsable = false)
        )
    }

    private fun parseCatalogList(value: Any?, defaultBrowsable: Boolean): List<CatalogItem> {
        val rawList = value as? List<*> ?: return emptyList()
        val out = ArrayList<CatalogItem>(minOf(rawList.size, 80))
        for (entry in rawList) {
            if (out.size >= 80) break
            @Suppress("UNCHECKED_CAST")
            val map = entry as? Map<String, Any?> ?: continue
            val mediaId = (map["mediaId"] as? String)?.trim().orEmpty()
            val title = (map["title"] as? String)?.trim().orEmpty()
            if (mediaId.isEmpty() || mediaId.length > 256 || title.isEmpty()) continue
            val subtitle = (map["subtitle"] as? String)?.trim().orEmpty()
            val cover = (map["cover"] as? String)?.trim()?.takeIf { it.isNotEmpty() }
            val browsable = (map["browsable"] as? Boolean) ?: defaultBrowsable
            out.add(CatalogItem(mediaId, title, subtitle, cover, browsable))
        }
        return out
    }

    fun shouldPromoteForeground(
        payload: MediaPayload?,
        alreadyInForeground: Boolean,
        startedForeground: Boolean = false
    ): Boolean {
        if (alreadyInForeground) return false
        if (startedForeground) return true
        return payload != null && (payload.playing || payload.buffering) && payload.title.isNotBlank()
    }

    fun shouldStopAfterFailedForegroundPromotion(
        startedForeground: Boolean,
        inForeground: Boolean
    ): Boolean = startedForeground && !inForeground

    fun decideUpdateDispatch(payload: MediaPayload?, sdkInt: Int): ServiceDispatchMode {
        if (payload == null) return ServiceDispatchMode.SKIP
        if (sdkInt >= 26 && (payload.playing || payload.buffering) && payload.title.isNotBlank()) {
            return ServiceDispatchMode.FOREGROUND
        }
        return ServiceDispatchMode.BACKGROUND_ONLY
    }

    fun decideActiveDispatch(
        active: Boolean,
        serviceExpectedRunning: Boolean,
        sdkInt: Int
    ): ServiceDispatchMode {
        if (active) {
            return if (sdkInt >= 26) ServiceDispatchMode.FOREGROUND else ServiceDispatchMode.BACKGROUND_ONLY
        }
        return if (serviceExpectedRunning) ServiceDispatchMode.BACKGROUND_ONLY else ServiceDispatchMode.SKIP
    }

    fun decideLockTransition(playing: Boolean, hasTitle: Boolean, buffering: Boolean = false): LockTransition {
        if (!hasTitle) return LockTransition.RELEASE_NOW
        return if (playing || buffering) LockTransition.ACQUIRE else LockTransition.HOLD_IN_GRACE
    }

    fun isPersistedSessionFresh(savedAtMs: Long, nowMs: Long): Boolean =
        savedAtMs > 0L && nowMs >= savedAtMs && (nowMs - savedAtMs) <= PERSISTED_SESSION_TTL_MS

    fun shouldRestoreStreamVolumeAfterCall(
        wasInCall: Boolean,
        preCallVolume: Int,
        currentVolume: Int
    ): Boolean = wasInCall && preCallVolume > 0 && currentVolume == 0

    fun wasRecentlyPlayingForCall(
        playbackActive: Boolean,
        lastActiveAtMs: Long,
        nowMs: Long
    ): Boolean = playbackActive || (
        lastActiveAtMs > 0L &&
            nowMs >= lastActiveAtMs &&
            (nowMs - lastActiveAtMs) <= POST_CALL_RECENT_PLAYBACK_WINDOW_MS
        )

    fun isAllowedMediaBrowserClient(
        clientPackageName: String?,
        clientUid: Int,
        ownUid: Int
    ): Boolean {
        if (clientUid == ownUid || clientUid == 1000) return true
        val pkg = clientPackageName?.trim().orEmpty()
        if (pkg.isEmpty()) return false
        return pkg in ALLOWED_BROWSER_PACKAGES
    }

    fun resolveMediaButtonAction(keyCode: Int, isPlaying: Boolean): String? = when (keyCode) {
        KEYCODE_MEDIA_PLAY -> "play"
        KEYCODE_MEDIA_PAUSE -> "pause"
        KEYCODE_MEDIA_PLAY_PAUSE, KEYCODE_HEADSETHOOK -> if (isPlaying) "pause" else "play"
        KEYCODE_MEDIA_NEXT -> "next"
        KEYCODE_MEDIA_PREVIOUS -> "previous"
        KEYCODE_MEDIA_STOP -> "stop"
        else -> null
    }

    fun isWakeMediaAction(action: String?): Boolean = action in WAKE_MEDIA_ACTIONS

    fun shouldMarkPlaybackActiveOnDispatch(
        action: String?,
        hasKnownActiveSession: Boolean
    ): Boolean = hasKnownActiveSession && isWakeMediaAction(action)

    fun shouldDispatchPendingMediaAction(
        action: String?,
        enqueuedAtMs: Long,
        nowMs: Long
    ): Boolean = !action.isNullOrBlank() &&
        enqueuedAtMs >= 0L &&
        nowMs >= enqueuedAtMs &&
        (nowMs - enqueuedAtMs) <= PENDING_MEDIA_ACTION_TTL_MS

    fun shouldAcceptServiceMediaWake(hasActiveTrack: Boolean): Boolean = hasActiveTrack

    fun shouldUseForegroundServiceForNotificationAction(action: String?, sdkInt: Int): Boolean =
        sdkInt >= 26 && action == SERVICE_ACTION_PLAY

    fun shouldPromoteFallbackBeforeIdleStop(
        startedForeground: Boolean,
        inForeground: Boolean
    ): Boolean = startedForeground && !inForeground

    fun decideInvalidMediaButtonCleanup(
        wasInForeground: Boolean,
        hasActivePayload: Boolean
    ): InvalidMediaButtonAction = when {
        !wasInForeground -> InvalidMediaButtonAction.STOP_AND_REMOVE_FOREGROUND
        hasActivePayload -> InvalidMediaButtonAction.REPUBLISH_SESSION_NOTIFICATION
        else -> InvalidMediaButtonAction.KEEP_AS_IS
    }

    private fun asFiniteNonNegativeDouble(value: Any?): Double {
        val d = when (value) {
            is Number -> value.toDouble()
            else -> return 0.0
        }
        return if (d.isFinite() && d >= 0.0) d else 0.0
    }

    private fun parseJsonObject(input: String): Map<String, Any?>? {
        val parser = JsonParser(input)
        val parsed = parser.parseValueOrNull() ?: return null
        parser.skipWhitespace()
        if (!parser.isAtEnd()) return null
        @Suppress("UNCHECKED_CAST")
        return parsed as? Map<String, Any?>
    }

    private class JsonParser(private val src: String) {
        private var pos = 0

        companion object {
            private const val MAX_DEPTH = 64
        }

        fun isAtEnd(): Boolean = pos >= src.length

        fun skipWhitespace() {
            while (pos < src.length && src[pos] in charArrayOf(' ', '\t', '\r', '\n')) {
                pos++
            }
        }

        fun parseValueOrNull(): Any? {
            skipWhitespace()
            if (pos >= src.length) return null
            return when (src[pos]) {
                '{' -> parseObject(0)
                '[' -> parseArray(0)
                '"' -> parseString()
                't' -> parseLiteral("true", true)
                'f' -> parseLiteral("false", false)
                'n' -> parseLiteral("null", NullValue)
                '-', in '0'..'9' -> parseNumber()
                else -> null
            }?.let { if (it === NullValue) null else it }
        }

        private object NullValue

        private fun parseObject(depth: Int): Map<String, Any?>? {
            if (depth >= MAX_DEPTH) return null
            pos++ // '{'
            val result = LinkedHashMap<String, Any?>()
            skipWhitespace()
            if (pos < src.length && src[pos] == '}') {
                pos++
                return result
            }
            while (pos < src.length) {
                skipWhitespace()
                if (pos >= src.length || src[pos] != '"') return null
                val key = parseString() ?: return null
                skipWhitespace()
                if (pos >= src.length || src[pos] != ':') return null
                pos++
                val value = parseRawValue(depth + 1) ?: return null
                result[key] = if (value === NullValue) null else value
                skipWhitespace()
                if (pos >= src.length) return null
                when (src[pos]) {
                    ',' -> pos++
                    '}' -> {
                        pos++
                        return result
                    }
                    else -> return null
                }
            }
            return null
        }

        private fun parseRawValue(depth: Int): Any? {
            if (depth >= MAX_DEPTH) return null
            skipWhitespace()
            if (pos >= src.length) return null
            return when (src[pos]) {
                '{' -> parseObject(depth)
                '[' -> parseArray(depth)
                '"' -> parseString()
                't' -> parseLiteral("true", true)
                'f' -> parseLiteral("false", false)
                'n' -> parseLiteral("null", NullValue)
                '-', in '0'..'9' -> parseNumber()
                else -> null
            }
        }

        private fun parseArray(depth: Int): List<Any?>? {
            if (depth >= MAX_DEPTH) return null
            pos++ // '['
            val list = ArrayList<Any?>()
            skipWhitespace()
            if (pos < src.length && src[pos] == ']') {
                pos++
                return list
            }
            while (pos < src.length) {
                val value = parseRawValue(depth + 1) ?: return null
                list.add(if (value === NullValue) null else value)
                skipWhitespace()
                if (pos >= src.length) return null
                when (src[pos]) {
                    ',' -> pos++
                    ']' -> {
                        pos++
                        return list
                    }
                    else -> return null
                }
            }
            return null
        }

        private fun parseString(): String? {
            pos++ // '"'
            val sb = StringBuilder()
            while (pos < src.length) {
                val ch = src[pos++]
                when {
                    ch == '"' -> return sb.toString()
                    ch == '\\' -> {
                        if (pos >= src.length) return null
                        when (src[pos++]) {
                            '"' -> sb.append('"')
                            '\\' -> sb.append('\\')
                            '/' -> sb.append('/')
                            'b' -> sb.append('\b')
                            'f' -> sb.append('\u000C')
                            'n' -> sb.append('\n')
                            'r' -> sb.append('\r')
                            't' -> sb.append('\t')
                            'u' -> {
                                if (pos + 4 > src.length) return null
                                val hex = src.substring(pos, pos + 4)
                                val code = hex.toIntOrNull(16) ?: return null
                                sb.append(code.toChar())
                                pos += 4
                            }
                            else -> return null
                        }
                    }
                    ch.code < 0x20 -> return null
                    else -> sb.append(ch)
                }
            }
            return null
        }

        private fun parseLiteral(expected: String, value: Any): Any? {
            if (!src.startsWith(expected, pos)) return null
            pos += expected.length
            return value
        }

        private fun parseNumber(): Number? {
            val start = pos
            if (src[pos] == '-') pos++
            if (pos >= src.length) return null
            if (src[pos] == '0') {
                pos++
            } else if (src[pos] in '1'..'9') {
                while (pos < src.length && src[pos] in '0'..'9') pos++
            } else {
                return null
            }
            var isFloat = false
            if (pos < src.length && src[pos] == '.') {
                isFloat = true
                pos++
                if (pos >= src.length || src[pos] !in '0'..'9') return null
                while (pos < src.length && src[pos] in '0'..'9') pos++
            }
            if (pos < src.length && (src[pos] == 'e' || src[pos] == 'E')) {
                isFloat = true
                pos++
                if (pos < src.length && (src[pos] == '+' || src[pos] == '-')) pos++
                if (pos >= src.length || src[pos] !in '0'..'9') return null
                while (pos < src.length && src[pos] in '0'..'9') pos++
            }
            val raw = src.substring(start, pos)
            return if (isFloat) raw.toDoubleOrNull() else (raw.toLongOrNull() ?: raw.toDoubleOrNull())
        }
    }
}
