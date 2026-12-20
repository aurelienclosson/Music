package com.seaow.music.bridge

/**
 * Pure-Kotlin gateway interface exposing all 54 stateful `FfiSeaowRuntime` operations from
 * `core/src/ffi/{runtime,runtime_taste}.rs` (Auth, YouTube Music Catalog & Mutations, Lyrics/LRCLIB,
 * Pure-Rust Resolver, Offline `.seao` v2, Connect/Together WebSockets, Last.fm, and `TasteEngine`).
 *
 * Kept free of generated `uniffi.seaowcore.*` types so standalone JVM tests (`run_native_tests.sh`)
 * can mock or test business logic cleanly while Android production builds bind directly to
 * `uniffi.seaowcore.FfiSeaowRuntime` via [SeaowRuntimeUniffi].
 */
interface SeaowRuntimeGateway : AutoCloseable {
    val isLiveNativeRuntime: Boolean

    // --- Authentication ---
    fun authSnapshot(): RuntimeAuthSnapshot
    fun verifyAndCommitCookies(
        cookieHeader: String,
        authuser: String? = null,
        pageId: String? = null,
        cookieScopeVersion: Int = 2
    ): RuntimeAuthSnapshot
    fun refreshSession(): RuntimeAuthSnapshot
    fun signOut(): RuntimeSignOutResult
    fun offlineVaultKey(): ByteArray?

    // --- Catalog & Mutations ---
    fun homeJson(lang: String = "fr"): String
    fun browseJson(section: String, lang: String = "fr"): String
    fun pageJson(kind: String, id: String, lang: String = "fr"): String
    fun continuePageJson(token: String, lang: String = "fr"): String
    fun libraryJson(lang: String = "fr"): String
    fun historyJson(lang: String = "fr"): String
    fun playlistTracksJson(id: String, lang: String = "fr"): String
    fun searchJson(query: String, lang: String = "fr"): String
    fun suggest(query: String, lang: String = "fr"): List<String>
    fun lyrics(
        id: String,
        lang: String = "fr",
        title: String? = null,
        artist: String? = null,
        album: String? = null,
        durationSecs: Int? = null
    ): FfiLyrics
    fun setLike(videoId: String, status: String, lang: String = "fr")
    fun saveToLibrary(playlistId: String, save: Boolean, lang: String = "fr")
    fun toggleSubscribe(channelId: String, subscribe: Boolean, lang: String = "fr")
    fun playlistCreate(title: String, description: String? = null, privacy: String = "PRIVATE", lang: String = "fr"): String
    fun playlistDelete(playlistId: String, lang: String = "fr")
    fun playlistsForJson(videoId: String, lang: String = "fr"): String
    fun playlistEdit(
        playlistId: String,
        videoId: String,
        add: Boolean,
        allowDuplicate: Boolean = false,
        setVideoId: String? = null,
        lang: String = "fr"
    )
    fun playlistUpdate(playlistId: String, title: String? = null, description: String? = null, lang: String = "fr")

    // --- Playback & Offline `.seao` v2 ---
    fun warmResolver()
    fun resolveAudioStream(id: String, quality: FfiStreamQuality = FfiStreamQuality.HIGH): RuntimeResolvedStream
    fun resolveVideoStream(id: String, maxHeight: Long? = 720L): RuntimeResolvedVideoStream
    fun notePlaybackFailure(id: String)
    fun registerPlayback(pingUrl: String)
    fun offlineSnapshotJson(): String
    fun downloadTrackJson(trackJson: String, quality: FfiStreamQuality = FfiStreamQuality.HIGH): String
    fun downloadCollectionJson(kind: String, id: String, lang: String = "fr", quality: FfiStreamQuality = FfiStreamQuality.HIGH): String
    fun removeOfflineTrack(id: String)
    fun removeOfflineCollection(id: String)
    fun readOfflineCover(coverUrl: String): RuntimeOfflineCoverBytes
    fun purgeOffline()

    // --- Seaow Connect / Listen Together / Last.fm ---
    fun connectPairCreateJson(deviceId: String, deviceName: String, kind: String = "android"): String
    fun connectPairClaimJson(code: String, deviceId: String, deviceName: String, kind: String = "android"): String
    fun connectDevicesJson(credsJson: String): String
    fun connectUnlinkDeviceJson(credsJson: String, targetDeviceId: String): String
    fun connectWsStart(credsJson: String)
    fun connectWsSend(messageJson: String)
    fun connectWsPollEvents(): List<String>
    fun connectWsStop()
    fun togetherWsStart(roomSessionJson: String)
    fun togetherWsSend(payloadJson: String)
    fun togetherWsPollEvents(): List<String>
    fun togetherWsStop()
    fun deriveTogetherShortCode(rawCode: String): Pair<String, String>? = null
    fun lastfmUpdateNowPlaying(credsJson: String, trackJson: String)
    fun lastfmScrobble(credsJson: String, trackJson: String, timestampSecs: Long)

    // --- TasteEngine (`Smart Flow`) ---
    fun tasteRecordSignal(signalJson: String)
    fun tasteRankQueueJson(
        candidatesJson: String,
        currentTrackId: String?,
        recentIds: List<String>,
        hourOfDay: Int,
        carMode: Boolean
    ): String
    fun tasteRerankSearchJson(searchJson: String, hourOfDay: Int, carMode: Boolean): String
    fun tasteForYouNowJson(limit: Int, hourOfDay: Int, carMode: Boolean): String
    fun tasteReset()

    override fun close() {}
}
