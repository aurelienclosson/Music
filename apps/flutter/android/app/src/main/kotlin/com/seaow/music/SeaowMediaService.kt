package com.seaow.music

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.KeyEvent
import androidx.core.app.ServiceCompat
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.bridge.SeaowRuntimeHost
import com.seaow.music.bridge.SeaowRuntimeJson
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.SeaowExoPlayerEngine
import com.seaow.music.media.SeaowNativePlayerController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Foreground Media3 [MediaLibraryService] owning Seaow Music's [SeaowExoPlayerEngine],
 * [MediaLibrarySession], notification (`R.drawable.ic_stat_seaow`), lockscreen controls,
 * Bluetooth AVRCP, and Android Auto browse tree across Activity lifecycles.
 *
 * Critical AudioFocus invariant:
 * - `SeaowExoPlayerEngine`'s `ExoPlayer` (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`)
 *   is the single clean AudioFocus owner in the entire process. Never request a second AudioFocus!
 */
@UnstableApi
class SeaowMediaService : MediaLibraryService() {

    companion object {
        const val ACTION_MEDIA_BUTTON = "com.seaow.music.action.MEDIA_BUTTON"
        const val EXTRA_STARTED_FOREGROUND = "started_foreground"
        private const val TAG = "SeaowMediaService"

        @Volatile
        private var sharedController: SeaowNativePlayerController? = null

        @Volatile
        private var sharedEngine: SeaowExoPlayerEngine? = null

        @Volatile
        private var activeService: SeaowMediaService? = null

        fun controller(): SeaowNativePlayerController =
            sharedController ?: synchronized(this) {
                sharedController ?: SeaowNativePlayerController().also { sharedController = it }
            }

        fun ensureEngine(context: Context): SeaowExoPlayerEngine =
            sharedEngine ?: synchronized(this) {
                sharedEngine ?: SeaowExoPlayerEngine(
                    context = context.applicationContext,
                    runtimeProvider = { runCatching { SeaowRuntimeHost.getOrOpen(context.applicationContext) }.getOrNull() },
                    controller = controller()
                ).also { engine ->
                    engine.initialize()
                    sharedEngine = engine
                }
            }

        fun hasResumableMediaSession(context: Context): Boolean {
            val snap = sharedController?.snapshot ?: return false
            return snap.currentTrack != null || activeService != null
        }

        fun startServiceIfNeeded(context: Context) {
            if (activeService != null) return
            runCatching {
                context.applicationContext.startService(Intent(context.applicationContext, SeaowMediaService::class.java))
            }
        }
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var mediaLibrarySession: MediaLibrarySession? = null
    private lateinit var engine: SeaowExoPlayerEngine
    private lateinit var locks: SeaowMediaLocks
    @Volatile private var destroyed = false
    @Volatile private var taskRemoved = false

    override fun onCreate() {
        super.onCreate()
        activeService = this
        engine = ensureEngine(applicationContext)
        val player = engine.initialize()

        locks = SeaowMediaLocks(
            context = this,
            mainHandler = mainHandler,
            isServiceDestroyed = { destroyed },
            isPlaybackBusy = { engine.controller.snapshot.playing || engine.controller.snapshot.buffering },
            isPlayingNow = { engine.controller.snapshot.playing },
            onBecomingNoisy = { engine.controller.pause() }
        )
        engine.onPlaybackBusyChanged = { playing, buffering ->
            when (AndroidMediaPolicy.decideLockTransition(
                playing = playing,
                hasTitle = engine.controller.snapshot.currentTrack != null,
                buffering = buffering
            )) {
                AndroidMediaPolicy.LockTransition.ACQUIRE -> {
                    locks.acquireLocks()
                    locks.registerNoisyReceiver()
                }
                AndroidMediaPolicy.LockTransition.HOLD_IN_GRACE -> locks.scheduleGraceLockRelease()
                AndroidMediaPolicy.LockTransition.RELEASE_NOW -> {
                    locks.unregisterNoisyReceiver()
                    locks.releaseLocks()
                }
            }
        }

        val notificationProvider = DefaultMediaNotificationProvider.Builder(this)
            .setChannelId("seaow_playback_channel")
            .build()
            .apply {
                setSmallIcon(R.drawable.ic_stat_seaow)
            }
        setMediaNotificationProvider(notificationProvider)

        val sessionIntent = PendingIntent.getActivity(
            this,
            1001,
            Intent(this, MainActivity::class.java).apply {
                action = Intent.ACTION_MAIN
                addCategory(Intent.CATEGORY_LAUNCHER)
                addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        mediaLibrarySession = MediaLibrarySession.Builder(this, player, SeaowLibraryCallback())
            .setId("seaow_native_media_session")
            .setSessionActivity(sessionIntent)
            .build()

        AndroidMediaDispatch.setMediaActionListener { ev ->
            mainHandler.post { handleNativeMediaAction(ev) }
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? {
        if (!AndroidMediaPolicy.isAllowedMediaBrowserClient(
                controllerInfo.packageName,
                controllerInfo.uid,
                applicationInfo.uid
            )
        ) {
            Log.w(TAG, "Rejected untrusted MediaLibraryService client=${controllerInfo.packageName}")
            return null
        }
        return mediaLibrarySession
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_MEDIA_BUTTON) {
            val keyEvent = extractKeyEvent(intent)
            if (keyEvent != null && keyEvent.action == KeyEvent.ACTION_DOWN && keyEvent.repeatCount == 0) {
                engine.controller.handleHardwareMediaButton(keyEvent.keyCode)
            }
        }
        return super.onStartCommand(intent, flags, startId)
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        taskRemoved = true
        runCatching { engine.stopForTaskRemoved() }
        if (::locks.isInitialized) {
            locks.unregisterNoisyReceiver()
            locks.releaseLocks()
        }
        runCatching {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        }
        stopSelf()
    }

    override fun onDestroy() {
        destroyed = true
        if (activeService === this) activeService = null
        AndroidMediaDispatch.setMediaActionListener(null)
        engine.onPlaybackBusyChanged = null
        if (::locks.isInitialized) {
            locks.unregisterNoisyReceiver()
            locks.releaseLocks()
        }
        mediaLibrarySession?.release()
        mediaLibrarySession = null
        if (taskRemoved) {
            synchronized(SeaowMediaService) {
                if (sharedEngine === engine) {
                    runCatching { engine.release() }
                    sharedEngine = null
                }
            }
        }
        serviceScope.cancel()
        mainHandler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    private fun handleNativeMediaAction(ev: AndroidMediaDispatch.NativeMediaAction) {
        when (ev.action) {
            "play" -> engine.controller.play()
            "pause" -> engine.controller.pause()
            "next" -> engine.controller.next(autoTriggered = false)
            "previous" -> engine.controller.previous()
            "seek" -> ev.seekSeconds?.let { engine.controller.seekToSeconds(it) }
            "stop" -> engine.controller.pause()
            "queue_index" -> ev.extraPayload?.toIntOrNull()?.let { engine.controller.playTrackAt(it) }
            "play_media_id" -> ev.extraPayload?.let { playFromMediaIdAsync(it) }
            "play_search" -> ev.extraPayload?.let { playFromSearchAsync(it) }
        }
    }

    private fun playFromMediaIdAsync(mediaId: String) {
        val trimmed = mediaId.trim()
        if (trimmed.isEmpty()) return
        val existingIdx = engine.controller.snapshot.queue.indexOfFirst { it.id == trimmed }
        if (existingIdx >= 0) {
            engine.controller.playTrackAt(existingIdx)
            return
        }
        serviceScope.launch {
            val rt = runCatching { SeaowRuntimeHost.getOrOpen(applicationContext) }.getOrNull() ?: return@launch
            val offlineSnap = runCatching { SeaowRuntimeJson.parseOfflineSnapshotJson(rt.offlineSnapshotJson()) }.getOrNull()
            val offlineMatch = offlineSnap?.tracks?.firstOrNull { it.entry.id == trimmed }
            if (offlineMatch != null) {
                val track = offlineMatch.entry.toNativeTrack(
                    offlinePath = "${AndroidStoragePaths.offlineDir(filesDir).absolutePath}/tracks/${offlineMatch.entry.id}.seao"
                )
                mainHandler.post { engine.controller.setQueue(listOf(track), 0, autoPlay = true) }
                return@launch
            }
            val playlistTracks = runCatching {
                SeaowRuntimeJson.parseEntriesJson(rt.playlistTracksJson(trimmed, "fr"))
            }.getOrNull().orEmpty()
            if (playlistTracks.isNotEmpty()) {
                val tracks = playlistTracks.map { it.toNativeTrack() }
                mainHandler.post { engine.controller.setQueue(tracks, 0, autoPlay = true) }
            }
        }
    }

    private fun playFromSearchAsync(query: String) {
        val q = query.trim()
        if (q.isEmpty()) return
        serviceScope.launch {
            val rt = runCatching { SeaowRuntimeHost.getOrOpen(applicationContext) }.getOrNull() ?: return@launch
            val res = runCatching { SeaowRuntimeJson.parseSearchResultsJson(rt.searchJson(q, "fr")) }.getOrNull() ?: return@launch
            val tracks = buildList {
                res.top?.takeIf { it.kind == com.seaow.music.bridge.FfiItemKind.TRACK }?.let { add(it.toNativeTrack()) }
                res.items.filter { it.kind == com.seaow.music.bridge.FfiItemKind.TRACK }.forEach { add(it.toNativeTrack()) }
            }.distinctBy { it.id }
            if (tracks.isNotEmpty()) {
                mainHandler.post { engine.controller.setQueue(tracks, 0, autoPlay = true) }
            }
        }
    }

    private inner class SeaowLibraryCallback : MediaLibrarySession.Callback {
        override fun onGetLibraryRoot(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?
        ): ListenableFuture<LibraryResult<MediaItem>> {
            val rootItem = MediaItem.Builder()
                .setMediaId(AndroidMediaPolicy.BROWSE_ROOT_ID)
                .setMediaMetadata(
                    MediaMetadata.Builder()
                        .setIsBrowsable(true)
                        .setIsPlayable(false)
                        .setTitle("Bibliothèque")
                        .build()
                )
                .build()
            return Futures.immediateFuture(LibraryResult.ofItem(rootItem, params))
        }

        override fun onGetChildren(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            parentId: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
            val items = when (parentId) {
                AndroidMediaPolicy.BROWSE_ROOT_ID -> listOf(
                    folderMediaItem(AndroidMediaPolicy.BROWSE_LIKED_ID, "Titres aimés"),
                    folderMediaItem(AndroidMediaPolicy.BROWSE_DOWNLOADS_ID, "Hors-ligne"),
                    folderMediaItem(AndroidMediaPolicy.BROWSE_QUEUE_ID, "File d'attente")
                )
                AndroidMediaPolicy.BROWSE_QUEUE_ID -> engine.controller.snapshot.queue.map { tr ->
                    playableMediaItem(tr.id, tr.title, tr.artist, tr.cover)
                }
                AndroidMediaPolicy.BROWSE_DOWNLOADS_ID -> {
                    val rt = SeaowRuntimeHost.getOrNull()
                    val offline = rt?.let {
                        runCatching { SeaowRuntimeJson.parseOfflineSnapshotJson(it.offlineSnapshotJson()) }.getOrNull()
                    }
                    offline?.tracks?.map { tr ->
                        playableMediaItem(tr.entry.id, tr.entry.title, tr.entry.artist, tr.entry.cover)
                    }.orEmpty()
                }
                else -> emptyList()
            }
            return Futures.immediateFuture(LibraryResult.ofItemList(ImmutableList.copyOf(items), params))
        }

        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controllerInfo: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>
        ): ListenableFuture<MutableList<MediaItem>> {
            val firstId = mediaItems.firstOrNull()?.mediaId
            if (!firstId.isNullOrBlank()) {
                playFromMediaIdAsync(firstId)
            }
            return Futures.immediateFuture(mediaItems)
        }
    }

    private fun folderMediaItem(id: String, title: String): MediaItem = MediaItem.Builder()
        .setMediaId(id)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setIsBrowsable(true)
                .setIsPlayable(false)
                .setTitle(title)
                .build()
        )
        .build()

    private fun playableMediaItem(id: String, title: String, artist: String, cover: String?): MediaItem = MediaItem.Builder()
        .setMediaId(id)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setIsBrowsable(false)
                .setIsPlayable(true)
                .setTitle(title)
                .setArtist(artist)
                .setArtworkUri(cover?.takeIf { AndroidArtworkPolicy.isAllowedUrl(it) }?.let(Uri::parse))
                .build()
        )
        .build()

    private fun extractKeyEvent(intent: Intent): KeyEvent? = runCatching {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT)
        }
    }.getOrNull()

    private fun FfiTrack.toNativeTrack(offlinePath: String? = null): NativePlayerTrack = NativePlayerTrack(
        id = id,
        title = title,
        artist = artist.ifBlank { subtitle },
        album = album,
        cover = cover,
        durationSeconds = durationSeconds.toInt(),
        hue = stableHueForId(id),
        offlineSeaoPath = offlinePath,
        artistId = artistId,
        albumId = albumId,
        setVideoId = setVideoId
    )

    private fun stableHueForId(id: String): Float {
        var h = 2166136261u
        for (ch in id) {
            h = (h xor ch.code.toUInt()) * 16777619u
        }
        return (h % 360u).toFloat()
    }
}
