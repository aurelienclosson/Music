package com.seaow.music.bridge

import java.lang.reflect.Constructor
import java.lang.reflect.InvocationTargetException
import java.lang.reflect.Method

/**
 * 1:1 reflective marshaling layer between `com.seaow.music.bridge.Ffi*` domain types and the
 * `uniffi-bindgen` (`uniffi = "0.29"`) generated `uniffi.seaowcore.*` Kotlin classes.
 *
 * Handles Kotlin `@JvmInline value class` (`UInt` / `ULong`) JVM method-name mangling, primitive
 * `int`/`long` vs boxed `kotlin.UInt`/`kotlin.ULong` parameter adaptation, `DefaultConstructorMarker`
 * primary constructors, and `uniffi.seaowcore.FfiException` -> [FfiException] translation.
 */
internal object SeaowCoreUniffiMapper {
    private const val DEFAULT_CTOR_MARKER = "kotlin.jvm.internal.DefaultConstructorMarker"

    fun invokeFacade(facade: Class<*>, baseName: String, vararg args: Any?): Any? {
        val method = findFacadeMethod(facade, baseName, args.size)
            ?: throw IllegalStateException("Missing UniFFI method $baseName/${args.size} on ${facade.name}")
        val adaptedArgs = adaptArguments(method.parameterTypes, args)
        return try {
            method.invoke(null, *adaptedArgs)
        } catch (ite: InvocationTargetException) {
            throw translateException(ite.targetException ?: ite)
        }
    }

    private fun findFacadeMethod(facade: Class<*>, baseName: String, arity: Int): Method? =
        facade.methods.firstOrNull { m ->
            m.parameterCount == arity && (m.name == baseName || m.name.startsWith("$baseName-"))
        }

    private fun adaptArguments(paramTypes: Array<Class<*>>, rawArgs: Array<out Any?>): Array<Any?> =
        Array(paramTypes.size) { idx ->
            val targetType = paramTypes[idx]
            val value = rawArgs[idx]
            when {
                value == null -> null
                targetType == Int::class.javaPrimitiveType && value is UInt -> value.toInt()
                targetType == Int::class.javaObjectType && value is UInt -> value.toInt()
                targetType == Long::class.javaPrimitiveType && value is ULong -> value.toLong()
                targetType == Long::class.javaObjectType && value is ULong -> value.toLong()
                else -> value
            }
        }

    private fun translateException(cause: Throwable): Throwable {
        if (cause is FfiException) return cause
        val simple = cause.javaClass.simpleName
        val isUniffiError = cause.javaClass.name.contains(".FfiException$")
        if (isUniffiError) {
            val reason = runCatching { readString(cause, "reason") }.getOrElse { cause.message.orEmpty() }
            return when (simple) {
                "InvalidJson" -> FfiException.InvalidJson(reason)
                "InvalidArgument" -> FfiException.InvalidArgument(reason)
                "Crypto" -> FfiException.Crypto(reason)
                "RangeNotSatisfiable" -> FfiException.RangeNotSatisfiable(reason)
                "Io" -> FfiException.Io(reason)
                else -> FfiException.Io(reason)
            }
        }
        return cause
    }

    private fun loadUniffiClass(loader: ClassLoader?, pkg: String, simpleName: String): Class<*> =
        Class.forName("$pkg.$simpleName", true, loader ?: SeaowCoreUniffiMapper::class.java.classLoader)

    private fun instantiateRecord(loader: ClassLoader?, pkg: String, simpleName: String, vararg values: Any?): Any {
        val cls = loadUniffiClass(loader, pkg, simpleName)
        val ctor: Constructor<*> = cls.declaredConstructors.firstOrNull { c ->
            c.parameterCount == values.size &&
                c.parameterTypes.none { p -> p.name == DEFAULT_CTOR_MARKER }
        } ?: cls.declaredConstructors.firstOrNull { c ->
            c.parameterCount == values.size + 1 &&
                c.parameterTypes.last().name == DEFAULT_CTOR_MARKER
        } ?: throw IllegalStateException("No matching primary constructor on ${cls.name}/${values.size}")

        ctor.isAccessible = true
        val paramTypes = ctor.parameterTypes
        val jvmArgs = Array<Any?>(paramTypes.size) { idx ->
            if (idx == values.size) {
                null // DefaultConstructorMarker for value-class constructors
            } else {
                val pType = paramTypes[idx]
                val v = values[idx]
                when {
                    v == null -> null
                    pType == Int::class.javaPrimitiveType && v is UInt -> v.toInt()
                    pType == Long::class.javaPrimitiveType && v is ULong -> v.toLong()
                    else -> v
                }
            }
        }
        return ctor.newInstance(*jvmArgs)
    }

    fun toUniffiEnum(loader: ClassLoader?, pkg: String, enumSimpleName: String, entryName: String): Any {
        val cls = loadUniffiClass(loader, pkg, enumSimpleName)
        val constants = cls.enumConstants ?: throw IllegalStateException("${cls.name} is not an enum")
        return constants.first { (it as Enum<*>).name == entryName }
    }

    private inline fun <reified E : Enum<E>> fromUniffiEnum(raw: Any): E =
        java.lang.Enum.valueOf(E::class.java, (raw as Enum<*>).name)

    // --- Outbound (Bridge -> uniffi.seaowcore) ---

    fun toUniffiAudioSettings(loader: ClassLoader?, pkg: String, s: FfiAudioSettings): Any =
        instantiateRecord(
            loader,
            pkg,
            "FfiAudioSettings",
            s.bandsDb,
            s.crossfade,
            s.crossfadeSeconds,
            toUniffiEnum(loader, pkg, "FfiStreamQuality", s.quality.name),
            s.normalize
        )

    fun toUniffiConnectTrack(loader: ClassLoader?, pkg: String, t: FfiConnectTrack): Any =
        instantiateRecord(
            loader,
            pkg,
            "FfiConnectTrack",
            t.id,
            t.title,
            t.artist,
            t.album,
            t.cover,
            t.durationSeconds,
            t.hue
        )

    fun toUniffiConnectSnapshot(loader: ClassLoader?, pkg: String, s: FfiConnectPlaybackSnapshot): Any =
        instantiateRecord(
            loader,
            pkg,
            "FfiConnectPlaybackSnapshot",
            s.trackId,
            s.title,
            s.artist,
            s.album,
            s.cover,
            s.playing,
            s.positionSeconds,
            s.durationSeconds,
            s.volumePercent,
            s.shuffleMode,
            s.repeatMode,
            s.outputName,
            s.queue.map { toUniffiConnectTrack(loader, pkg, it) },
            s.queueIndex,
            s.priorityCount,
            s.updatedAtMs
        )

    fun toUniffiConnectCommand(loader: ClassLoader?, pkg: String, e: FfiConnectCommandEnvelope): Any =
        instantiateRecord(
            loader,
            pkg,
            "FfiConnectCommandEnvelope",
            e.targetDeviceId,
            e.command,
            e.seekSeconds,
            e.volumePercent,
            e.shuffleMode,
            e.repeatMode,
            e.tracks.map { toUniffiConnectTrack(loader, pkg, it) },
            e.queueIndex,
            e.trackId,
            e.playing,
            e.positionSeconds
        )

    // --- Inbound (uniffi.seaowcore -> Bridge) ---

    fun toUIntList(raw: Any?): List<UInt> =
        (raw as? List<*>).orEmpty().map { elem ->
            when (elem) {
                is UInt -> elem
                is Number -> elem.toInt().toUInt()
                else -> 0u
            }
        }

    fun toDoubleList(raw: Any?): List<Double> =
        (raw as? List<*>).orEmpty().map { (it as Number).toDouble() }

    fun toStringList(raw: Any?): List<String> =
        (raw as? List<*>).orEmpty().map { it as String }

    fun toOptionalULong(raw: Any?): ULong? = when (raw) {
        null -> null
        is ULong -> raw
        is Number -> raw.toLong().toULong()
        else -> null
    }

    @Suppress("UNCHECKED_CAST")
    fun toStringMap(raw: Any?): Map<String, String> = (raw as? Map<String, String>).orEmpty()

    fun fromUniffiEqBand(obj: Any): FfiEqBand = FfiEqBand(
        index = readUInt(obj, "index"),
        centerHz = readUInt(obj, "centerHz"),
        gainDb = readDouble(obj, "gainDb"),
        millibels = readInt(obj, "millibels")
    )

    fun fromUniffiEqPreset(obj: Any): FfiEqPreset = FfiEqPreset(
        id = fromUniffiEnum<FfiEqPresetId>(readField(obj, "id")!!),
        name = readString(obj, "name"),
        gainsDb = toDoubleList(readField(obj, "gainsDb"))
    )

    fun fromUniffiAudioSettings(obj: Any): FfiAudioSettings = FfiAudioSettings(
        bandsDb = toDoubleList(readField(obj, "bandsDb")),
        crossfade = readBoolean(obj, "crossfade"),
        crossfadeSeconds = readUInt(obj, "crossfadeSeconds"),
        quality = fromUniffiEnum<FfiStreamQuality>(readField(obj, "quality")!!),
        normalize = readBoolean(obj, "normalize")
    )

    fun fromUniffiLoudnessGain(obj: Any): FfiLoudnessGain = FfiLoudnessGain(
        targetLufs = readDouble(obj, "targetLufs"),
        truePeakCeilingDb = readDouble(obj, "truePeakCeilingDb"),
        gainDb = readDouble(obj, "gainDb"),
        linearGain = readDouble(obj, "linearGain"),
        limiterActive = readBoolean(obj, "limiterActive")
    )

    fun fromUniffiCrossfadePoint(obj: Any): FfiCrossfadePoint = FfiCrossfadePoint(
        progress = readDouble(obj, "progress"),
        elapsedSeconds = readDouble(obj, "elapsedSeconds"),
        fadeOutGain = readDouble(obj, "fadeOutGain"),
        fadeInGain = readDouble(obj, "fadeInGain")
    )

    fun fromUniffiArtistCredit(obj: Any): FfiArtistCredit = FfiArtistCredit(
        id = readString(obj, "id"),
        name = readString(obj, "name")
    )

    fun fromUniffiTrack(obj: Any): FfiTrack = FfiTrack(
        kind = fromUniffiEnum<FfiItemKind>(readField(obj, "kind")!!),
        id = readString(obj, "id"),
        title = readString(obj, "title"),
        subtitle = readString(obj, "subtitle"),
        artist = readString(obj, "artist"),
        artistId = readOptionalString(obj, "artistId"),
        artists = (readField(obj, "artists") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiArtistCredit) },
        album = readString(obj, "album"),
        albumId = readOptionalString(obj, "albumId"),
        cover = readOptionalString(obj, "cover"),
        durationSeconds = readUInt(obj, "durationSeconds"),
        explicit = readBoolean(obj, "explicit"),
        hasVideoClip = readBoolean(obj, "hasVideoClip"),
        setVideoId = readOptionalString(obj, "setVideoId")
    )

    fun fromUniffiCollectionHeader(obj: Any): FfiCollectionHeader = FfiCollectionHeader(
        title = readString(obj, "title"),
        subtitle = readString(obj, "subtitle"),
        description = readString(obj, "description"),
        cover = readOptionalString(obj, "cover"),
        artist = readString(obj, "artist"),
        artistId = readOptionalString(obj, "artistId"),
        stats = readString(obj, "stats"),
        order = readOptionalString(obj, "order"),
        audioPlaylistId = readOptionalString(obj, "audioPlaylistId"),
        inLibrary = readField(obj, "inLibrary") as? Boolean,
        subscribed = readField(obj, "subscribed") as? Boolean
    )

    fun fromUniffiHomeShelf(obj: Any): FfiHomeShelf = FfiHomeShelf(
        title = readString(obj, "title"),
        items = (readField(obj, "items") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiTrack) }
    )

    fun fromUniffiCollection(obj: Any): FfiCollection = FfiCollection(
        header = readField(obj, "header")?.let(::fromUniffiCollectionHeader),
        tracks = (readField(obj, "tracks") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiTrack) },
        shelves = (readField(obj, "shelves") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiHomeShelf) },
        continuation = readOptionalString(obj, "continuation"),
        songsPlaylistId = readOptionalString(obj, "songsPlaylistId")
    )

    fun fromUniffiSearchResults(obj: Any): FfiSearchResults = FfiSearchResults(
        top = readField(obj, "top")?.let(::fromUniffiTrack),
        items = (readField(obj, "items") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiTrack) }
    )

    fun fromUniffiLyricsLine(obj: Any): FfiLyricsLine = FfiLyricsLine(
        text = readString(obj, "text"),
        startMs = toOptionalULong(readField(obj, "startMs"))
    )

    fun fromUniffiLyrics(obj: Any): FfiLyrics = FfiLyrics(
        lines = (readField(obj, "lines") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiLyricsLine) },
        synced = readBoolean(obj, "synced"),
        source = readOptionalString(obj, "source")
    )

    fun fromUniffiSeaoDerivedKeys(obj: Any): FfiSeaoDerivedKeys = FfiSeaoDerivedKeys(
        fileKey = readField(obj, "fileKey") as ByteArray,
        headerKey = readField(obj, "headerKey") as ByteArray,
        noncePrefix = readField(obj, "noncePrefix") as ByteArray
    )

    fun fromUniffiSeaoContainerInfo(obj: Any): FfiSeaoContainerInfo = FfiSeaoContainerInfo(
        payloadLen = readULong(obj, "payloadLen"),
        chunkSize = readUInt(obj, "chunkSize"),
        mimeType = readString(obj, "mimeType"),
        containerLen = readULong(obj, "containerLen")
    )

    fun fromUniffiSeaoRangeSlice(obj: Any): FfiSeaoRangeSlice = FfiSeaoRangeSlice(
        bytes = readField(obj, "bytes") as ByteArray,
        start = readULong(obj, "start"),
        end = readULong(obj, "end"),
        payloadLen = readULong(obj, "payloadLen"),
        mimeType = readString(obj, "mimeType")
    )

    fun fromUniffiHttpByteRange(obj: Any): FfiHttpByteRange = FfiHttpByteRange(
        start = readULong(obj, "start"),
        end = readULong(obj, "end"),
        length = readULong(obj, "length"),
        totalLen = readULong(obj, "totalLen"),
        isPartial = readBoolean(obj, "isPartial")
    )

    fun fromUniffiNormalizedCover(obj: Any): FfiNormalizedCover = FfiNormalizedCover(
        fetchUrl = readString(obj, "fetchUrl"),
        hash = readString(obj, "hash")
    )

    fun fromUniffiAndroidStorageLayout(obj: Any): FfiAndroidStorageLayout = FfiAndroidStorageLayout(
        appRoot = readString(obj, "appRoot"),
        offlineDir = readString(obj, "offlineDir"),
        logsDir = readString(obj, "logsDir"),
        uiBundlesDir = readString(obj, "uiBundlesDir"),
        updatesCacheDir = readString(obj, "updatesCacheDir"),
        picturesDir = readOptionalString(obj, "picturesDir")
    )

    fun fromUniffiConnectTrack(obj: Any): FfiConnectTrack = FfiConnectTrack(
        id = readString(obj, "id"),
        title = readString(obj, "title"),
        artist = readString(obj, "artist"),
        album = readString(obj, "album"),
        cover = readOptionalString(obj, "cover"),
        durationSeconds = readUInt(obj, "durationSeconds"),
        hue = readUInt(obj, "hue")
    )

    fun fromUniffiConnectSnapshot(obj: Any): FfiConnectPlaybackSnapshot = FfiConnectPlaybackSnapshot(
        trackId = readOptionalString(obj, "trackId"),
        title = readString(obj, "title"),
        artist = readString(obj, "artist"),
        album = readString(obj, "album"),
        cover = readOptionalString(obj, "cover"),
        playing = readBoolean(obj, "playing"),
        positionSeconds = readDouble(obj, "positionSeconds"),
        durationSeconds = readDouble(obj, "durationSeconds"),
        volumePercent = readUInt(obj, "volumePercent"),
        shuffleMode = readString(obj, "shuffleMode"),
        repeatMode = readString(obj, "repeatMode"),
        outputName = readString(obj, "outputName"),
        queue = (readField(obj, "queue") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiConnectTrack) },
        queueIndex = readUInt(obj, "queueIndex"),
        priorityCount = readUInt(obj, "priorityCount"),
        updatedAtMs = readULong(obj, "updatedAtMs")
    )

    fun fromUniffiConnectCommand(obj: Any): FfiConnectCommandEnvelope = FfiConnectCommandEnvelope(
        targetDeviceId = readString(obj, "targetDeviceId"),
        command = readString(obj, "command"),
        seekSeconds = (readField(obj, "seekSeconds") as? Number)?.toDouble(),
        volumePercent = readOptionalUInt(obj, "volumePercent"),
        shuffleMode = readOptionalString(obj, "shuffleMode"),
        repeatMode = readOptionalString(obj, "repeatMode"),
        tracks = (readField(obj, "tracks") as? List<*>).orEmpty().mapNotNull { it?.let(::fromUniffiConnectTrack) },
        queueIndex = readOptionalUInt(obj, "queueIndex"),
        trackId = readOptionalString(obj, "trackId"),
        playing = readField(obj, "playing") as? Boolean,
        positionSeconds = (readField(obj, "positionSeconds") as? Number)?.toDouble()
    )

    // --- Low-Level Backing Field Readers ---

    private fun readField(obj: Any, fieldName: String): Any? {
        val f = obj.javaClass.getDeclaredField(fieldName)
        f.isAccessible = true
        return f.get(obj)
    }

    private fun readString(obj: Any, name: String): String = (readField(obj, name) as? String).orEmpty()
    private fun readOptionalString(obj: Any, name: String): String? = readField(obj, name) as? String
    private fun readBoolean(obj: Any, name: String): Boolean = (readField(obj, name) as? Boolean) ?: false
    private fun readInt(obj: Any, name: String): Int = (readField(obj, name) as? Number)?.toInt() ?: 0
    private fun readDouble(obj: Any, name: String): Double = (readField(obj, name) as? Number)?.toDouble() ?: 0.0

    private fun readUInt(obj: Any, name: String): UInt = when (val v = readField(obj, name)) {
        is UInt -> v
        is Number -> v.toInt().toUInt()
        else -> 0u
    }

    private fun readOptionalUInt(obj: Any, name: String): UInt? = when (val v = readField(obj, name)) {
        null -> null
        is UInt -> v
        is Number -> v.toInt().toUInt()
        else -> null
    }

    private fun readULong(obj: Any, name: String): ULong = when (val v = readField(obj, name)) {
        is ULong -> v
        is Number -> v.toLong().toULong()
        else -> 0uL
    }
}
