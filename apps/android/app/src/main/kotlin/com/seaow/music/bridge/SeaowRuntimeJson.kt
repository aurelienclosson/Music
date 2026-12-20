package com.seaow.music.bridge

import java.util.Locale

/**
 * Pure-Kotlin canonical JSON codecs matching `core/src` serde schemas (`catalog`, `offline`,
 * `taste`, `connect`, `together`, `ytm/playlists`) with zero Android framework dependencies.
 */
object SeaowRuntimeJson {

    fun parsePageJson(rawJson: String): FfiCollection =
        SeaowCoreJsonSupport.parseCollectionJson(rawJson)

    fun parseEntriesJson(rawJson: String): List<FfiTrack> =
        SeaowCoreJsonSupport.requireJsonArray(rawJson)
            .mapNotNull { SeaowCoreJsonSupport.parseTrackMap(it as? Map<*, *>) }

    fun parseSearchResultsJson(rawJson: String): FfiSearchResults =
        SeaowCoreJsonSupport.parseSearchJson(rawJson)

    fun parsePlaylistChoicesJson(rawJson: String): List<RuntimePlaylistChoice> =
        SeaowCoreJsonSupport.requireJsonArray(rawJson).mapNotNull { item ->
            val map = item as? Map<*, *> ?: return@mapNotNull null
            val id = str(map["id"])
            val title = str(map["title"])
            if (id.isEmpty()) null
            else RuntimePlaylistChoice(
                id = id,
                title = title.ifEmpty { id },
                contains = (map["contains"] as? Boolean) ?: false
            )
        }

    fun parseOfflineSnapshotJson(rawJson: String): RuntimeOfflineSnapshot {
        val root = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val tracks = (root["tracks"] as? List<*>).orEmpty().mapNotNull { raw ->
            val m = raw as? Map<*, *> ?: return@mapNotNull null
            val entry = SeaowCoreJsonSupport.parseTrackMap(m["entry"] as? Map<*, *>) ?: return@mapNotNull null
            RuntimeOfflineTrack(
                entry = entry,
                sizeBytes = longNum(m["sizeBytes"]),
                downloadedAt = longNum(m["downloadedAt"]),
                hasLyrics = (m["hasLyrics"] as? Boolean) ?: false,
                coverHash = nonEmpty(m["coverHash"])
            )
        }
        val collections = (root["collections"] as? List<*>).orEmpty().mapNotNull { raw ->
            val m = raw as? Map<*, *> ?: return@mapNotNull null
            val id = str(m["id"])
            if (id.isEmpty()) return@mapNotNull null
            RuntimeOfflineCollection(
                id = id,
                kind = str(m["kind"]).ifEmpty { "playlist" },
                title = str(m["title"]).ifEmpty { id },
                subtitle = str(m["subtitle"]),
                artist = str(m["artist"]),
                artistId = nonEmpty(m["artistId"]),
                description = str(m["description"]),
                cover = nonEmpty(m["cover"]),
                coverHash = nonEmpty(m["coverHash"]),
                trackIds = (m["trackIds"] as? List<*>).orEmpty().mapNotNull { nonEmpty(it) },
                downloadedCount = intNum(m["downloadedCount"]),
                totalCount = intNum(m["totalCount"]),
                downloadedAt = longNum(m["downloadedAt"]),
                sourceComplete = (m["sourceComplete"] as? Boolean) ?: true
            )
        }
        val queue = (root["queue"] as? List<*>).orEmpty().mapNotNull { nonEmpty(it) }
        val progress = LinkedHashMap<String, Int>()
        (root["progress"] as? Map<*, *>)?.forEach { (k, v) ->
            val key = k as? String ?: return@forEach
            progress[key] = intNum(v).coerceIn(0, 100)
        }
        val unavailable = (root["unavailableTrackIds"] as? List<*>).orEmpty().mapNotNull { nonEmpty(it) }
        return RuntimeOfflineSnapshot(
            generation = longNum(root["generation"]),
            revision = longNum(root["revision"]),
            tracks = tracks,
            collections = collections,
            queue = queue,
            progress = progress,
            totalBytes = longNum(root["totalBytes"]),
            unavailableTrackIds = unavailable
        )
    }

    fun serializeEntryJson(track: FfiTrack): String {
        val kindWire = when (track.kind) {
            FfiItemKind.TRACK -> "track"
            FfiItemKind.EPISODE -> "episode"
            FfiItemKind.ALBUM -> "album"
            FfiItemKind.PLAYLIST -> "playlist"
            FfiItemKind.ARTIST -> "artist"
            FfiItemKind.PROFILE -> "profile"
            FfiItemKind.PODCAST -> "podcast"
            FfiItemKind.OTHER -> "other"
        }
        return buildString {
            append("{\"kind\":${q(kindWire)},\"id\":${q(track.id)},\"title\":${q(track.title)}")
            if (track.subtitle.isNotEmpty()) append(",\"subtitle\":${q(track.subtitle)}")
            if (!track.cover.isNullOrBlank()) append(",\"cover\":${q(track.cover)}")
            if (track.artist.isNotEmpty()) append(",\"artist\":${q(track.artist)}")
            if (!track.artistId.isNullOrBlank()) append(",\"artistId\":${q(track.artistId)}")
            if (track.artists.size > 1) {
                append(",\"artists\":[")
                track.artists.forEachIndexed { idx, credit ->
                    if (idx > 0) append(',')
                    append("{\"name\":${q(credit.name)},\"id\":${q(credit.id)}}")
                }
                append(']')
            }
            if (track.album.isNotEmpty()) append(",\"album\":${q(track.album)}")
            if (!track.albumId.isNullOrBlank()) append(",\"albumId\":${q(track.albumId)}")
            if (track.durationSeconds > 0u) append(",\"duration\":${track.durationSeconds}")
            if (track.explicit) append(",\"explicit\":true")
            if (track.hasVideoClip) append(",\"hasVideoClip\":true")
            if (!track.setVideoId.isNullOrBlank()) append(",\"setVideoId\":${q(track.setVideoId)}")
            append('}')
        }
    }

    fun serializeTasteCandidateJson(candidate: RuntimeTasteCandidate): String = buildString {
        append("{\"id\":${q(candidate.id)},\"title\":${q(candidate.title)},\"artist\":${q(candidate.artist)}")
        if (candidate.album.isNotEmpty()) append(",\"album\":${q(candidate.album)}")
        append(",\"durationSecs\":${candidate.durationSecs.coerceAtLeast(0)}")
        if (!candidate.coverUrl.isNullOrBlank()) append(",\"coverUrl\":${q(candidate.coverUrl)}")
        if (candidate.hasVideoClip) append(",\"hasVideoClip\":true")
        append('}')
    }

    fun serializeTasteCandidatesJson(candidates: List<RuntimeTasteCandidate>): String =
        candidates.joinToString(separator = ",", prefix = "[", postfix = "]") { serializeTasteCandidateJson(it) }

    fun serializeTasteSignalJson(
        kind: RuntimeTasteSignalKind,
        track: RuntimeTasteCandidate,
        hourOfDay: Int,
        listenedSecs: Int? = null
    ): String = buildString {
        append("{\"kind\":${q(kind.wireName)}")
        append(",\"track\":${serializeTasteCandidateJson(track)}")
        append(",\"context\":{\"hourOfDay\":${((hourOfDay % 24) + 24) % 24}}")
        if (listenedSecs != null) append(",\"listenedSecs\":${listenedSecs.coerceAtLeast(0)}")
        append('}')
    }

    fun parseTasteCandidatesJson(rawJson: String): List<RuntimeTasteCandidate> =
        SeaowCoreJsonSupport.requireJsonArray(rawJson).mapNotNull { raw ->
            val m = raw as? Map<*, *> ?: return@mapNotNull null
            val id = str(m["id"])
            if (id.isEmpty()) return@mapNotNull null
            RuntimeTasteCandidate(
                id = id,
                title = str(m["title"]).ifEmpty { id },
                artist = str(m["artist"]),
                album = str(m["album"]),
                durationSecs = intNum(m["durationSecs"] ?: m["duration"]).coerceAtLeast(0),
                coverUrl = nonEmpty(m["coverUrl"] ?: m["cover"]),
                hasVideoClip = (m["hasVideoClip"] as? Boolean) ?: false
            )
        }

    fun parseLastFmStatusJson(rawJson: String): RuntimeLastFmStatus {
        val m = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        return RuntimeLastFmStatus(
            connected = (m["connected"] as? Boolean) ?: false,
            username = nonEmpty(m["username"]),
            configured = (m["configured"] as? Boolean) ?: false,
            pendingScrobbles = intNum(m["pendingScrobbles"]).coerceAtLeast(0)
        )
    }

    fun serializeConnectCredentialsJson(creds: RuntimeConnectCredentials): String = buildString {
        append("{\"groupId\":${q(creds.groupId)},\"deviceId\":${q(creds.deviceId)},\"deviceToken\":${q(creds.deviceToken)}")
        if (!creds.deviceName.isNullOrBlank()) append(",\"deviceName\":${q(creds.deviceName)}")
        append('}')
    }

    fun parsePairCreateResultJson(rawJson: String): RuntimePairCreateResult {
        val m = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val activeId = nonEmpty(m["activeDeviceId"])
        return RuntimePairCreateResult(
            groupId = str(m["groupId"]),
            deviceId = str(m["deviceId"]),
            deviceToken = nonEmpty(m["deviceToken"]),
            code = str(m["code"]),
            qrUri = str(m["qrUri"]),
            expiresAt = longNum(m["expiresAt"]),
            activeDeviceId = activeId,
            devices = parseDevicesList(m["devices"], activeId)
        )
    }

    fun parsePairClaimResultJson(rawJson: String): RuntimePairClaimResult {
        val m = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val activeId = nonEmpty(m["activeDeviceId"])
        return RuntimePairClaimResult(
            groupId = str(m["groupId"]),
            deviceId = str(m["deviceId"]),
            deviceToken = str(m["deviceToken"]),
            activeDeviceId = activeId,
            devices = parseDevicesList(m["devices"], activeId)
        )
    }

    fun parseConnectDevicesJson(rawJson: String): RuntimeConnectDevicesResult {
        val m = SeaowCoreJsonSupport.requireJsonObject(rawJson)
        val activeId = nonEmpty(m["activeDeviceId"])
        return RuntimeConnectDevicesResult(
            activeDeviceId = activeId,
            devices = parseDevicesList(m["devices"], activeId)
        )
    }

    fun parseConnectWsEventJson(rawJson: String): RuntimeConnectWsEvent? {
        val m = runCatching { SeaowCoreJsonSupport.requireJsonObject(rawJson) }.getOrNull() ?: return null
        return when (str(m["event"])) {
            "connected" -> RuntimeConnectWsEvent.Connected
            "disconnected" -> RuntimeConnectWsEvent.Disconnected(
                willReconnect = (m["willReconnect"] as? Boolean) ?: false,
                reason = str(m["reason"])
            )
            "authRejected" -> RuntimeConnectWsEvent.AuthRejected(
                code = intNum(m["code"]),
                reason = str(m["reason"])
            )
            "frame" -> {
                val frame = m["frame"] as? Map<*, *> ?: return null
                when (str(frame["type"])) {
                    "welcome", "devices_updated" -> {
                        val activeId = nonEmpty(frame["activeDeviceId"])
                        RuntimeConnectWsEvent.DevicesUpdated(
                            activeDeviceId = activeId,
                            devices = parseDevicesList(frame["devices"], activeId)
                        )
                    }
                    "command" -> {
                        val payload = frame["payload"] as? Map<*, *> ?: emptyMap<String, Any?>()
                        val tracks = (payload["tracks"] as? List<*>).orEmpty().mapNotNull { raw ->
                            val tm = raw as? Map<*, *> ?: return@mapNotNull null
                            val id = str(tm["id"])
                            if (id.isEmpty()) return@mapNotNull null
                            FfiConnectTrack(
                                id = id,
                                title = str(tm["title"]).ifEmpty { id },
                                artist = str(tm["artist"]),
                                album = str(tm["album"]),
                                cover = nonEmpty(tm["cover"]),
                                durationSeconds = intNum(tm["duration"]).coerceAtLeast(0).toUInt(),
                                hue = intNum(tm["hue"]).coerceIn(0, 359).toUInt()
                            )
                        }
                        RuntimeConnectWsEvent.RemoteCommand(
                            fromDeviceId = str(frame["fromDeviceId"]),
                            command = str(frame["command"]),
                            seekSeconds = (payload["seconds"] as? Number)?.toDouble(),
                            volumePercent = (payload["volume"] as? Number)?.toInt(),
                            transferTracks = tracks,
                            transferIndex = intNum(payload["index"]),
                            transferPosition = (payload["position"] as? Number)?.toDouble() ?: 0.0,
                            transferPlaying = (payload["playing"] as? Boolean) ?: true
                        )
                    }
                    "error" -> RuntimeConnectWsEvent.Error(str(frame["error"]))
                    else -> null
                }
            }
            else -> null
        }
    }

    fun serializeConnectStateFrameJson(
        snapshot: FfiConnectPlaybackSnapshot,
        deviceName: String?,
        claimActive: Boolean
    ): String {
        val snapJson = SeaowCoreBridge.ffiSerializeConnectSnapshotJson(snapshot)
        return buildString {
            append("{\"type\":\"state\",\"playback\":$snapJson")
            if (!deviceName.isNullOrBlank()) append(",\"deviceName\":${q(deviceName)}")
            if (claimActive) append(",\"claimActive\":true")
            append('}')
        }
    }

    fun serializeConnectCommandFrameJson(envelope: FfiConnectCommandEnvelope): String {
        val wire = SeaowCoreBridge.ffiSerializeConnectCommandJson(envelope)
        val obj = SeaowCoreJsonSupport.requireJsonObject(wire)
        val cmd = str(obj["command"])
        val target = str(obj["targetDeviceId"])
        val payloadJson = when (cmd) {
            "seek" -> "{\"seconds\":${envelope.seekSeconds ?: 0.0}}"
            "volume" -> "{\"volume\":${envelope.volumePercent ?: 100u}}"
            "shuffle" -> "{\"mode\":${q(envelope.shuffleMode ?: "off")}}"
            "repeat" -> "{\"repeat\":${q(envelope.repeatMode ?: "off")}}"
            "transfer" -> buildString {
                append("{\"tracks\":[")
                envelope.tracks.take(25).forEachIndexed { idx, t ->
                    if (idx > 0) append(',')
                    append("{\"id\":${q(t.id)},\"title\":${q(t.title)},\"artist\":${q(t.artist)},\"album\":${q(t.album)}")
                    if (!t.cover.isNullOrBlank()) append(",\"cover\":${q(t.cover)}")
                    append(",\"duration\":${t.durationSeconds},\"hue\":${t.hue}}")
                }
                append("],\"index\":${envelope.queueIndex ?: 0u}")
                append(",\"position\":${envelope.positionSeconds ?: 0.0}")
                append(",\"playing\":${envelope.playing ?: true}}")
            }
            else -> "{}"
        }
        return "{\"type\":\"command\",\"targetDeviceId\":${q(target)},\"command\":${q(cmd)},\"payload\":$payloadJson}"
    }

    fun serializeTogetherStartConfigJson(cfg: RuntimeTogetherStartConfig): String = buildString {
        append("{\"roomId\":${q(cfg.roomId)},\"roomKeyBase64url\":${q(cfg.roomKeyBase64Url)}")
        append(",\"localSenderId\":${q(cfg.localSenderId)},\"role\":${q(cfg.role)}")
        if (!cfg.relayOverride.isNullOrBlank()) append(",\"relayOverride\":${q(cfg.relayOverride)}")
        append('}')
    }

    fun serializeTogetherHelloJson(name: String): String = "{\"t\":\"hello\",\"name\":${q(name)}}"
    fun serializeTogetherTransportJson(playing: Boolean, position: Double): String =
        String.format(Locale.ROOT, "{\"t\":\"transport\",\"playing\":%s,\"position\":%.3f}", playing, position)
    fun serializeTogetherSeekJson(position: Double): String =
        String.format(Locale.ROOT, "{\"t\":\"seek\",\"position\":%.3f}", position)
    fun serializeTogetherTrackJson(
        track: FfiTrack,
        playing: Boolean,
        position: Double
    ): String = buildString {
        append("{\"t\":\"track\",\"track\":")
        appendTogetherTrackItem(track)
        append(String.format(Locale.ROOT, ",\"playing\":%s,\"position\":%.3f}", playing, position))
    }
    fun serializeTogetherQueueJson(
        tracks: List<FfiTrack>,
        index: Int,
        playing: Boolean,
        position: Double
    ): String = buildString {
        append("{\"t\":\"queue\",\"tracks\":[")
        tracks.take(100).forEachIndexed { i, tr ->
            if (i > 0) append(',')
            appendTogetherTrackItem(tr)
        }
        append(String.format(Locale.ROOT, "],\"index\":%d,\"playing\":%s,\"position\":%.3f}", index, playing, position))
    }

    private fun StringBuilder.appendTogetherTrackItem(tr: FfiTrack) {
        append("{\"id\":${q(tr.id)},\"title\":${q(tr.title)},\"artist\":${q(tr.artist)},\"album\":${q(tr.album)}")
        if (!tr.artistId.isNullOrBlank()) append(",\"artistId\":${q(tr.artistId)}")
        if (!tr.albumId.isNullOrBlank()) append(",\"albumId\":${q(tr.albumId)}")
        append(",\"duration\":${tr.durationSeconds},\"hue\":345")
        if (!tr.cover.isNullOrBlank()) append(",\"cover\":${q(tr.cover)}")
        if (tr.explicit) append(",\"explicit\":true")
        if (tr.hasVideoClip) append(",\"hasVideoClip\":true")
        append('}')
    }

    fun parseTogetherWsEventJson(rawJson: String): RuntimeTogetherWsEvent? {
        val m = runCatching { SeaowCoreJsonSupport.requireJsonObject(rawJson) }.getOrNull() ?: return null
        return when (str(m["event"])) {
            "connected" -> RuntimeTogetherWsEvent.Connected
            "disconnected" -> RuntimeTogetherWsEvent.Disconnected(
                willReconnect = (m["willReconnect"] as? Boolean) ?: false,
                reason = str(m["reason"])
            )
            "roomUnavailable" -> RuntimeTogetherWsEvent.RoomUnavailable(
                code = intNum(m["code"]),
                reason = str(m["reason"])
            )
            "rejectedFrame" -> RuntimeTogetherWsEvent.RejectedFrame(str(m["reason"]))
            "message" -> {
                val msg = m["message"] as? Map<*, *> ?: return null
                val singleTrack = SeaowCoreJsonSupport.parseTrackMap(msg["track"] as? Map<*, *>)
                val tracks = (msg["tracks"] as? List<*>).orEmpty().mapNotNull { raw ->
                    SeaowCoreJsonSupport.parseTrackMap(raw as? Map<*, *>)
                }
                RuntimeTogetherWsEvent.Message(
                    from = str(msg["from"]),
                    seq = longNum(msg["seq"]),
                    type = str(msg["t"]),
                    name = nonEmpty(msg["name"]),
                    playing = msg["playing"] as? Boolean,
                    position = (msg["position"] as? Number)?.toDouble(),
                    trackId = singleTrack?.id ?: nonEmpty(msg["id"]),
                    currentTrack = singleTrack,
                    queueTracks = tracks,
                    queueIndex = intNum(msg["index"])
                )
            }
            else -> null
        }
    }

    private fun parseDevicesList(raw: Any?, activeDeviceId: String?): List<RuntimeConnectDevice> {
        return (raw as? List<*>).orEmpty().mapNotNull { entry ->
            val d = entry as? Map<*, *> ?: return@mapNotNull null
            val id = str(d["deviceId"])
            if (id.isEmpty()) return@mapNotNull null
            val pb = d["playback"] as? Map<*, *>
            RuntimeConnectDevice(
                deviceId = id,
                deviceName = str(d["deviceName"]).ifEmpty { id },
                platform = str(d["platform"]).ifEmpty { "web" },
                online = (d["online"] as? Boolean) ?: false,
                outputName = str(pb?.get("outputName")),
                active = id == activeDeviceId,
                playbackTrackId = nonEmpty(pb?.get("trackId")),
                playbackTitle = str(pb?.get("title")),
                playbackArtist = str(pb?.get("artist")),
                playbackPlaying = (pb?.get("playing") as? Boolean) ?: false
            )
        }
    }

    private fun str(v: Any?): String = (v as? String)?.trim().orEmpty()
    private fun nonEmpty(v: Any?): String? = str(v).takeIf { it.isNotEmpty() }
    private fun intNum(v: Any?): Int = (v as? Number)?.toInt() ?: 0
    private fun longNum(v: Any?): Long = (v as? Number)?.toLong() ?: 0L
    private fun q(s: String): String = SeaowCoreJsonSupport.quoteJson(s)
}
