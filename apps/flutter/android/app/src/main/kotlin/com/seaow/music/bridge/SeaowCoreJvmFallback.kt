package com.seaow.music.bridge

import java.io.File
import java.security.MessageDigest
import java.util.Locale
import java.util.TreeMap
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * Deterministic pure-Kotlin JVM fallback implementing 100% of `uniffi.seaowcore` ([SeaowCoreBindings])
 * with bit-for-bit parity against `core/src/ffi/{audio,catalog,offline,platform}.rs`.
 *
 * Delegates `.seao` v2 AEAD container cryptography to [SeaowCoreSeaoJvmCrypto] and catalog/Connect
 * JSON parsing to [SeaowCoreJsonSupport]. Activated automatically on host JVMs when `libseaowcore.so`
 * is not loaded in `java.library.path`.
 */
internal object SeaowCoreJvmFallback : SeaowCoreBindings {
    private const val TARGET_LOUDNESS_LUFS = -14.0
    private const val NORMALIZED_TRUE_PEAK_CEILING_DB = -1.5
    private const val LIMITER_TRUE_PEAK_CEILING_DB = -0.3
    private const val FALLBACK_MAKEUP_GAIN_DB = 3.5

    private val ALLOWED_LASTFM_METHODS = setOf(
        "auth.getMobileSession",
        "track.updateNowPlaying",
        "track.scrobble"
    )

    override val isNativeUniffiLoaded: Boolean = false

    override fun ffiCoreVersion(): String = "0.1.0"

    // --- Audio DSP ---

    override fun ffiEqBandFrequencies(): List<UInt> = SeaowCoreBridge.EQ_BAND_HZ

    override fun ffiEqMaxGainDb(): Double = SeaowCoreBridge.EQ_MAX_GAIN_DB

    override fun ffiEqPresets(): List<FfiEqPreset> = FfiEqPresetId.entries.map { id ->
        FfiEqPreset(id = id, name = id.wireName, gainsDb = id.defaultGainsDb())
    }

    override fun ffiEqPresetGains(preset: FfiEqPresetId): List<Double> = preset.defaultGainsDb()

    override fun ffiClampEqBands(gainsDb: List<Double>): List<FfiEqBand> =
        SeaowCoreBridge.EQ_BAND_HZ.mapIndexed { idx, hz ->
            val raw = gainsDb.getOrNull(idx) ?: 0.0
            val clamped = if (raw.isFinite()) {
                raw.coerceIn(-SeaowCoreBridge.EQ_MAX_GAIN_DB, SeaowCoreBridge.EQ_MAX_GAIN_DB)
            } else {
                0.0
            }
            FfiEqBand(
                index = idx.toUInt(),
                centerHz = hz,
                gainDb = clamped,
                millibels = (clamped * 100.0).roundToInt()
            )
        }

    override fun ffiSanitizeAudioSettings(settings: FfiAudioSettings): FfiAudioSettings {
        val cleanBands = if (
            settings.bandsDb.size != SeaowCoreBridge.EQ_BAND_HZ.size ||
            settings.bandsDb.any { !it.isFinite() }
        ) {
            emptyList()
        } else {
            settings.bandsDb.map {
                it.coerceIn(-SeaowCoreBridge.EQ_MAX_GAIN_DB, SeaowCoreBridge.EQ_MAX_GAIN_DB)
            }
        }
        val cleanCrossfade = settings.crossfadeSeconds.coerceIn(
            SeaowCoreBridge.CROSSFADE_MIN_SEC,
            SeaowCoreBridge.CROSSFADE_MAX_SEC
        )
        return settings.copy(bandsDb = cleanBands, crossfadeSeconds = cleanCrossfade)
    }

    override fun ffiAudioFilterChain(settings: FfiAudioSettings): String {
        val clean = ffiSanitizeAudioSettings(settings)
        val filters = ArrayList<String>(12)
        if (clean.bandsDb.size == SeaowCoreBridge.EQ_BAND_HZ.size) {
            for (i in SeaowCoreBridge.EQ_BAND_HZ.indices) {
                val hz = SeaowCoreBridge.EQ_BAND_HZ[i]
                val gain = clean.bandsDb[i]
                if (abs(gain) >= 0.05) {
                    filters.add(String.format(Locale.ROOT, "equalizer=f=%d:t=o:w=1:g=%.1f", hz.toInt(), gain))
                }
            }
            if (clean.bandsDb.any { it >= 0.05 }) {
                filters.add("alimiter=limit=0.95:level=0")
            }
        }
        if (clean.normalize) {
            filters.add("loudnorm=I=-14:TP=-1.5:LRA=11:linear=true")
        }
        return if (filters.isEmpty()) "" else "lavfi=[${filters.joinToString(",")}]"
    }

    override fun ffiStreamBitrateCeiling(quality: FfiStreamQuality): ULong? = when (quality) {
        FfiStreamQuality.LOW -> 80_000uL
        FfiStreamQuality.NORMAL -> 160_000uL
        FfiStreamQuality.HIGH -> null
    }

    override fun ffiCalculateLoudnessGain(
        integratedLufs: Double?,
        truePeakDb: Double?,
        bandsDb: List<Double>,
        normalize: Boolean
    ): FfiLoudnessGain {
        val clampedBands = ffiClampEqBands(bandsDb)
        val maxBoost = clampedBands.fold(0.0) { acc, b -> max(acc, b.gainDb) }
        val hasPositiveEq = clampedBands.any { it.gainDb >= 0.05 }
        val limiterActive = normalize || hasPositiveEq

        if (!normalize) {
            return FfiLoudnessGain(
                targetLufs = TARGET_LOUDNESS_LUFS,
                truePeakCeilingDb = if (hasPositiveEq) LIMITER_TRUE_PEAK_CEILING_DB else 0.0,
                gainDb = 0.0,
                linearGain = 1.0,
                limiterActive = limiterActive
            )
        }

        val rawGainDb = if (integratedLufs != null && integratedLufs.isFinite()) {
            (TARGET_LOUDNESS_LUFS - integratedLufs).coerceIn(
                -SeaowCoreBridge.EQ_MAX_GAIN_DB,
                SeaowCoreBridge.EQ_MAX_GAIN_DB
            )
        } else {
            FALLBACK_MAKEUP_GAIN_DB
        }

        val gainDb = if (truePeakDb != null && truePeakDb.isFinite()) {
            val maxSafe = NORMALIZED_TRUE_PEAK_CEILING_DB - truePeakDb - maxBoost
            min(rawGainDb, maxSafe).coerceIn(
                -SeaowCoreBridge.EQ_MAX_GAIN_DB,
                SeaowCoreBridge.EQ_MAX_GAIN_DB
            )
        } else {
            (rawGainDb - min(maxBoost * 0.25, 3.0)).coerceIn(
                -SeaowCoreBridge.EQ_MAX_GAIN_DB,
                SeaowCoreBridge.EQ_MAX_GAIN_DB
            )
        }

        return FfiLoudnessGain(
            targetLufs = TARGET_LOUDNESS_LUFS,
            truePeakCeilingDb = NORMALIZED_TRUE_PEAK_CEILING_DB,
            gainDb = gainDb,
            linearGain = 10.0.pow(gainDb / 20.0),
            limiterActive = limiterActive
        )
    }

    override fun ffiEqualPowerCrossfade(elapsedSeconds: Double, durationSeconds: UInt): FfiCrossfadePoint {
        val clampedDuration = durationSeconds
            .coerceIn(SeaowCoreBridge.CROSSFADE_MIN_SEC, SeaowCoreBridge.CROSSFADE_MAX_SEC)
            .toDouble()
        val safeElapsed = if (elapsedSeconds.isFinite()) elapsedSeconds.coerceIn(0.0, clampedDuration) else 0.0
        val progress = (safeElapsed / clampedDuration).coerceIn(0.0, 1.0)
        val angle = progress * (PI / 2.0)
        return FfiCrossfadePoint(
            progress = progress,
            elapsedSeconds = safeElapsed,
            fadeOutGain = cos(angle),
            fadeInGain = sin(angle)
        )
    }

    override fun ffiEqualPowerCrossfadeCurve(durationSeconds: UInt, steps: UInt): List<FfiCrossfadePoint> {
        val count = steps.coerceIn(2u, 256u).toInt()
        val clampedDur = durationSeconds
            .coerceIn(SeaowCoreBridge.CROSSFADE_MIN_SEC, SeaowCoreBridge.CROSSFADE_MAX_SEC)
            .toDouble()
        return (0 until count).map { idx ->
            val elapsed = clampedDur * idx.toDouble() / (count - 1).toDouble()
            ffiEqualPowerCrossfade(elapsed, durationSeconds)
        }
    }

    // --- Catalog & InnerTube JSON Parsers ---

    override fun ffiParseHomeJson(rawJson: String): List<FfiHomeShelf> =
        SeaowCoreJsonSupport.parseHomeJson(rawJson)
    override fun ffiParseExploreJson(rawJson: String): FfiCollection =
        SeaowCoreJsonSupport.parseCollectionJson(rawJson)
    override fun ffiParsePlaylistJson(rawJson: String): FfiCollection =
        SeaowCoreJsonSupport.parseCollectionJson(rawJson)
    override fun ffiParseAlbumJson(rawJson: String): FfiCollection =
        SeaowCoreJsonSupport.parseCollectionJson(rawJson)
    override fun ffiParseArtistJson(rawJson: String): FfiCollection =
        SeaowCoreJsonSupport.parseCollectionJson(rawJson)
    override fun ffiParseSearchJson(rawJson: String): FfiSearchResults =
        SeaowCoreJsonSupport.parseSearchJson(rawJson)
    override fun ffiParseSuggestionsJson(rawJson: String): List<String> =
        SeaowCoreJsonSupport.parseSuggestionsJson(rawJson)
    override fun ffiParseLyricsJson(rawJson: String): FfiLyrics =
        SeaowCoreJsonSupport.parseLyricsJson(rawJson)

    // --- Offline .seao v2 AEAD Cryptography & HTTP Range Slicing ---

    override fun ffiDeriveAccountMasterKey(accountId: String, deviceSecret: ByteArray): ByteArray =
        SeaowCoreSeaoJvmCrypto.deriveAccountMasterKey(accountId, deviceSecret)
    override fun ffiDeriveSeaoKey(accountKey: ByteArray, salt: ByteArray): FfiSeaoDerivedKeys =
        SeaowCoreSeaoJvmCrypto.deriveSeaoKey(accountKey, salt)
    override fun ffiEncryptSeaoV2(
        path: String,
        accountKey: ByteArray,
        plaintext: ByteArray,
        mimeType: String
    ): FfiSeaoContainerInfo = SeaowCoreSeaoJvmCrypto.encryptSeaoV2(path, accountKey, plaintext, mimeType)
    override fun ffiInspectSeaoV2(path: String, accountKey: ByteArray): FfiSeaoContainerInfo =
        SeaowCoreSeaoJvmCrypto.inspectSeaoV2(path, accountKey)
    override fun ffiDecryptSeaoV2Range(
        path: String,
        accountKey: ByteArray,
        start: ULong,
        end: ULong
    ): FfiSeaoRangeSlice = SeaowCoreSeaoJvmCrypto.decryptSeaoV2Range(path, accountKey, start, end)
    override fun ffiParseHttpByteRange(rangeHeader: String?, totalLen: ULong): FfiHttpByteRange =
        SeaowCoreSeaoJvmCrypto.parseHttpByteRange(rangeHeader, totalLen)
    override fun ffiIsAllowedMediaUrl(url: String, kind: FfiMediaUrlKind): Boolean =
        SeaowCoreSeaoJvmCrypto.isAllowedMediaUrl(url, kind)
    override fun ffiNormalizeCoverUrl(url: String): FfiNormalizedCover =
        SeaowCoreSeaoJvmCrypto.normalizeCoverUrl(url)

    // --- Platform, Connect & Last.fm ---

    override fun ffiResolveAndroidStoragePaths(
        filesDir: String,
        cacheDir: String,
        externalFilesDir: String?
    ): FfiAndroidStorageLayout {
        val f = filesDir.trim()
        val c = cacheDir.trim()
        if (f.isEmpty() || c.isEmpty()) {
            throw FfiException.InvalidArgument("files_dir and cache_dir must not be empty")
        }
        val appRoot = File(File(f, "Seaow"), "Music")
        val cacheRoot = File(File(c, "Seaow"), "Music")
        val pictures = externalFilesDir?.trim()?.takeIf { it.isNotEmpty() }?.let { ext ->
            File(File(File(ext, "Seaow"), "Music"), "Pictures").path
        }
        return FfiAndroidStorageLayout(
            appRoot = appRoot.path,
            offlineDir = File(appRoot, "offline").path,
            logsDir = File(appRoot, "logs").path,
            uiBundlesDir = File(appRoot, "ui-bundles").path,
            updatesCacheDir = File(cacheRoot, "updates").path,
            picturesDir = pictures
        )
    }

    override fun ffiResolveChannelFolder(productOrIdentifier: String): String {
        val lower = productOrIdentifier.lowercase(Locale.ROOT)
        return when {
            lower.contains("canary") -> "Music Canary"
            lower.contains("ptb") -> "Music PTB"
            else -> "Music"
        }
    }

    override fun ffiResolveSeaowSubpath(
        baseDir: String,
        channelOrIdentifier: String,
        subpath: String?
    ): String {
        val cleanBase = baseDir.trim()
        if (cleanBase.isEmpty()) throw FfiException.InvalidArgument("base_dir must not be empty")
        var resolved = File(File(cleanBase, "Seaow"), ffiResolveChannelFolder(channelOrIdentifier))
        val sub = subpath?.trim().orEmpty()
        if (sub.isNotEmpty()) {
            if (File(sub).isAbsolute || sub.startsWith("/") || sub.startsWith("\\") || sub.contains(':')) {
                throw FfiException.InvalidArgument("subpath must be relative")
            }
            for (seg in sub.split('/', '\\')) {
                if (seg.isEmpty() || seg == ".") continue
                if (seg == "..") {
                    throw FfiException.InvalidArgument("subpath must not contain parent traversal")
                }
                resolved = File(resolved, seg)
            }
        }
        return resolved.path
    }

    override fun ffiExtractConnectPairCode(raw: String): String? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return null
        val codeIdx = trimmed.indexOf("?code=").takeIf { it >= 0 } ?: trimmed.indexOf("&code=").takeIf { it >= 0 }
        val candidate = if (codeIdx != null) {
            trimmed.substring(codeIdx + 6).substringBefore('&').substringBefore('#')
        } else {
            trimmed
        }
        val clean = candidate.filter { it in 'A'..'Z' || it in 'a'..'z' || it in '0'..'9' }.uppercase(Locale.ROOT)
        return clean.takeIf { it.length == 6 }
    }

    override fun ffiSerializeConnectSnapshotJson(snapshot: FfiConnectPlaybackSnapshot): String =
        SeaowCoreConnectJvmJson.serializeConnectSnapshot(snapshot)
    override fun ffiParseConnectSnapshotJson(rawJson: String): FfiConnectPlaybackSnapshot =
        SeaowCoreConnectJvmJson.parseConnectSnapshot(rawJson)
    override fun ffiSerializeConnectCommandJson(envelope: FfiConnectCommandEnvelope): String =
        SeaowCoreConnectJvmJson.serializeConnectCommand(envelope)
    override fun ffiParseConnectCommandJson(rawJson: String): FfiConnectCommandEnvelope =
        SeaowCoreConnectJvmJson.parseConnectCommand(rawJson)

    override fun ffiLastfmValidateParams(params: Map<String, String>) {
        if (params.isEmpty() || params.size > 20) {
            throw FfiException.InvalidArgument("invalid_lastfm_params")
        }
        val method = params["method"].orEmpty()
        if (method !in ALLOWED_LASTFM_METHODS) {
            throw FfiException.InvalidArgument("unsupported_lastfm_method")
        }
        for ((k, v) in params) {
            if (k.isEmpty() || k.length > 64 ||
                !k.all { it in 'A'..'Z' || it in 'a'..'z' || it in '0'..'9' || it == '_' } ||
                v.length > 512
            ) {
                throw FfiException.InvalidArgument("invalid_lastfm_params")
            }
        }
    }

    override fun ffiLastfmSignParams(params: Map<String, String>, apiSecret: String): String {
        val secret = apiSecret.trim()
        if (secret.isEmpty()) throw FfiException.InvalidArgument("api_secret must not be empty")
        ffiLastfmValidateParams(params)
        val sorted = TreeMap<String, String>(params)
        sorted.remove("format")
        sorted.remove("callback")
        sorted.remove("api_sig")
        val payload = buildString {
            for ((k, v) in sorted) {
                append(k)
                append(v)
            }
            append(secret)
        }
        val md5 = MessageDigest.getInstance("MD5").digest(payload.toByteArray(Charsets.UTF_8))
        return md5.joinToString("") { b -> String.format(Locale.ROOT, "%02x", b) }
    }

    override fun ffiLastfmBuildSignedForm(
        params: Map<String, String>,
        apiSecret: String
    ): Map<String, String> {
        val sig = ffiLastfmSignParams(params, apiSecret)
        val out = LinkedHashMap<String, String>(params.size + 2)
        out.putAll(params)
        out["api_sig"] = sig
        out["format"] = "json"
        ffiLastfmValidateParams(out)
        return out
    }
}
