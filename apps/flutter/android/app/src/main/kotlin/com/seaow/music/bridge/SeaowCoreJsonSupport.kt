package com.seaow.music.bridge

import java.util.Locale

/**
 * Pure-Kotlin bounded JSON parser (`MAX_DEPTH = 64`) and Seaow Connect wire serializer matching
 * `core/src/ffi/{catalog,platform}.rs` for [SeaowCoreJvmFallback].
 */
internal object SeaowCoreJsonSupport {
    private const val MAX_DEPTH = 64

    fun parseHomeJson(rawJson: String): List<FfiHomeShelf> {
        val col = parseCollectionJson(rawJson)
        val shelves = ArrayList<FfiHomeShelf>(col.shelves.size + 1)
        if (col.tracks.isNotEmpty()) {
            shelves.add(FfiHomeShelf(title = col.header?.title.orEmpty(), items = col.tracks))
        }
        shelves.addAll(col.shelves)
        return shelves
    }

    fun parseCollectionJson(rawJson: String): FfiCollection {
        val root = requireJsonObject(rawJson)
        val headerObj = (root["header"] as? Map<*, *>) ?: findResponsiveHeader(root, depth = 0)
        val header = headerObj?.let(::parseHeaderMap)
        val directTracks = ((root["tracks"] as? List<*>) ?: (root["entries"] as? List<*>))
            ?.mapNotNull { parseTrackMap(it as? Map<*, *>) }
            .orEmpty()
        val directShelves = (root["shelves"] as? List<*>)
            ?.mapNotNull { parseShelfMap(it as? Map<*, *>) }
            .orEmpty()

        val innerTubeTracks = ArrayList<FfiTrack>()
        val innerTubeShelves = ArrayList<FfiHomeShelf>()
        if (directTracks.isEmpty() && directShelves.isEmpty()) {
            collectInnerTubeShelves(root, innerTubeTracks, innerTubeShelves, depth = 0)
        }

        return FfiCollection(
            header = header,
            tracks = if (directTracks.isNotEmpty()) directTracks else innerTubeTracks,
            shelves = if (directShelves.isNotEmpty()) directShelves else innerTubeShelves,
            continuation = asNonEmptyString(root["continuation"]),
            songsPlaylistId = asNonEmptyString(root["songsPlaylistId"])
        )
    }

    fun parseSearchJson(rawJson: String): FfiSearchResults {
        val root = requireJsonObject(rawJson)
        val top = parseTrackMap(root["top"] as? Map<*, *>)
        val directItems = ((root["items"] as? List<*>) ?: (root["entries"] as? List<*>))
            ?.mapNotNull { parseTrackMap(it as? Map<*, *>) }
        if (directItems != null) {
            return FfiSearchResults(top = top, items = directItems)
        }
        val tracks = ArrayList<FfiTrack>()
        val shelves = ArrayList<FfiHomeShelf>()
        collectInnerTubeShelves(root, tracks, shelves, depth = 0)
        return FfiSearchResults(
            top = top,
            items = tracks + shelves.flatMap { it.items }
        )
    }

    fun parseSuggestionsJson(rawJson: String): List<String> {
        val root = requireJsonObject(rawJson)
        val direct = (root["suggestions"] as? List<*>)
            ?.mapNotNull { (it as? String)?.trim()?.takeIf(String::isNotEmpty) }
        if (direct != null) return direct
        val out = ArrayList<String>()
        collectSuggestionQueries(root, out, depth = 0)
        return out.distinct()
    }

    fun parseLyricsJson(rawJson: String): FfiLyrics {
        val root = requireJsonObject(rawJson)
        val directLines = (root["lines"] as? List<*>)?.mapNotNull { raw ->
            val m = raw as? Map<*, *> ?: return@mapNotNull null
            val txt = asString(m["text"])
            val start = (m["startMs"] as? Number)?.toLong()?.takeIf { it >= 0L }?.toULong()
            FfiLyricsLine(text = txt, startMs = start)
        }
        if (directLines != null) {
            return FfiLyrics(
                lines = directLines,
                synced = (root["synced"] as? Boolean) ?: directLines.any { it.startMs != null },
                source = asNonEmptyString(root["source"])
            )
        }
        val timed = ArrayList<FfiLyricsLine>()
        var timedSource: String? = null
        collectTimedLyrics(root, timed, { timedSource = it }, depth = 0)
        if (timed.isNotEmpty()) {
            return FfiLyrics(lines = timed, synced = true, source = timedSource)
        }
        return FfiLyrics()
    }

    // --- Internal Map Converters ---

    private fun parseHeaderMap(map: Map<*, *>): FfiCollectionHeader = FfiCollectionHeader(
        title = asString(map["title"]).ifBlank { extractRunsText(map["title"]) },
        subtitle = asString(map["subtitle"]).ifBlank { extractRunsText(map["subtitle"]) },
        description = asString(map["description"]).ifBlank { extractRunsText(map["description"]) },
        cover = asNonEmptyString(map["cover"]) ?: extractThumbnailUrl(map),
        artist = asString(map["artist"]).ifBlank { extractRunsText(map["straplineTextOne"]) },
        artistId = asNonEmptyString(map["artistId"]),
        stats = asString(map["stats"]).ifBlank { extractRunsText(map["secondSubtitle"]) },
        order = asNonEmptyString(map["order"]),
        audioPlaylistId = asNonEmptyString(map["audioPlaylistId"]),
        inLibrary = map["inLibrary"] as? Boolean,
        subscribed = map["subscribed"] as? Boolean
    )

    private fun parseShelfMap(map: Map<*, *>?): FfiHomeShelf? {
        if (map == null) return null
        val title = asString(map["title"]).ifBlank { extractRunsText(map["title"]) }
        val items = ((map["items"] as? List<*>) ?: (map["entries"] as? List<*>))
            ?.mapNotNull { parseTrackMap(it as? Map<*, *>) }
            .orEmpty()
        if (title.isBlank() && items.isEmpty()) return null
        return FfiHomeShelf(title = title, items = items)
    }

    internal fun parseTrackMap(map: Map<*, *>?): FfiTrack? {
        if (map == null) return null
        val id = asString(map["id"]).ifBlank { asString(map["videoId"]) }
        val title = asString(map["title"]).ifBlank { extractRunsText(map["title"]) }
        if (id.isBlank() || title.isBlank()) return null
        val kind = when (asString(map["kind"]).lowercase(Locale.ROOT)) {
            "episode" -> FfiItemKind.EPISODE
            "album" -> FfiItemKind.ALBUM
            "playlist" -> FfiItemKind.PLAYLIST
            "artist" -> FfiItemKind.ARTIST
            "profile" -> FfiItemKind.PROFILE
            "podcast" -> FfiItemKind.PODCAST
            "other" -> FfiItemKind.OTHER
            else -> FfiItemKind.TRACK
        }
        val artists = ((map["artists"] as? List<*>).orEmpty()).mapNotNull { raw ->
            val a = raw as? Map<*, *> ?: return@mapNotNull null
            val name = asString(a["name"])
            val aid = asString(a["id"])
            if (name.isEmpty()) null else FfiArtistCredit(id = aid, name = name)
        }
        val dur = ((map["duration"] as? Number ?: map["durationSeconds"] as? Number)?.toInt()?.coerceAtLeast(0) ?: 0).toUInt()
        return FfiTrack(
            kind = kind,
            id = id,
            title = title,
            subtitle = asString(map["subtitle"]),
            artist = asString(map["artist"]),
            artistId = asNonEmptyString(map["artistId"]),
            artists = artists,
            album = asString(map["album"]),
            albumId = asNonEmptyString(map["albumId"]),
            cover = asNonEmptyString(map["cover"]) ?: extractThumbnailUrl(map),
            durationSeconds = dur,
            explicit = (map["explicit"] as? Boolean) ?: false,
            hasVideoClip = (map["hasVideoClip"] as? Boolean) ?: false,
            setVideoId = asNonEmptyString(map["setVideoId"])
        )
    }

    private fun isGenuineMusicVideoWatchEndpoint(watchEndpoint: Map<*, *>?): Boolean {
        val cfg = (watchEndpoint?.get("watchEndpointMusicSupportedConfigs") as? Map<*, *>)
            ?.get("watchEndpointMusicConfig") as? Map<*, *>
        return when (asString(cfg?.get("musicVideoType"))) {
            "MUSIC_VIDEO_TYPE_OMV",
            "MUSIC_VIDEO_TYPE_UGC",
            "MUSIC_VIDEO_TYPE_OFFICIAL_SOURCE_MUSIC" -> true
            else -> false
        }
    }

    private fun findResponsiveHeader(node: Any?, depth: Int): Map<*, *>? {
        if (node == null || depth > MAX_DEPTH) return null
        if (node is Map<*, *>) {
            (node["musicResponsiveHeaderRenderer"] as? Map<*, *>)?.let { return it }
            for (v in node.values) {
                findResponsiveHeader(v, depth + 1)?.let { return it }
            }
        } else if (node is List<*>) {
            for (v in node) {
                findResponsiveHeader(v, depth + 1)?.let { return it }
            }
        }
        return null
    }

    private fun collectInnerTubeShelves(
        node: Any?,
        outTracks: MutableList<FfiTrack>,
        outShelves: MutableList<FfiHomeShelf>,
        depth: Int
    ) {
        if (node == null || depth > MAX_DEPTH) return
        when (node) {
            is Map<*, *> -> {
                val carousel = node["musicCarouselShelfRenderer"] as? Map<*, *>
                if (carousel != null) {
                    parseInnerTubeShelf(carousel)?.let(outShelves::add)
                    return
                }
                val musicShelf = node["musicShelfRenderer"] as? Map<*, *>
                if (musicShelf != null) {
                    val parsed = parseInnerTubeShelf(musicShelf)
                    if (parsed != null) {
                        if (parsed.title.isBlank()) outTracks.addAll(parsed.items) else outShelves.add(parsed)
                    }
                    return
                }
                val bareItem = node["musicResponsiveListItemRenderer"] as? Map<*, *>
                if (bareItem != null) {
                    parseInnerTubeListItem(bareItem)?.let(outTracks::add)
                    return
                }
                node.values.forEach { collectInnerTubeShelves(it, outTracks, outShelves, depth + 1) }
            }
            is List<*> -> node.forEach { collectInnerTubeShelves(it, outTracks, outShelves, depth + 1) }
        }
    }

    private fun parseInnerTubeShelf(shelf: Map<*, *>): FfiHomeShelf? {
        val headerObj = (shelf["header"] as? Map<*, *>)
            ?.get("musicCarouselShelfBasicHeaderRenderer") as? Map<*, *>
        val title = extractRunsText(headerObj?.get("title")).ifBlank { extractRunsText(shelf["title"]) }
        val contents = shelf["contents"] as? List<*> ?: return null
        val items = ArrayList<FfiTrack>()
        for (raw in contents) {
            val map = raw as? Map<*, *> ?: continue
            (map["musicResponsiveListItemRenderer"] as? Map<*, *>)?.let(::parseInnerTubeListItem)?.let(items::add)
            (map["musicTwoRowItemRenderer"] as? Map<*, *>)?.let(::parseInnerTubeTwoRow)?.let(items::add)
        }
        if (title.isBlank() && items.isEmpty()) return null
        return FfiHomeShelf(title = title, items = items)
    }

    private fun parseInnerTubeListItem(r: Map<*, *>): FfiTrack? {
        val data = r["playlistItemData"] as? Map<*, *>
        val cols = r["flexColumns"] as? List<*> ?: return null
        val c0 = (cols.getOrNull(0) as? Map<*, *>)?.get("musicResponsiveListItemFlexColumnRenderer") as? Map<*, *>
        val c1 = (cols.getOrNull(1) as? Map<*, *>)?.get("musicResponsiveListItemFlexColumnRenderer") as? Map<*, *>
        val title = extractRunsText(c0?.get("text"))
        val sub = extractRunsText(c1?.get("text"))
        var hasVideoClip = false
        val runWatchId = ((c0?.get("text") as? Map<*, *>)?.get("runs") as? List<*>)
            ?.firstNotNullOfOrNull { run ->
                val nav = (run as? Map<*, *>)?.get("navigationEndpoint") as? Map<*, *>
                val watch = nav?.get("watchEndpoint") as? Map<*, *>
                if (isGenuineMusicVideoWatchEndpoint(watch)) hasVideoClip = true
                asNonEmptyString(watch?.get("videoId"))
            }
        val id = asString(data?.get("videoId")).ifBlank { runWatchId.orEmpty() }
        if (id.isBlank() || title.isBlank()) return null
        val durationSec = parseColonDurationSeconds(sub)
        return FfiTrack(
            kind = FfiItemKind.TRACK,
            id = id,
            title = title,
            subtitle = if (durationSec > 0u) "" else sub,
            artist = if (durationSec > 0u) "" else sub.substringBefore(" • ").trim(),
            cover = extractThumbnailUrl(r),
            durationSeconds = durationSec,
            hasVideoClip = hasVideoClip,
            setVideoId = asNonEmptyString(data?.get("playlistSetVideoId"))
        )
    }

    private fun parseColonDurationSeconds(raw: String): UInt {
        val parts = raw.trim().split(':')
        if (parts.size != 2 || parts.any { it.isEmpty() || !it.all(Char::isDigit) }) return 0u
        val mins = parts[0].toUIntOrNull() ?: return 0u
        val secs = parts[1].toUIntOrNull() ?: return 0u
        return if (secs < 60u) mins * 60u + secs else 0u
    }

    private fun parseInnerTubeTwoRow(r: Map<*, *>): FfiTrack? {
        val title = extractRunsText(r["title"])
        val subtitle = extractRunsText(r["subtitle"])
        val nav = r["navigationEndpoint"] as? Map<*, *>
        val watch = nav?.get("watchEndpoint") as? Map<*, *>
        val videoId = asString(watch?.get("videoId"))
        if (videoId.isNotBlank() && title.isNotBlank()) {
            return FfiTrack(
                kind = FfiItemKind.TRACK,
                id = videoId,
                title = title,
                subtitle = subtitle,
                artist = subtitle,
                cover = extractThumbnailUrl(r),
                hasVideoClip = isGenuineMusicVideoWatchEndpoint(watch)
            )
        }
        val browseId = asString((nav?.get("browseEndpoint") as? Map<*, *>)?.get("browseId")).removePrefix("VL")
        if (browseId.isNotBlank() && title.isNotBlank()) {
            val kind = when {
                browseId.startsWith("MPRE") -> FfiItemKind.ALBUM
                browseId.startsWith("UC") -> FfiItemKind.ARTIST
                else -> FfiItemKind.PLAYLIST
            }
            return FfiTrack(
                kind = kind,
                id = browseId,
                title = title,
                subtitle = subtitle,
                cover = extractThumbnailUrl(r)
            )
        }
        return null
    }

    private fun collectSuggestionQueries(node: Any?, out: MutableList<String>, depth: Int) {
        if (node == null || depth > MAX_DEPTH) return
        when (node) {
            is Map<*, *> -> {
                val sugRenderer = node["searchSuggestionRenderer"] as? Map<*, *>
                if (sugRenderer != null) {
                    val txt = extractRunsText(sugRenderer["suggestion"])
                    if (txt.isNotEmpty()) out.add(txt)
                    return
                }
                val searchEnd = (node["navigationEndpoint"] as? Map<*, *>)?.get("searchEndpoint") as? Map<*, *>
                val q = asString(searchEnd?.get("query"))
                if (q.isNotEmpty()) out.add(q)
                node.values.forEach { collectSuggestionQueries(it, out, depth + 1) }
            }
            is List<*> -> node.forEach { collectSuggestionQueries(it, out, depth + 1) }
        }
    }

    private fun collectTimedLyrics(
        node: Any?,
        out: MutableList<FfiLyricsLine>,
        onSource: (String) -> Unit,
        depth: Int
    ) {
        if (node == null || depth > MAX_DEPTH) return
        when (node) {
            is Map<*, *> -> {
                val timedList = node["timedLyricsData"] as? List<*>
                if (timedList != null) {
                    asNonEmptyString(node["sourceMessage"])?.let(onSource)
                    for (entry in timedList) {
                        val m = entry as? Map<*, *> ?: continue
                        val line = asString(m["lyricLine"])
                        val cue = m["cueRange"] as? Map<*, *>
                        val start = asString(cue?.get("startTimeMilliseconds")).toULongOrNull()
                            ?: (cue?.get("startTimeMilliseconds") as? Number)?.toLong()?.takeIf { it >= 0L }?.toULong()
                        out.add(FfiLyricsLine(text = line, startMs = start))
                    }
                    return
                }
                node.values.forEach { collectTimedLyrics(it, out, onSource, depth + 1) }
            }
            is List<*> -> node.forEach { collectTimedLyrics(it, out, onSource, depth + 1) }
        }
    }

    private fun extractRunsText(node: Any?): String {
        val map = node as? Map<*, *> ?: return (node as? String).orEmpty()
        val runs = map["runs"] as? List<*> ?: return asString(map["simpleText"])
        return runs.mapNotNull { (it as? Map<*, *>)?.get("text") as? String }.joinToString("")
    }

    private fun extractThumbnailUrl(map: Map<*, *>): String? {
        val root = (map["thumbnail"] as? Map<*, *>) ?: return null
        val renderer = (root["musicThumbnailRenderer"] as? Map<*, *>) ?: root
        val inner = (renderer["thumbnail"] as? Map<*, *>) ?: renderer
        val list = inner["thumbnails"] as? List<*> ?: return null
        return asNonEmptyString((list.lastOrNull() as? Map<*, *>)?.get("url"))
    }

    private fun asString(v: Any?): String = (v as? String)?.trim().orEmpty()
    private fun asNonEmptyString(v: Any?): String? = asString(v).takeIf { it.isNotEmpty() }

    internal fun requireJsonObject(rawJson: String): Map<String, Any?> {
        val parser = BoundedParser(rawJson)
        val parsed = parser.parseValue(0)
            ?: throw FfiException.InvalidJson("malformed_json")
        parser.skipWs()
        if (!parser.atEnd() || parsed !is Map<*, *>) {
            throw FfiException.InvalidJson("expected_json_object")
        }
        @Suppress("UNCHECKED_CAST")
        return parsed as Map<String, Any?>
    }

    internal fun requireJsonArray(rawJson: String): List<Any?> {
        val parser = BoundedParser(rawJson)
        val parsed = parser.parseValue(0)
            ?: throw FfiException.InvalidJson("malformed_json")
        parser.skipWs()
        if (!parser.atEnd() || parsed !is List<*>) {
            throw FfiException.InvalidJson("expected_json_array")
        }
        return parsed
    }

    internal fun quoteJson(value: String): String {
        val sb = StringBuilder(value.length + 2)
        sb.append('"')
        for (ch in value) {
            when (ch) {
                '"' -> sb.append("\\\"")
                '\\' -> sb.append("\\\\")
                '\b' -> sb.append("\\b")
                '\u000C' -> sb.append("\\f")
                '\n' -> sb.append("\\n")
                '\r' -> sb.append("\\r")
                '\t' -> sb.append("\\t")
                else -> if (ch.code < 0x20) {
                    sb.append(String.format(Locale.ROOT, "\\u%04x", ch.code))
                } else {
                    sb.append(ch)
                }
            }
        }
        sb.append('"')
        return sb.toString()
    }

    private class BoundedParser(private val src: String) {
        private var pos = 0
        private var lastWasNull = false

        fun atEnd(): Boolean = pos >= src.length

        fun skipWs() {
            while (pos < src.length && (src[pos] == ' ' || src[pos] == '\n' || src[pos] == '\r' || src[pos] == '\t')) {
                pos++
            }
        }

        fun parseValue(depth: Int): Any? {
            lastWasNull = false
            if (depth > MAX_DEPTH) return null
            skipWs()
            if (pos >= src.length) return null
            return when (src[pos]) {
                '{' -> parseObj(depth + 1)
                '[' -> parseArr(depth + 1)
                '"' -> parseStr()
                't' -> if (src.startsWith("true", pos)) { pos += 4; true } else null
                'f' -> if (src.startsWith("false", pos)) { pos += 5; false } else null
                'n' -> if (src.startsWith("null", pos)) { pos += 4; lastWasNull = true; null } else null
                '-', in '0'..'9' -> parseNum()
                else -> null
            }
        }

        private fun parseObj(depth: Int): Map<String, Any?>? {
            if (depth > MAX_DEPTH || src[pos] != '{') return null
            pos++; skipWs()
            val out = LinkedHashMap<String, Any?>()
            if (pos < src.length && src[pos] == '}') { pos++; return out }
            while (pos < src.length) {
                skipWs()
                val key = parseStr() ?: return null
                skipWs()
                if (pos >= src.length || src[pos] != ':') return null
                pos++
                val v = parseValue(depth)
                if (v == null && !lastWasNull) return null
                out[key] = v
                skipWs()
                if (pos >= src.length) return null
                when (src[pos]) {
                    ',' -> pos++
                    '}' -> { pos++; return out }
                    else -> return null
                }
            }
            return null
        }

        private fun parseArr(depth: Int): List<Any?>? {
            if (depth > MAX_DEPTH || src[pos] != '[') return null
            pos++; skipWs()
            val out = ArrayList<Any?>()
            if (pos < src.length && src[pos] == ']') { pos++; return out }
            while (pos < src.length) {
                val v = parseValue(depth)
                if (v == null && !lastWasNull) return null
                out.add(v)
                skipWs()
                if (pos >= src.length) return null
                when (src[pos]) {
                    ',' -> pos++
                    ']' -> { pos++; return out }
                    else -> return null
                }
            }
            return null
        }

        private fun parseStr(): String? {
            if (pos >= src.length || src[pos] != '"') return null
            pos++
            val sb = StringBuilder()
            while (pos < src.length) {
                val c = src[pos++]
                if (c == '"') return sb.toString()
                if (c == '\\') {
                    if (pos >= src.length) return null
                    when (val esc = src[pos++]) {
                        '"', '\\', '/' -> sb.append(esc)
                        'b' -> sb.append('\b')
                        'f' -> sb.append('\u000C')
                        'n' -> sb.append('\n')
                        'r' -> sb.append('\r')
                        't' -> sb.append('\t')
                        'u' -> {
                            if (pos + 4 > src.length) return null
                            val hex = src.substring(pos, pos + 4).toIntOrNull(16) ?: return null
                            sb.append(hex.toChar())
                            pos += 4
                        }
                        else -> return null
                    }
                } else {
                    sb.append(c)
                }
            }
            return null
        }

        private fun parseNum(): Double? {
            val start = pos
            if (src[pos] == '-') pos++
            while (pos < src.length && src[pos] in "0123456789.eE+-") pos++
            return src.substring(start, pos).toDoubleOrNull()
        }
    }
}
