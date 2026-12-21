package com.seaow.music.bridge

/**
 * Typed Kotlin domain bridge matching the Rust `seaowcore` UniFFI (`uniffi = "0.29"`) contract 1:1.
 *
 * Mirrors every enum, error variant, record, and `ffi*` function generated in `package uniffi.seaowcore`
 * from `core/src/ffi/{mod,audio,catalog,offline,platform}.rs`:
 * - **Audio DSP**: 10-band EQ (`31 Hz .. 16 kHz`, `[-12, +12]` dB, millibels), presets, loudness
 *   normalization (`-14.0` LUFS, `-1.5` dBTP ceiling), and equal-power (`cos`/`sin`) crossfade curves.
 * - **Catalog & InnerTube Parsers**: Home, Explore, Search, Playlist, Album, Artist, Suggestions,
 *   and timed/plain Lyrics JSON parsers.
 * - **Offline `.seao` v2 Cryptography**: HKDF-SHA256 account/file key derivation, atomic on-disk
 *   80-byte authenticated header + 64 KiB ChaCha20-Poly1305 chunked encryption, header inspection,
 *   RAM-only byte-range decryption, HTTP `Range` parsing, cover normalization, and SSRF allowlists.
 * - **Platform, Connect & Last.fm**: `Seaow/Music` Scoped Storage paths, Seaow Connect pair codes
 *   and snapshot/command JSON framing, and Last.fm allowlist + RFC 1321 MD5 signing.
 *
 * Automatically delegates to `libseaowcore.so` via [SeaowCoreFfi] when loaded on Android and falls
 * back deterministically to [SeaowCoreJvmFallback] in host JVM unit tests.
 */
sealed class FfiException(override val message: String) : Exception(message) {
    class InvalidJson(val reason: String) : FfiException("Invalid JSON payload: $reason")
    class InvalidArgument(val reason: String) : FfiException("Invalid parameter: $reason")
    class Crypto(val reason: String) : FfiException("Cryptography failure: $reason")
    class RangeNotSatisfiable(val reason: String) : FfiException("Byte range not satisfiable: $reason")
    class Io(val reason: String) : FfiException("I/O error: $reason")
}

enum class FfiStreamQuality(val wireName: String) {
    LOW("low"),
    NORMAL("normal"),
    HIGH("high");

    companion object {
        fun fromWire(raw: String): FfiStreamQuality = when (raw.trim().lowercase()) {
            "low" -> LOW
            "normal" -> NORMAL
            else -> HIGH
        }
    }
}

enum class FfiEqPresetId(val wireName: String) {
    FLAT("flat"),
    BASS("bass"),
    TREBLE("treble"),
    VOCAL("vocal");

    fun defaultGainsDb(): List<Double> = when (this) {
        FLAT -> List(10) { 0.0 }
        BASS -> listOf(6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        TREBLE -> listOf(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0)
        VOCAL -> listOf(-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0)
    }
}

enum class FfiItemKind {
    TRACK,
    EPISODE,
    ALBUM,
    PLAYLIST,
    ARTIST,
    PROFILE,
    PODCAST,
    OTHER
}

enum class FfiMediaUrlKind {
    STREAM,
    COVER,
    ANY_MEDIA
}

// --- Audio Records ---

data class FfiEqBand(
    val index: UInt,
    val centerHz: UInt,
    val gainDb: Double,
    val millibels: Int
)

data class FfiEqPreset(
    val id: FfiEqPresetId,
    val name: String,
    val gainsDb: List<Double>
)

data class FfiAudioSettings(
    val bandsDb: List<Double> = emptyList(),
    val crossfade: Boolean = false,
    val crossfadeSeconds: UInt = 5u,
    val quality: FfiStreamQuality = FfiStreamQuality.HIGH,
    val normalize: Boolean = false
)

data class FfiLoudnessGain(
    val targetLufs: Double,
    val truePeakCeilingDb: Double,
    val gainDb: Double,
    val linearGain: Double,
    val limiterActive: Boolean
)

data class FfiCrossfadePoint(
    val progress: Double,
    val elapsedSeconds: Double,
    val fadeOutGain: Double,
    val fadeInGain: Double
)

// --- Catalog Records ---

data class FfiArtistCredit(
    val id: String,
    val name: String
)

data class FfiTrack(
    val kind: FfiItemKind = FfiItemKind.TRACK,
    val id: String,
    val title: String,
    val subtitle: String = "",
    val artist: String = "",
    val artistId: String? = null,
    val artists: List<FfiArtistCredit> = emptyList(),
    val album: String = "",
    val albumId: String? = null,
    val cover: String? = null,
    val durationSeconds: UInt = 0u,
    val explicit: Boolean = false,
    val hasVideoClip: Boolean = false,
    val setVideoId: String? = null
)

data class FfiCollectionHeader(
    val title: String,
    val subtitle: String = "",
    val description: String = "",
    val cover: String? = null,
    val artist: String = "",
    val artistId: String? = null,
    val stats: String = "",
    val order: String? = null,
    val audioPlaylistId: String? = null,
    val inLibrary: Boolean? = null,
    val subscribed: Boolean? = null
)

data class FfiHomeShelf(
    val title: String,
    val items: List<FfiTrack>
)

data class FfiCollection(
    val header: FfiCollectionHeader? = null,
    val tracks: List<FfiTrack> = emptyList(),
    val shelves: List<FfiHomeShelf> = emptyList(),
    val continuation: String? = null,
    val songsPlaylistId: String? = null
)

data class FfiSearchResults(
    val top: FfiTrack? = null,
    val items: List<FfiTrack> = emptyList()
)

data class FfiLyricsLine(
    val text: String,
    val startMs: ULong? = null
)

data class FfiLyrics(
    val lines: List<FfiLyricsLine> = emptyList(),
    val synced: Boolean = false,
    val source: String? = null
)

// --- Offline .seao v2 Records ---

data class FfiSeaoDerivedKeys(
    val fileKey: ByteArray,
    val headerKey: ByteArray,
    val noncePrefix: ByteArray
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is FfiSeaoDerivedKeys) return false
        return fileKey.contentEquals(other.fileKey) &&
            headerKey.contentEquals(other.headerKey) &&
            noncePrefix.contentEquals(other.noncePrefix)
    }

    override fun hashCode(): Int {
        var result = fileKey.contentHashCode()
        result = 31 * result + headerKey.contentHashCode()
        result = 31 * result + noncePrefix.contentHashCode()
        return result
    }
}

data class FfiSeaoContainerInfo(
    val payloadLen: ULong,
    val chunkSize: UInt,
    val mimeType: String,
    val containerLen: ULong
)

data class FfiSeaoRangeSlice(
    val bytes: ByteArray,
    val start: ULong,
    val end: ULong,
    val payloadLen: ULong,
    val mimeType: String
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is FfiSeaoRangeSlice) return false
        return bytes.contentEquals(other.bytes) &&
            start == other.start &&
            end == other.end &&
            payloadLen == other.payloadLen &&
            mimeType == other.mimeType
    }

    override fun hashCode(): Int {
        var result = bytes.contentHashCode()
        result = 31 * result + start.hashCode()
        result = 31 * result + end.hashCode()
        result = 31 * result + payloadLen.hashCode()
        result = 31 * result + mimeType.hashCode()
        return result
    }
}

data class FfiHttpByteRange(
    val start: ULong,
    val end: ULong,
    val length: ULong,
    val totalLen: ULong,
    val isPartial: Boolean
)

data class FfiNormalizedCover(
    val fetchUrl: String,
    val hash: String
)

// --- Platform & Seaow Connect Records ---

data class FfiAndroidStorageLayout(
    val appRoot: String,
    val offlineDir: String,
    val logsDir: String,
    val uiBundlesDir: String,
    val updatesCacheDir: String,
    val picturesDir: String?
)

data class FfiConnectTrack(
    val id: String,
    val title: String,
    val artist: String = "",
    val album: String = "",
    val cover: String? = null,
    val durationSeconds: UInt = 0u,
    val hue: UInt = 0u
)

data class FfiConnectPlaybackSnapshot(
    val trackId: String?,
    val title: String,
    val artist: String,
    val album: String,
    val cover: String?,
    val playing: Boolean,
    val positionSeconds: Double,
    val durationSeconds: Double,
    val volumePercent: UInt,
    val shuffleMode: String,
    val repeatMode: String,
    val outputName: String,
    val queue: List<FfiConnectTrack>,
    val queueIndex: UInt,
    val priorityCount: UInt,
    val updatedAtMs: ULong
)

data class FfiConnectCommandEnvelope(
    val targetDeviceId: String,
    val command: String,
    val seekSeconds: Double? = null,
    val volumePercent: UInt? = null,
    val shuffleMode: String? = null,
    val repeatMode: String? = null,
    val tracks: List<FfiConnectTrack> = emptyList(),
    val queueIndex: UInt? = null,
    val trackId: String? = null,
    val playing: Boolean? = null,
    val positionSeconds: Double? = null
)

// --- 1:1 UniFFI Function Contract (`package uniffi.seaowcore`) ---

interface SeaowCoreBindings {
    val isNativeUniffiLoaded: Boolean

    fun ffiCoreVersion(): String

    // Audio DSP
    fun ffiEqBandFrequencies(): List<UInt>
    fun ffiEqMaxGainDb(): Double
    fun ffiEqPresets(): List<FfiEqPreset>
    fun ffiEqPresetGains(preset: FfiEqPresetId): List<Double>
    fun ffiClampEqBands(gainsDb: List<Double>): List<FfiEqBand>
    fun ffiSanitizeAudioSettings(settings: FfiAudioSettings): FfiAudioSettings
    fun ffiAudioFilterChain(settings: FfiAudioSettings): String
    fun ffiStreamBitrateCeiling(quality: FfiStreamQuality): ULong?
    fun ffiCalculateLoudnessGain(
        integratedLufs: Double?,
        truePeakDb: Double?,
        bandsDb: List<Double>,
        normalize: Boolean
    ): FfiLoudnessGain
    fun ffiEqualPowerCrossfade(elapsedSeconds: Double, durationSeconds: UInt): FfiCrossfadePoint
    fun ffiEqualPowerCrossfadeCurve(durationSeconds: UInt, steps: UInt): List<FfiCrossfadePoint>

    // Catalog & InnerTube JSON Parsers
    @Throws(FfiException::class)
    fun ffiParseHomeJson(rawJson: String): List<FfiHomeShelf>
    @Throws(FfiException::class)
    fun ffiParseExploreJson(rawJson: String): FfiCollection
    @Throws(FfiException::class)
    fun ffiParsePlaylistJson(rawJson: String): FfiCollection
    @Throws(FfiException::class)
    fun ffiParseAlbumJson(rawJson: String): FfiCollection
    @Throws(FfiException::class)
    fun ffiParseArtistJson(rawJson: String): FfiCollection
    @Throws(FfiException::class)
    fun ffiParseSearchJson(rawJson: String): FfiSearchResults
    @Throws(FfiException::class)
    fun ffiParseSuggestionsJson(rawJson: String): List<String>
    @Throws(FfiException::class)
    fun ffiParseLyricsJson(rawJson: String): FfiLyrics

    // Offline .seao v2 AEAD Cryptography & HTTP Range Slicing
    @Throws(FfiException::class)
    fun ffiDeriveAccountMasterKey(accountId: String, deviceSecret: ByteArray): ByteArray
    @Throws(FfiException::class)
    fun ffiDeriveSeaoKey(accountKey: ByteArray, salt: ByteArray): FfiSeaoDerivedKeys
    @Throws(FfiException::class)
    fun ffiEncryptSeaoV2(
        path: String,
        accountKey: ByteArray,
        plaintext: ByteArray,
        mimeType: String
    ): FfiSeaoContainerInfo
    @Throws(FfiException::class)
    fun ffiInspectSeaoV2(path: String, accountKey: ByteArray): FfiSeaoContainerInfo
    @Throws(FfiException::class)
    fun ffiDecryptSeaoV2Range(
        path: String,
        accountKey: ByteArray,
        start: ULong,
        end: ULong
    ): FfiSeaoRangeSlice
    @Throws(FfiException::class)
    fun ffiParseHttpByteRange(rangeHeader: String?, totalLen: ULong): FfiHttpByteRange
    fun ffiIsAllowedMediaUrl(url: String, kind: FfiMediaUrlKind): Boolean
    fun ffiNormalizeCoverUrl(url: String): FfiNormalizedCover

    // Platform Paths, Seaow Connect & Last.fm
    @Throws(FfiException::class)
    fun ffiResolveAndroidStoragePaths(
        filesDir: String,
        cacheDir: String,
        externalFilesDir: String?
    ): FfiAndroidStorageLayout
    fun ffiResolveChannelFolder(productOrIdentifier: String): String
    @Throws(FfiException::class)
    fun ffiResolveSeaowSubpath(
        baseDir: String,
        channelOrIdentifier: String,
        subpath: String?
    ): String
    fun ffiExtractConnectPairCode(raw: String): String?
    @Throws(FfiException::class)
    fun ffiSerializeConnectSnapshotJson(snapshot: FfiConnectPlaybackSnapshot): String
    @Throws(FfiException::class)
    fun ffiParseConnectSnapshotJson(rawJson: String): FfiConnectPlaybackSnapshot
    @Throws(FfiException::class)
    fun ffiSerializeConnectCommandJson(envelope: FfiConnectCommandEnvelope): String
    @Throws(FfiException::class)
    fun ffiParseConnectCommandJson(rawJson: String): FfiConnectCommandEnvelope
    @Throws(FfiException::class)
    fun ffiLastfmValidateParams(params: Map<String, String>)
    @Throws(FfiException::class)
    fun ffiLastfmSignParams(params: Map<String, String>, apiSecret: String): String
    @Throws(FfiException::class)
    fun ffiLastfmBuildSignedForm(
        params: Map<String, String>,
        apiSecret: String
    ): Map<String, String>
}

object SeaowCoreBridge : SeaowCoreBindings {
    const val UNIFFI_NAMESPACE = "seaowcore"
    const val UNIFFI_KOTLIN_PACKAGE = "uniffi.seaowcore"
    const val NATIVE_LIBRARY_NAME = "seaowcore"

    const val SEAO_HEADER_BYTES = 80
    const val SEAO_CHUNK_BYTES = 65_536
    const val SEAO_TAG_BYTES = 16

    val EQ_BAND_HZ: List<UInt> = listOf(31u, 62u, 125u, 250u, 500u, 1_000u, 2_000u, 4_000u, 8_000u, 16_000u)
    const val EQ_MAX_GAIN_DB: Double = 12.0
    const val CROSSFADE_MIN_SEC: UInt = 1u
    const val CROSSFADE_MAX_SEC: UInt = 12u

    @Volatile
    private var activeDelegate: SeaowCoreBindings = discoverDefaultBindings()

    private fun discoverDefaultBindings(): SeaowCoreBindings {
        val loaded = runCatching {
            val clazz = Class.forName("com.seaow.music.bridge.SeaowCoreFfi")
            val loader = clazz.getDeclaredMethod("tryCreateNativeBindings")
            loader.invoke(null) as? SeaowCoreBindings
        }.getOrNull()
        return loaded ?: SeaowCoreJvmFallback
    }

    /** Overrides the active bindings in tests or custom native bootstrapper flows. */
    fun installBindingsForTesting(bindings: SeaowCoreBindings?) {
        activeDelegate = bindings ?: discoverDefaultBindings()
    }

    override val isNativeUniffiLoaded: Boolean get() = activeDelegate.isNativeUniffiLoaded

    override fun ffiCoreVersion(): String = activeDelegate.ffiCoreVersion()
    override fun ffiEqBandFrequencies(): List<UInt> = activeDelegate.ffiEqBandFrequencies()
    override fun ffiEqMaxGainDb(): Double = activeDelegate.ffiEqMaxGainDb()
    override fun ffiEqPresets(): List<FfiEqPreset> = activeDelegate.ffiEqPresets()
    override fun ffiEqPresetGains(preset: FfiEqPresetId): List<Double> = activeDelegate.ffiEqPresetGains(preset)
    override fun ffiClampEqBands(gainsDb: List<Double>): List<FfiEqBand> = activeDelegate.ffiClampEqBands(gainsDb)
    override fun ffiSanitizeAudioSettings(settings: FfiAudioSettings): FfiAudioSettings =
        activeDelegate.ffiSanitizeAudioSettings(settings)
    override fun ffiAudioFilterChain(settings: FfiAudioSettings): String =
        activeDelegate.ffiAudioFilterChain(settings)
    override fun ffiStreamBitrateCeiling(quality: FfiStreamQuality): ULong? =
        activeDelegate.ffiStreamBitrateCeiling(quality)
    override fun ffiCalculateLoudnessGain(
        integratedLufs: Double?,
        truePeakDb: Double?,
        bandsDb: List<Double>,
        normalize: Boolean
    ): FfiLoudnessGain = activeDelegate.ffiCalculateLoudnessGain(integratedLufs, truePeakDb, bandsDb, normalize)
    override fun ffiEqualPowerCrossfade(elapsedSeconds: Double, durationSeconds: UInt): FfiCrossfadePoint =
        activeDelegate.ffiEqualPowerCrossfade(elapsedSeconds, durationSeconds)
    override fun ffiEqualPowerCrossfadeCurve(durationSeconds: UInt, steps: UInt): List<FfiCrossfadePoint> =
        activeDelegate.ffiEqualPowerCrossfadeCurve(durationSeconds, steps)

    override fun ffiParseHomeJson(rawJson: String): List<FfiHomeShelf> = activeDelegate.ffiParseHomeJson(rawJson)
    override fun ffiParseExploreJson(rawJson: String): FfiCollection = activeDelegate.ffiParseExploreJson(rawJson)
    override fun ffiParsePlaylistJson(rawJson: String): FfiCollection = activeDelegate.ffiParsePlaylistJson(rawJson)
    override fun ffiParseAlbumJson(rawJson: String): FfiCollection = activeDelegate.ffiParseAlbumJson(rawJson)
    override fun ffiParseArtistJson(rawJson: String): FfiCollection = activeDelegate.ffiParseArtistJson(rawJson)
    override fun ffiParseSearchJson(rawJson: String): FfiSearchResults = activeDelegate.ffiParseSearchJson(rawJson)
    override fun ffiParseSuggestionsJson(rawJson: String): List<String> = activeDelegate.ffiParseSuggestionsJson(rawJson)
    override fun ffiParseLyricsJson(rawJson: String): FfiLyrics = activeDelegate.ffiParseLyricsJson(rawJson)

    override fun ffiDeriveAccountMasterKey(accountId: String, deviceSecret: ByteArray): ByteArray =
        activeDelegate.ffiDeriveAccountMasterKey(accountId, deviceSecret)
    override fun ffiDeriveSeaoKey(accountKey: ByteArray, salt: ByteArray): FfiSeaoDerivedKeys =
        activeDelegate.ffiDeriveSeaoKey(accountKey, salt)
    override fun ffiEncryptSeaoV2(
        path: String,
        accountKey: ByteArray,
        plaintext: ByteArray,
        mimeType: String
    ): FfiSeaoContainerInfo = activeDelegate.ffiEncryptSeaoV2(path, accountKey, plaintext, mimeType)
    override fun ffiInspectSeaoV2(path: String, accountKey: ByteArray): FfiSeaoContainerInfo =
        activeDelegate.ffiInspectSeaoV2(path, accountKey)
    override fun ffiDecryptSeaoV2Range(
        path: String,
        accountKey: ByteArray,
        start: ULong,
        end: ULong
    ): FfiSeaoRangeSlice = activeDelegate.ffiDecryptSeaoV2Range(path, accountKey, start, end)
    override fun ffiParseHttpByteRange(rangeHeader: String?, totalLen: ULong): FfiHttpByteRange =
        activeDelegate.ffiParseHttpByteRange(rangeHeader, totalLen)
    override fun ffiIsAllowedMediaUrl(url: String, kind: FfiMediaUrlKind): Boolean =
        activeDelegate.ffiIsAllowedMediaUrl(url, kind)
    override fun ffiNormalizeCoverUrl(url: String): FfiNormalizedCover = activeDelegate.ffiNormalizeCoverUrl(url)

    override fun ffiResolveAndroidStoragePaths(
        filesDir: String,
        cacheDir: String,
        externalFilesDir: String?
    ): FfiAndroidStorageLayout =
        activeDelegate.ffiResolveAndroidStoragePaths(filesDir, cacheDir, externalFilesDir)
    override fun ffiResolveChannelFolder(productOrIdentifier: String): String =
        activeDelegate.ffiResolveChannelFolder(productOrIdentifier)
    override fun ffiResolveSeaowSubpath(
        baseDir: String,
        channelOrIdentifier: String,
        subpath: String?
    ): String = activeDelegate.ffiResolveSeaowSubpath(baseDir, channelOrIdentifier, subpath)
    override fun ffiExtractConnectPairCode(raw: String): String? = activeDelegate.ffiExtractConnectPairCode(raw)
    override fun ffiSerializeConnectSnapshotJson(snapshot: FfiConnectPlaybackSnapshot): String =
        activeDelegate.ffiSerializeConnectSnapshotJson(snapshot)
    override fun ffiParseConnectSnapshotJson(rawJson: String): FfiConnectPlaybackSnapshot =
        activeDelegate.ffiParseConnectSnapshotJson(rawJson)
    override fun ffiSerializeConnectCommandJson(envelope: FfiConnectCommandEnvelope): String =
        activeDelegate.ffiSerializeConnectCommandJson(envelope)
    override fun ffiParseConnectCommandJson(rawJson: String): FfiConnectCommandEnvelope =
        activeDelegate.ffiParseConnectCommandJson(rawJson)
    override fun ffiLastfmValidateParams(params: Map<String, String>) =
        activeDelegate.ffiLastfmValidateParams(params)
    override fun ffiLastfmSignParams(params: Map<String, String>, apiSecret: String): String =
        activeDelegate.ffiLastfmSignParams(params, apiSecret)
    override fun ffiLastfmBuildSignedForm(
        params: Map<String, String>,
        apiSecret: String
    ): Map<String, String> = activeDelegate.ffiLastfmBuildSignedForm(params, apiSecret)
}
