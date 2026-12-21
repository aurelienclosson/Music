package com.seaow.music.bridge

/**
 * Pure-Kotlin gateway interface exposing all stateful `FfiSeaowRuntime` operations from
 * `core/src/ffi/{runtime,runtime_social,runtime_taste}.rs` (Auth, YouTube Music Catalog &
 * Mutations, Lyrics/LRCLIB, Pure-Rust Resolver, Authoritative Video Clips, Offline Storage,
 * Connect/Together WebSockets, Last.fm Session Auth, and `TasteEngine`).
 *
 * Kept free of generated `uniffi.seaowcore.*` types so standalone JVM tests (`run_native_tests.sh`)
 * can mock or test business logic cleanly while Android production builds bind directly to
 * `uniffi.seaowcore.FfiSeaowRuntime` via [UniffiSeaowRuntimeGateway].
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

    // --- Playback, Authoritative Video Clips & Offline Storage ---
    fun warmResolver()
    fun resolveAudioStream(id: String, quality: FfiStreamQuality = FfiStreamQuality.HIGH): RuntimeResolvedStream
    fun videoClipId(id: String): String? = null
    fun hasVideoClip(id: String): Boolean = false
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
    fun generateTogetherShortCode(): String = ""
    fun deriveTogetherRoom(rawCode: String): RuntimeTogetherDerivedRoom? = null
    fun deriveTogetherShortCode(rawCode: String): Pair<String, String>? =
        deriveTogetherRoom(rawCode)?.let { it.roomId to it.roomKeyBase64Url }
    fun togetherWsStart(roomSessionJson: String)
    fun togetherWsSend(payloadJson: String)
    fun togetherWsPollEvents(): List<String>
    fun togetherWsStop()
    fun lastfmLogin(username: String, password: String): String = ""
    fun lastfmLogout() {}
    fun lastfmStatusJson(): String = """{"connected":false,"username":null,"configured":false,"pendingScrobbles":0}"""
    fun lastfmUpdateNowPlaying(credsJson: String = "", trackJson: String)
    fun lastfmScrobble(credsJson: String = "", trackJson: String, timestampSecs: Long)

    // --- TasteEngine ---
    fun tasteRecordSignal(signalJson: String)
    fun tasteRankQueueJson(
        candidatesJson: String,
        currentTrackId: String?,
        recentIds: List<String>,
        hourOfDay: Int
    ): String
    fun tasteRerankSearchJson(searchJson: String, hourOfDay: Int): String
    fun tasteForYouNowJson(limit: Int, hourOfDay: Int): String
    fun tasteReset()

    override fun close() {}
}
