package com.seaow.music.bridge

import com.sun.jna.Library
import com.sun.jna.Native
import com.sun.jna.Pointer
import com.sun.jna.Structure

/**
 * JNA / UniFFI (`uniffi = "0.29"`) native library adapter for `libseaowcore.so` (`package uniffi.seaowcore`).
 *
 * Binds `seaowcore` (`uniffi::setup_scaffolding!("seaowcore")`) packaged inside Android `jniLibs`
 * (`arm64-v8a`, `x86_64`) via `com.sun.jna.Native`, verifies `ffi_seaowcore_uniffi_contract_version() == 29`,
 * and forwards **100% of all `ffi*` functions** to `uniffi.seaowcore.SeaowcoreKt` via
 * [SeaowCoreUniffiMapper] — falling back to [SeaowCoreJvmFallback] exclusively when `libseaowcore`
 * or `uniffi.seaowcore.SeaowcoreKt` is not loaded in standalone host JVM unit tests.
 */
interface SeaowCoreUniffiJnaLibrary : Library {
    @Structure.FieldOrder("capacity", "len", "data")
    open class RustBuffer : Structure() {
        @JvmField var capacity: Long = 0L
        @JvmField var len: Long = 0L
        @JvmField var data: Pointer? = null

        class ByValue : RustBuffer(), Structure.ByValue
    }

    @Structure.FieldOrder("code", "errorBuf")
    open class RustCallStatus : Structure() {
        @JvmField var code: Byte = 0
        @JvmField var errorBuf: RustBuffer.ByValue = RustBuffer.ByValue()
    }

    // UniFFI 0.29 scaffolding contract check and exported C-ABI checksums from `core/src/ffi/`
    fun ffi_seaowcore_uniffi_contract_version(): Int
    fun uniffi_seaowcore_checksum_func_ffi_core_version(): Short
    fun uniffi_seaowcore_checksum_func_ffi_eq_band_frequencies(): Short
    fun uniffi_seaowcore_checksum_func_ffi_decrypt_seao_v2_range(): Short
}

object SeaowCoreFfi {
    const val LIBRARY_NAME = "seaowcore"
    const val UNIFFI_PACKAGE = "uniffi.seaowcore"
    const val UNIFFI_FACADE_CLASS = "uniffi.seaowcore.SeaowcoreKt"
    const val EXPECTED_UNIFFI_CONTRACT_VERSION = 29

    @Volatile
    private var cachedJnaLibrary: SeaowCoreUniffiJnaLibrary? = null

    /** Loads `libseaowcore.so` (or host `seaowcore`) via JNA if available on `jna.library.path`. */
    @JvmStatic
    fun loadJnaLibraryOrNull(): SeaowCoreUniffiJnaLibrary? {
        cachedJnaLibrary?.let { return it }
        return runCatching {
            Native.load(LIBRARY_NAME, SeaowCoreUniffiJnaLibrary::class.java)
        }.onSuccess { loaded ->
            cachedJnaLibrary = loaded
        }.getOrNull()
    }

    /**
     * Entry point called reflectively by [SeaowCoreBridge] so pure-Kotlin JVM tests execute without
     * requiring the Android `jna.aar` artifact on the host `kotlinc` classpath.
     *
     * Returns [UniffiJnaBindings] forwarding 100% of all `ffi*` calls to `uniffi.seaowcore.SeaowcoreKt`
     * when `libseaowcore` (`contractVersion == 29`) and `SeaowcoreKt` are both present; otherwise `null`.
     */
    @JvmStatic
    fun tryCreateNativeBindings(): SeaowCoreBindings? {
        val jna = loadJnaLibraryOrNull() ?: return null
        val contractVersion = runCatching { jna.ffi_seaowcore_uniffi_contract_version() }.getOrDefault(-1)
        if (contractVersion != EXPECTED_UNIFFI_CONTRACT_VERSION) return null
        val generatedFacade = runCatching { Class.forName(UNIFFI_FACADE_CLASS) }.getOrNull() ?: return null
        // Eagerly trigger UniffiLib API checksum validation inside runCatching so a mismatched
        // native library falls back cleanly instead of throwing ExceptionInInitializerError on UI.
        val verified = runCatching {
            val ver: String? = SeaowCoreUniffiMapper.invokeFacade(generatedFacade, "ffiCoreVersion") as? String
            ver?.isNotBlank() == true
        }.getOrDefault(false)
        if (!verified) return null
        return UniffiJnaBindings(jna, generatedFacade)
    }

    internal class UniffiJnaBindings(
        private val jna: SeaowCoreUniffiJnaLibrary,
        private val facade: Class<*>,
        private val targetPkg: String = UNIFFI_PACKAGE
    ) : SeaowCoreBindings {
        private val loader: ClassLoader? = facade.classLoader

        override val isNativeUniffiLoaded: Boolean
            get() = runCatching {
                jna.ffi_seaowcore_uniffi_contract_version() == EXPECTED_UNIFFI_CONTRACT_VERSION
            }.getOrDefault(false)

        override fun ffiCoreVersion(): String =
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiCoreVersion") as String

        // --- 1. Audio DSP (11/11 delegated to uniffi.seaowcore) ---

        override fun ffiEqBandFrequencies(): List<UInt> =
            SeaowCoreUniffiMapper.toUIntList(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiEqBandFrequencies")
            )

        override fun ffiEqMaxGainDb(): Double =
            (SeaowCoreUniffiMapper.invokeFacade(facade, "ffiEqMaxGainDb") as Number).toDouble()

        override fun ffiEqPresets(): List<FfiEqPreset> =
            (SeaowCoreUniffiMapper.invokeFacade(facade, "ffiEqPresets") as List<*>)
                .mapNotNull { it?.let(SeaowCoreUniffiMapper::fromUniffiEqPreset) }

        override fun ffiEqPresetGains(preset: FfiEqPresetId): List<Double> {
            val uPreset = SeaowCoreUniffiMapper.toUniffiEnum(loader, targetPkg, "FfiEqPresetId", preset.name)
            return SeaowCoreUniffiMapper.toDoubleList(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiEqPresetGains", uPreset)
            )
        }

        override fun ffiClampEqBands(gainsDb: List<Double>): List<FfiEqBand> =
            (SeaowCoreUniffiMapper.invokeFacade(facade, "ffiClampEqBands", gainsDb) as List<*>)
                .mapNotNull { it?.let(SeaowCoreUniffiMapper::fromUniffiEqBand) }

        override fun ffiSanitizeAudioSettings(settings: FfiAudioSettings): FfiAudioSettings {
            val uSettings = SeaowCoreUniffiMapper.toUniffiAudioSettings(loader, targetPkg, settings)
            return SeaowCoreUniffiMapper.fromUniffiAudioSettings(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiSanitizeAudioSettings", uSettings)!!
            )
        }

        override fun ffiAudioFilterChain(settings: FfiAudioSettings): String {
            val uSettings = SeaowCoreUniffiMapper.toUniffiAudioSettings(loader, targetPkg, settings)
            return SeaowCoreUniffiMapper.invokeFacade(facade, "ffiAudioFilterChain", uSettings) as String
        }

        override fun ffiStreamBitrateCeiling(quality: FfiStreamQuality): ULong? {
            val uQuality = SeaowCoreUniffiMapper.toUniffiEnum(loader, targetPkg, "FfiStreamQuality", quality.name)
            return SeaowCoreUniffiMapper.toOptionalULong(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiStreamBitrateCeiling", uQuality)
            )
        }

        override fun ffiCalculateLoudnessGain(
            integratedLufs: Double?,
            truePeakDb: Double?,
            bandsDb: List<Double>,
            normalize: Boolean
        ): FfiLoudnessGain = SeaowCoreUniffiMapper.fromUniffiLoudnessGain(
            SeaowCoreUniffiMapper.invokeFacade(
                facade,
                "ffiCalculateLoudnessGain",
                integratedLufs,
                truePeakDb,
                bandsDb,
                normalize
            )!!
        )

        override fun ffiEqualPowerCrossfade(elapsedSeconds: Double, durationSeconds: UInt): FfiCrossfadePoint =
            SeaowCoreUniffiMapper.fromUniffiCrossfadePoint(
                SeaowCoreUniffiMapper.invokeFacade(
                    facade,
                    "ffiEqualPowerCrossfade",
                    elapsedSeconds,
                    durationSeconds
                )!!
            )

        override fun ffiEqualPowerCrossfadeCurve(durationSeconds: UInt, steps: UInt): List<FfiCrossfadePoint> =
            (SeaowCoreUniffiMapper.invokeFacade(
                facade,
                "ffiEqualPowerCrossfadeCurve",
                durationSeconds,
                steps
            ) as List<*>).mapNotNull { it?.let(SeaowCoreUniffiMapper::fromUniffiCrossfadePoint) }

        // --- 2. Catalog & InnerTube JSON Parsers (8/8 delegated to uniffi.seaowcore) ---

        override fun ffiParseHomeJson(rawJson: String): List<FfiHomeShelf> =
            (SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseHomeJson", rawJson) as List<*>)
                .mapNotNull { it?.let(SeaowCoreUniffiMapper::fromUniffiHomeShelf) }

        override fun ffiParseExploreJson(rawJson: String): FfiCollection =
            SeaowCoreUniffiMapper.fromUniffiCollection(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseExploreJson", rawJson)!!
            )

        override fun ffiParsePlaylistJson(rawJson: String): FfiCollection =
            SeaowCoreUniffiMapper.fromUniffiCollection(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParsePlaylistJson", rawJson)!!
            )

        override fun ffiParseAlbumJson(rawJson: String): FfiCollection =
            SeaowCoreUniffiMapper.fromUniffiCollection(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseAlbumJson", rawJson)!!
            )

        override fun ffiParseArtistJson(rawJson: String): FfiCollection =
            SeaowCoreUniffiMapper.fromUniffiCollection(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseArtistJson", rawJson)!!
            )

        override fun ffiParseSearchJson(rawJson: String): FfiSearchResults =
            SeaowCoreUniffiMapper.fromUniffiSearchResults(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseSearchJson", rawJson)!!
            )

        override fun ffiParseSuggestionsJson(rawJson: String): List<String> =
            SeaowCoreUniffiMapper.toStringList(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseSuggestionsJson", rawJson)
            )

        override fun ffiParseLyricsJson(rawJson: String): FfiLyrics =
            SeaowCoreUniffiMapper.fromUniffiLyrics(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseLyricsJson", rawJson)!!
            )

        // --- 3. Offline .seao v2 AEAD Cryptography & HTTP Range Slicing (8/8 delegated) ---

        override fun ffiDeriveAccountMasterKey(accountId: String, deviceSecret: ByteArray): ByteArray =
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiDeriveAccountMasterKey", accountId, deviceSecret) as ByteArray

        override fun ffiDeriveSeaoKey(accountKey: ByteArray, salt: ByteArray): FfiSeaoDerivedKeys =
            SeaowCoreUniffiMapper.fromUniffiSeaoDerivedKeys(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiDeriveSeaoKey", accountKey, salt)!!
            )

        override fun ffiEncryptSeaoV2(
            path: String,
            accountKey: ByteArray,
            plaintext: ByteArray,
            mimeType: String
        ): FfiSeaoContainerInfo = SeaowCoreUniffiMapper.fromUniffiSeaoContainerInfo(
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiEncryptSeaoV2", path, accountKey, plaintext, mimeType)!!
        )

        override fun ffiInspectSeaoV2(path: String, accountKey: ByteArray): FfiSeaoContainerInfo =
            SeaowCoreUniffiMapper.fromUniffiSeaoContainerInfo(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiInspectSeaoV2", path, accountKey)!!
            )

        override fun ffiDecryptSeaoV2Range(
            path: String,
            accountKey: ByteArray,
            start: ULong,
            end: ULong
        ): FfiSeaoRangeSlice = SeaowCoreUniffiMapper.fromUniffiSeaoRangeSlice(
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiDecryptSeaoV2Range", path, accountKey, start, end)!!
        )

        override fun ffiParseHttpByteRange(rangeHeader: String?, totalLen: ULong): FfiHttpByteRange =
            SeaowCoreUniffiMapper.fromUniffiHttpByteRange(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseHttpByteRange", rangeHeader, totalLen)!!
            )

        override fun ffiIsAllowedMediaUrl(url: String, kind: FfiMediaUrlKind): Boolean {
            val uKind = SeaowCoreUniffiMapper.toUniffiEnum(loader, targetPkg, "FfiMediaUrlKind", kind.name)
            return SeaowCoreUniffiMapper.invokeFacade(facade, "ffiIsAllowedMediaUrl", url, uKind) as Boolean
        }

        override fun ffiNormalizeCoverUrl(url: String): FfiNormalizedCover =
            SeaowCoreUniffiMapper.fromUniffiNormalizedCover(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiNormalizeCoverUrl", url)!!
            )

        // --- 4. Platform Paths, Seaow Connect & Last.fm (11/11 delegated) ---

        override fun ffiResolveAndroidStoragePaths(
            filesDir: String,
            cacheDir: String,
            externalFilesDir: String?
        ): FfiAndroidStorageLayout = SeaowCoreUniffiMapper.fromUniffiAndroidStorageLayout(
            SeaowCoreUniffiMapper.invokeFacade(
                facade,
                "ffiResolveAndroidStoragePaths",
                filesDir,
                cacheDir,
                externalFilesDir
            )!!
        )

        override fun ffiResolveChannelFolder(productOrIdentifier: String): String =
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiResolveChannelFolder", productOrIdentifier) as String

        override fun ffiResolveSeaowSubpath(
            baseDir: String,
            channelOrIdentifier: String,
            subpath: String?
        ): String = SeaowCoreUniffiMapper.invokeFacade(
            facade,
            "ffiResolveSeaowSubpath",
            baseDir,
            channelOrIdentifier,
            subpath
        ) as String

        override fun ffiExtractConnectPairCode(raw: String): String? =
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiExtractConnectPairCode", raw) as? String

        override fun ffiSerializeConnectSnapshotJson(snapshot: FfiConnectPlaybackSnapshot): String {
            val uSnap = SeaowCoreUniffiMapper.toUniffiConnectSnapshot(loader, targetPkg, snapshot)
            return SeaowCoreUniffiMapper.invokeFacade(facade, "ffiSerializeConnectSnapshotJson", uSnap) as String
        }

        override fun ffiParseConnectSnapshotJson(rawJson: String): FfiConnectPlaybackSnapshot =
            SeaowCoreUniffiMapper.fromUniffiConnectSnapshot(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseConnectSnapshotJson", rawJson)!!
            )

        override fun ffiSerializeConnectCommandJson(envelope: FfiConnectCommandEnvelope): String {
            val uCmd = SeaowCoreUniffiMapper.toUniffiConnectCommand(loader, targetPkg, envelope)
            return SeaowCoreUniffiMapper.invokeFacade(facade, "ffiSerializeConnectCommandJson", uCmd) as String
        }

        override fun ffiParseConnectCommandJson(rawJson: String): FfiConnectCommandEnvelope =
            SeaowCoreUniffiMapper.fromUniffiConnectCommand(
                SeaowCoreUniffiMapper.invokeFacade(facade, "ffiParseConnectCommandJson", rawJson)!!
            )

        override fun ffiLastfmValidateParams(params: Map<String, String>) {
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiLastfmValidateParams", params)
        }

        override fun ffiLastfmSignParams(params: Map<String, String>, apiSecret: String): String =
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiLastfmSignParams", params, apiSecret) as String

        override fun ffiLastfmBuildSignedForm(
            params: Map<String, String>,
            apiSecret: String
        ): Map<String, String> = SeaowCoreUniffiMapper.toStringMap(
            SeaowCoreUniffiMapper.invokeFacade(facade, "ffiLastfmBuildSignedForm", params, apiSecret)
        )
    }
}
