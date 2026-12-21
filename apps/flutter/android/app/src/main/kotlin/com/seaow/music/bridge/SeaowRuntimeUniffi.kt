package com.seaow.music.bridge

import android.content.Context
import android.util.Log
import com.seaow.music.AndroidStoragePaths
import java.io.File
import uniffi.seaowcore.FfiAuthSnapshot as UniffiAuthSnapshot
import uniffi.seaowcore.FfiCoreException as UniffiCoreException
import uniffi.seaowcore.FfiLyricsResult as UniffiLyricsResult
import uniffi.seaowcore.FfiOfflineCoverBytes as UniffiOfflineCoverBytes
import uniffi.seaowcore.FfiResolvedStream as UniffiResolvedStream
import uniffi.seaowcore.FfiResolvedVideoStream as UniffiResolvedVideoStream
import uniffi.seaowcore.FfiSeaowRuntime
import uniffi.seaowcore.FfiSignOutResult as UniffiSignOutResult
import uniffi.seaowcore.FfiStreamQuality as UniffiStreamQuality
import uniffi.seaowcore.FfiSubscriptionPlan as UniffiSubscriptionPlan

/**
 * Direct UniFFI adapter wrapping `uniffi.seaowcore.FfiSeaowRuntime` (`libseaowcore.so`) for
 * Pure Native Android, plus the process-wide [SeaowRuntimeHost] singleton shared between
 * `SeaowMediaService`, `SeaowAppViewModel`, and `SeaoCoverFetcher`.
 *
 * Automatically preserves and migrates existing v1.0.x `<filesDir>/Seaow/Music/{identity.json,master.key}`
 * credentials when opening the persistent Rust `SeaowRuntime`.
 */
class UniffiSeaowRuntimeGateway(
    private val nativeRuntime: FfiSeaowRuntime
) : SeaowRuntimeGateway {

    override val isLiveNativeRuntime: Boolean = true

    override fun authSnapshot(): RuntimeAuthSnapshot =
        mapAuth(nativeRuntime.authSnapshot())

    override fun verifyAndCommitCookies(
        cookieHeader: String,
        authuser: String?,
        pageId: String?,
        cookieScopeVersion: Int
    ): RuntimeAuthSnapshot = wrap {
        mapAuth(
            nativeRuntime.verifyAndCommitCookies(
                cookieHeader = cookieHeader,
                authuser = authuser,
                pageId = pageId,
                cookieScopeVersion = cookieScopeVersion.coerceAtLeast(0).toUInt()
            )
        )
    }

    override fun refreshSession(): RuntimeAuthSnapshot = wrap {
        mapAuth(nativeRuntime.refreshSession())
    }

    override fun signOut(): RuntimeSignOutResult = wrap {
        mapSignOut(nativeRuntime.signOut())
    }

    override fun offlineVaultKey(): ByteArray? =
        runCatching { nativeRuntime.offlineVaultKey() }.getOrNull()

    override fun homeJson(lang: String): String = wrap { nativeRuntime.homeJson(lang) }
    override fun browseJson(section: String, lang: String): String = wrap { nativeRuntime.browseJson(section, lang) }
    override fun pageJson(kind: String, id: String, lang: String): String = wrap { nativeRuntime.pageJson(kind, id, lang) }
    override fun continuePageJson(token: String, lang: String): String = wrap { nativeRuntime.continuePageJson(token, lang) }
    override fun libraryJson(lang: String): String = wrap { nativeRuntime.libraryJson(lang) }
    override fun historyJson(lang: String): String = wrap { nativeRuntime.historyJson(lang) }
    override fun playlistTracksJson(id: String, lang: String): String = wrap { nativeRuntime.playlistTracksJson(id, lang) }
    override fun searchJson(query: String, lang: String): String = wrap { nativeRuntime.searchJson(query, lang) }
    override fun suggest(query: String, lang: String): List<String> = wrap { nativeRuntime.suggest(query, lang) }

    override fun lyrics(
        id: String,
        lang: String,
        title: String?,
        artist: String?,
        album: String?,
        durationSecs: Int?
    ): FfiLyrics = wrap {
        mapLyrics(
            nativeRuntime.lyrics(
                id = id,
                lang = lang,
                title = title,
                artist = artist,
                album = album,
                durationSecs = durationSecs?.takeIf { it > 0 }?.toUInt()
            )
        )
    }

    override fun setLike(videoId: String, status: String, lang: String) = wrap {
        nativeRuntime.setLike(videoId, status, lang)
    }

    override fun saveToLibrary(playlistId: String, save: Boolean, lang: String) = wrap {
        nativeRuntime.saveToLibrary(playlistId, save, lang)
    }

    override fun toggleSubscribe(channelId: String, subscribe: Boolean, lang: String) = wrap {
        nativeRuntime.toggleSubscribe(channelId, subscribe, lang)
    }

    override fun playlistCreate(
        title: String,
        description: String?,
        privacy: String,
        lang: String
    ): String = wrap { nativeRuntime.playlistCreate(title, description, privacy, lang) }

    override fun playlistDelete(playlistId: String, lang: String) = wrap {
        nativeRuntime.playlistDelete(playlistId, lang)
    }

    override fun playlistsForJson(videoId: String, lang: String): String = wrap {
        nativeRuntime.playlistsForJson(videoId, lang)
    }

    override fun playlistEdit(
        playlistId: String,
        videoId: String,
        add: Boolean,
        allowDuplicate: Boolean,
        setVideoId: String?,
        lang: String
    ) = wrap {
        nativeRuntime.playlistEdit(playlistId, videoId, add, allowDuplicate, setVideoId, lang)
    }

    override fun playlistUpdate(
        playlistId: String,
        title: String?,
        description: String?,
        lang: String
    ) = wrap {
        nativeRuntime.playlistUpdate(playlistId, title, description, lang)
    }

    override fun warmResolver() = wrap { nativeRuntime.warmResolver() }

    override fun resolveAudioStream(id: String, quality: FfiStreamQuality): RuntimeResolvedStream = wrap {
        mapResolvedStream(nativeRuntime.resolveAudioStream(id, toUniffiQuality(quality)))
    }

    override fun videoClipId(id: String): String? = wrap {
        nativeRuntime.videoClipId(id)
    }

    override fun hasVideoClip(id: String): Boolean = wrap {
        nativeRuntime.hasVideoClip(id)
    }

    override fun resolveVideoStream(id: String, maxHeight: Long?): RuntimeResolvedVideoStream = wrap {
        mapResolvedVideo(nativeRuntime.resolveVideoStream(id, maxHeight?.takeIf { it > 0L }?.toULong()))
    }

    override fun notePlaybackFailure(id: String) {
        runCatching { nativeRuntime.notePlaybackFailure(id) }
    }

    override fun registerPlayback(pingUrl: String) = wrap { nativeRuntime.registerPlayback(pingUrl) }
    override fun offlineSnapshotJson(): String = wrap { nativeRuntime.offlineSnapshotJson() }

    override fun downloadTrackJson(trackJson: String, quality: FfiStreamQuality): String = wrap {
        nativeRuntime.downloadTrackJson(trackJson, toUniffiQuality(quality))
    }

    override fun downloadCollectionJson(
        kind: String,
        id: String,
        lang: String,
        quality: FfiStreamQuality
    ): String = wrap {
        nativeRuntime.downloadCollectionJson(kind, id, lang, toUniffiQuality(quality))
    }

    override fun removeOfflineTrack(id: String) {
        runCatching { nativeRuntime.removeOfflineTrack(id) }
    }

    override fun removeOfflineCollection(id: String) {
        runCatching { nativeRuntime.removeOfflineCollection(id) }
    }

    override fun readOfflineCover(coverUrl: String): RuntimeOfflineCoverBytes = wrap {
        mapOfflineCover(nativeRuntime.readOfflineCover(coverUrl))
    }

    override fun purgeOffline() {
        runCatching { nativeRuntime.purgeOffline() }
    }

    override fun connectPairCreateJson(deviceId: String, deviceName: String, kind: String): String = wrap {
        nativeRuntime.connectPairCreateJson(deviceId, deviceName, kind)
    }

    override fun connectPairClaimJson(
        code: String,
        deviceId: String,
        deviceName: String,
        kind: String
    ): String = wrap {
        nativeRuntime.connectPairClaimJson(code, deviceId, deviceName, kind)
    }

    override fun connectDevicesJson(credsJson: String): String = wrap {
        nativeRuntime.connectDevicesJson(credsJson)
    }

    override fun connectUnlinkDeviceJson(credsJson: String, targetDeviceId: String): String = wrap {
        nativeRuntime.connectUnlinkDeviceJson(credsJson, targetDeviceId)
    }

    override fun connectWsStart(credsJson: String) = wrap { nativeRuntime.connectWsStart(credsJson) }
    override fun connectWsSend(messageJson: String) = wrap { nativeRuntime.connectWsSend(messageJson) }
    override fun connectWsPollEvents(): List<String> = runCatching { nativeRuntime.connectWsPollEvents() }.getOrDefault(emptyList())
    override fun connectWsStop() { runCatching { nativeRuntime.connectWsStop() } }

    override fun generateTogetherShortCode(): String = wrap {
        nativeRuntime.generateTogetherShortCode()
    }

    override fun deriveTogetherRoom(rawCode: String): RuntimeTogetherDerivedRoom? = runCatching {
        val derived = nativeRuntime.deriveTogetherShortCode(rawCode)
        RuntimeTogetherDerivedRoom(
            canonicalCode = derived.canonicalCode,
            relayServer = derived.relayServer,
            roomId = derived.roomId,
            roomKeyBase64Url = derived.roomKeyBase64url
        )
    }.getOrNull()

    override fun deriveTogetherShortCode(rawCode: String): Pair<String, String>? =
        deriveTogetherRoom(rawCode)?.let { it.roomId to it.roomKeyBase64Url }

    override fun togetherWsStart(roomSessionJson: String) = wrap { nativeRuntime.togetherWsStart(roomSessionJson) }
    override fun togetherWsSend(payloadJson: String) = wrap { nativeRuntime.togetherWsSend(payloadJson) }
    override fun togetherWsPollEvents(): List<String> = runCatching { nativeRuntime.togetherWsPollEvents() }.getOrDefault(emptyList())
    override fun togetherWsStop() { runCatching { nativeRuntime.togetherWsStop() } }

    override fun lastfmLogin(username: String, password: String): String = wrap {
        nativeRuntime.lastfmLogin(username, password)
    }

    override fun lastfmLogout() = wrap {
        nativeRuntime.lastfmLogout()
    }

    override fun lastfmStatusJson(): String = wrap {
        nativeRuntime.lastfmStatusJson()
    }

    override fun lastfmUpdateNowPlaying(credsJson: String, trackJson: String) = wrap {
        nativeRuntime.lastfmUpdateNowPlaying(credsJson, trackJson)
    }

    override fun lastfmScrobble(credsJson: String, trackJson: String, timestampSecs: Long) = wrap {
        nativeRuntime.lastfmScrobble(credsJson, trackJson, timestampSecs.coerceAtLeast(0L).toULong())
    }

    override fun tasteRecordSignal(signalJson: String) = wrap { nativeRuntime.tasteRecordSignal(signalJson) }

    override fun tasteRankQueueJson(
        candidatesJson: String,
        currentTrackId: String?,
        recentIds: List<String>,
        hourOfDay: Int
    ): String = wrap {
        nativeRuntime.tasteRankQueueJson(
            candidatesJson = candidatesJson,
            currentTrackId = currentTrackId,
            recentIds = recentIds,
            hourOfDay = (((hourOfDay % 24) + 24) % 24).toUByte()
        )
    }

    override fun tasteRerankSearchJson(searchJson: String, hourOfDay: Int): String = wrap {
        nativeRuntime.tasteRerankSearchJson(
            searchJson = searchJson,
            hourOfDay = (((hourOfDay % 24) + 24) % 24).toUByte()
        )
    }

    override fun tasteForYouNowJson(limit: Int, hourOfDay: Int): String = wrap {
        nativeRuntime.tasteForYouNowJson(
            limit = limit.coerceAtLeast(0).toUInt(),
            hourOfDay = (((hourOfDay % 24) + 24) % 24).toUByte()
        )
    }

    override fun tasteReset() = wrap { nativeRuntime.tasteReset() }

    override fun close() {
        runCatching { nativeRuntime.close() }
    }

    private inline fun <T> wrap(block: () -> T): T = try {
        block()
    } catch (err: UniffiCoreException) {
        throw mapCoreException(err)
    }

    private fun mapCoreException(err: UniffiCoreException): SeaowRuntimeException = when (err) {
        is UniffiCoreException.SignInRequired -> SeaowRuntimeException(RuntimeErrorKind.SIGN_IN_REQUIRED, err.reason, err)
        is UniffiCoreException.PremiumRequired -> SeaowRuntimeException(RuntimeErrorKind.PREMIUM_REQUIRED, err.reason, err)
        is UniffiCoreException.AuthRejected -> SeaowRuntimeException(RuntimeErrorKind.AUTH_REJECTED, err.reason, err)
        is UniffiCoreException.InvalidArgument -> SeaowRuntimeException(RuntimeErrorKind.INVALID_ARGUMENT, err.reason, err)
        is UniffiCoreException.InvalidJson -> SeaowRuntimeException(RuntimeErrorKind.INVALID_JSON, err.reason, err)
        is UniffiCoreException.Network -> SeaowRuntimeException(RuntimeErrorKind.NETWORK, err.reason, err)
        is UniffiCoreException.Crypto -> SeaowRuntimeException(RuntimeErrorKind.CRYPTO, err.reason, err)
        is UniffiCoreException.Runtime -> SeaowRuntimeException(RuntimeErrorKind.RUNTIME, err.reason, err)
    }

    private fun toUniffiQuality(q: FfiStreamQuality): UniffiStreamQuality = when (q) {
        FfiStreamQuality.LOW -> UniffiStreamQuality.LOW
        FfiStreamQuality.NORMAL -> UniffiStreamQuality.NORMAL
        FfiStreamQuality.HIGH -> UniffiStreamQuality.HIGH
    }

    private fun mapAuth(a: UniffiAuthSnapshot): RuntimeAuthSnapshot = RuntimeAuthSnapshot(
        signedIn = a.signedIn,
        accountId = a.accountId,
        fullName = a.fullName,
        handle = a.handle,
        avatarUrl = a.avatarUrl,
        channelId = a.channelId,
        plan = when (a.plan) {
            UniffiSubscriptionPlan.PREMIUM -> RuntimeSubscriptionPlan.PREMIUM
            UniffiSubscriptionPlan.FREE -> RuntimeSubscriptionPlan.FREE
            UniffiSubscriptionPlan.UNKNOWN -> RuntimeSubscriptionPlan.UNKNOWN
        },
        authuser = a.authuser,
        pageId = a.pageId,
        sessionEpoch = a.sessionEpoch.toLong()
    )

    private fun mapSignOut(s: UniffiSignOutResult): RuntimeSignOutResult = RuntimeSignOutResult(
        previousAccountId = s.previousAccountId,
        sessionEpoch = s.sessionEpoch.toLong(),
        purgeOfflineVault = s.purgeOfflineVault,
        haltPlayback = s.haltPlayback
    )

    private fun mapLyrics(l: UniffiLyricsResult): FfiLyrics = FfiLyrics(
        lines = l.lines.map { FfiLyricsLine(text = it.text, startMs = it.startMs) },
        synced = l.synced,
        source = l.source
    )

    private fun mapResolvedStream(r: UniffiResolvedStream): RuntimeResolvedStream = RuntimeResolvedStream(
        trackId = r.trackId,
        isOffline = r.isOffline,
        offlineSeaoPath = r.offlineSeaoPath,
        mimeType = r.mimeType,
        totalBytes = r.totalBytes?.toLong(),
        chunkSize = r.chunkSize?.toInt(),
        url = r.url,
        userAgent = r.userAgent,
        expiresAt = r.expiresAt?.toLong(),
        pingUrl = r.pingUrl
    )

    private fun mapResolvedVideo(v: UniffiResolvedVideoStream): RuntimeResolvedVideoStream = RuntimeResolvedVideoStream(
        videoUrl = v.videoUrl,
        audioUrl = v.audioUrl,
        userAgent = v.userAgent,
        pingUrl = v.pingUrl
    )

    private fun mapOfflineCover(c: UniffiOfflineCoverBytes): RuntimeOfflineCoverBytes = RuntimeOfflineCoverBytes(
        bytes = c.bytes,
        mimeType = c.mimeType
    )
}

/**
 * Process-scoped owner of the native Rust [FfiSeaowRuntime] rooted at `<filesDir>/Seaow/Music`.
 */
object SeaowRuntimeHost {
    private const val TAG = "SeaowRuntimeHost"

    @Volatile
    private var instance: SeaowRuntimeGateway? = null

    fun getOrNull(): SeaowRuntimeGateway? = instance

    fun getOrOpen(context: Context): SeaowRuntimeGateway = instance ?: synchronized(this) {
        instance ?: openRuntime(context.applicationContext).also { instance = it }
    }

    fun ensureLocalRootReady(context: Context): File {
        val appContext = context.applicationContext
        val localDir = AndroidStoragePaths.appRoot(appContext.filesDir)
        localDir.mkdirs()
        migrateLegacyV1FilesIfPresent(appContext.filesDir, localDir)
        return localDir
    }

    private fun openRuntime(appContext: Context): SeaowRuntimeGateway {
        val localDir = ensureLocalRootReady(appContext)
        val runtime = FfiSeaowRuntime.open(
            localDir = localDir.absolutePath,
            configDir = localDir.absolutePath
        )
        return UniffiSeaowRuntimeGateway(runtime)
    }

    /**
     * Migrates any legacy v1.0.x `identity.json` / `master.key` / `cookies.enc` placed directly
     * inside `<filesDir>` into `<filesDir>/Seaow/Music/` before `AuthStore::open` runs.
     */
    private fun migrateLegacyV1FilesIfPresent(filesDir: File, canonicalDir: File) {
        val legacyNames = listOf("identity.json", "master.key", "cookies.enc")
        for (name in legacyNames) {
            val dest = File(canonicalDir, name)
            if (dest.isFile) continue
            val src = File(filesDir, name)
            if (src.isFile) {
                runCatching {
                    src.copyTo(dest, overwrite = false)
                    dest.setReadable(false, false)
                    dest.setReadable(true, true)
                    dest.setWritable(false, false)
                    dest.setWritable(true, true)
                }.onFailure { err ->
                    Log.w(TAG, "Legacy migration skipped for $name: ${err.message}")
                }
            }
        }
    }
}
