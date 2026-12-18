package com.seaow.music

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.Bitmap
import android.media.MediaDescription
import android.media.browse.MediaBrowser
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.service.media.MediaBrowserService
import android.util.Log
import android.view.KeyEvent

/**
 * Foreground `MediaBrowserService` keeping Seaow Music's WebAudio DSP engine, Rust stream proxy,
 * Listen Together WebSocket, Android Auto browse tree, Bluetooth AVRCP controls, and voice media
 * commands alive when the screen is off or the app is in the background.
 *
 * Delegates native `MediaSession` callbacks and `STATE_PAUSED` re-assertion to [SeaowMediaSessionHost],
 * notification/artwork rendering to [SeaowMediaNotification], and WakeLock/WifiLock/noisy-receiver
 * continuity to [SeaowMediaLocks].
 *
 * Critical invariants:
 * - Android AudioFocus is owned exclusively by Chromium WebView's `AudioFocusDelegateAndroid`.
 *   Never acquire a second `AUDIOFOCUS_GAIN` here.
 * - Uses `START_NOT_STICKY`, monochrome `R.drawable.ic_stat_seaow`, `stopSelf()` fallback when
 *   foreground promotion fails, and `AndroidMediaPolicy.IDLE_LOCK_GRACE_MS` (3500 ms) lock grace.
 */
class SeaowMediaService : MediaBrowserService() {

    companion object {
        const val CHANNEL_ID = "seaow_playback_channel"
        const val NOTIFICATION_ID = 1001

        const val ACTION_UPDATE = "com.seaow.music.action.UPDATE"
        const val ACTION_ACTIVE = "com.seaow.music.action.ACTIVE"
        const val ACTION_PLAY = "com.seaow.music.action.PLAY"
        const val ACTION_PAUSE = "com.seaow.music.action.PAUSE"
        const val ACTION_PREVIOUS = "com.seaow.music.action.PREVIOUS"
        const val ACTION_NEXT = "com.seaow.music.action.NEXT"
        const val ACTION_STOP = "com.seaow.music.action.STOP"
        const val ACTION_MEDIA_BUTTON = "com.seaow.music.action.MEDIA_BUTTON"
        const val ACTION_UPDATE_CATALOG = "com.seaow.music.action.UPDATE_CATALOG"

        const val EXTRA_PAYLOAD = "payload"
        const val EXTRA_CATALOG = "catalog"
        const val EXTRA_ACTIVE = "active"
        const val EXTRA_STARTED_FOREGROUND = "started_foreground"

        private const val TAG = "SeaowMediaService"
        private const val PREFS_SESSION = "seaow_media_session_prefs"
        private const val KEY_LAST_PAYLOAD = "last_payload_json"
        private const val KEY_LAST_PAYLOAD_AT = "last_payload_at"
        internal const val PREFS_CATALOG = "seaow_media_catalog_prefs"
        internal const val KEY_CATALOG_JSON = "catalog_json"

        @Volatile
        private var activeMediaSessionKnown = false

        fun hasActiveMediaSession(): Boolean = activeMediaSessionKnown

        fun hasResumableMediaSession(context: Context): Boolean {
            if (activeMediaSessionKnown) return true
            return try {
                val prefs = context.getSharedPreferences(PREFS_SESSION, Context.MODE_PRIVATE)
                val raw = prefs.getString(KEY_LAST_PAYLOAD, null)
                val savedAt = prefs.getLong(KEY_LAST_PAYLOAD_AT, 0L)
                if (raw.isNullOrBlank()) return false
                if (!AndroidMediaPolicy.isPersistedSessionFresh(savedAt, System.currentTimeMillis())) return false
                val parsed = AndroidMediaPolicy.parseMediaPayload(raw)
                parsed != null && parsed.title.isNotBlank()
            } catch (_: Throwable) {
                false
            }
        }
    }

    private lateinit var sessionHost: SeaowMediaSessionHost
    private lateinit var notificationHelper: SeaowMediaNotification
    private lateinit var locks: SeaowMediaLocks

    private val mainHandler = Handler(Looper.getMainLooper())
    private var inForeground = false
    private var destroyed = false

    private var currentTitle: String = ""
    private var currentArtist: String = ""
    private var currentAlbum: String = ""
    private var currentCoverUrl: String? = null
    private var currentArtwork: Bitmap? = null
    private var currentDurationMs: Long = 0L
    private var currentPositionMs: Long = 0L
    private var isPlaying: Boolean = false
    private var isBuffering: Boolean = false
    private var currentPayload: AndroidMediaPolicy.MediaPayload? = null
    private var mediaCatalog: AndroidMediaPolicy.MediaCatalog = AndroidMediaPolicy.MediaCatalog()

    override fun onCreate() {
        super.onCreate()
        notificationHelper = SeaowMediaNotification(this, mainHandler)
        notificationHelper.createNotificationChannel()
        locks = SeaowMediaLocks(
            context = this,
            mainHandler = mainHandler,
            isServiceDestroyed = { destroyed },
            isPlaybackBusy = { isPlaying || isBuffering },
            isPlayingNow = { isPlaying },
            onBecomingNoisy = { MainActivity.dispatchMediaAction("pause") }
        )
        loadPersistedCatalog()
        sessionHost = SeaowMediaSessionHost(
            context = this,
            mainHandler = mainHandler,
            callbacks = object : SeaowMediaSessionHost.Callbacks {
                override fun isDestroyed(): Boolean = destroyed
                override fun isPlaying(): Boolean = isPlaying
                override fun isBuffering(): Boolean = isBuffering
                override fun hasActiveTrack(): Boolean = currentPayload != null && currentTitle.isNotBlank()
                override fun currentPositionMs(): Long = currentPositionMs
                override fun restorePersistedSessionIfNeeded() = restorePersistedSessionIfAvailable()
                override fun onTransportAction(action: String, extraPayload: String?) =
                    handleSessionTransportAction(action, extraPayload)

                override fun onSeekTo(posMs: Long) {
                    MainActivity.dispatchMediaAction(
                        action = "seek",
                        seekSeconds = posMs.toDouble() / 1000.0,
                        hasActiveSession = currentPayload != null && currentTitle.isNotBlank()
                    )
                }

                override fun onStop() {
                    MainActivity.dispatchMediaAction("stop", hasActiveSession = false)
                }
            }
        )
        sessionHost.sessionToken?.let { token ->
            setSessionToken(token)
        }
        sessionHost.publishQueue(mediaCatalog.queue)
        restorePersistedSessionIfAvailable()
    }

    override fun onGetRoot(
        clientPackageName: String,
        clientUid: Int,
        rootHints: Bundle?
    ): BrowserRoot? {
        if (!AndroidMediaPolicy.isAllowedMediaBrowserClient(clientPackageName, clientUid, applicationInfo.uid)) {
            Log.w(TAG, "Rejected MediaBrowserService root request from untrusted client=$clientPackageName uid=$clientUid")
            return null
        }
        val extras = Bundle().apply {
            putBoolean("android.media.browse.CONTENT_STYLE_SUPPORTED", true)
            putInt("android.media.browse.CONTENT_STYLE_BROWSABLE_HINT", 1)
            putInt("android.media.browse.CONTENT_STYLE_PLAYABLE_HINT", 1)
            putBoolean("android.media.browse.SEARCH_SUPPORTED", true)
        }
        return BrowserRoot(AndroidMediaPolicy.BROWSE_ROOT_ID, extras)
    }

    override fun onLoadChildren(
        parentId: String,
        result: Result<MutableList<MediaBrowser.MediaItem>>
    ) {
        val items = mutableListOf<MediaBrowser.MediaItem>()
        when (parentId) {
            AndroidMediaPolicy.BROWSE_ROOT_ID -> {
                items.add(browsableFolderItem(AndroidMediaPolicy.BROWSE_LIKED_ID, "Titres aimés", "Vos coups de cœur"))
                items.add(browsableFolderItem(AndroidMediaPolicy.BROWSE_PLAYLISTS_ID, "Playlists", "Votre bibliothèque"))
                items.add(browsableFolderItem(AndroidMediaPolicy.BROWSE_DOWNLOADS_ID, "Hors-ligne", "Titres téléchargés"))
                items.add(browsableFolderItem(AndroidMediaPolicy.BROWSE_RECENT_ID, "Écoutés récemment", "Historique"))
                items.add(browsableFolderItem(AndroidMediaPolicy.BROWSE_QUEUE_ID, "File d'attente", "À suivre"))
            }
            AndroidMediaPolicy.BROWSE_LIKED_ID -> mediaCatalog.liked.forEach { items.add(catalogItemToMediaItem(it)) }
            AndroidMediaPolicy.BROWSE_PLAYLISTS_ID -> mediaCatalog.playlists.forEach { items.add(catalogItemToMediaItem(it)) }
            AndroidMediaPolicy.BROWSE_DOWNLOADS_ID -> mediaCatalog.downloads.forEach { items.add(catalogItemToMediaItem(it)) }
            AndroidMediaPolicy.BROWSE_RECENT_ID -> mediaCatalog.recent.forEach { items.add(catalogItemToMediaItem(it)) }
            AndroidMediaPolicy.BROWSE_QUEUE_ID -> mediaCatalog.queue.forEach { items.add(catalogItemToMediaItem(it)) }
        }
        result.sendResult(items)
    }

    private fun browsableFolderItem(mediaId: String, title: String, subtitle: String): MediaBrowser.MediaItem {
        val desc = MediaDescription.Builder()
            .setMediaId(mediaId)
            .setTitle(title)
            .setSubtitle(subtitle)
            .build()
        return MediaBrowser.MediaItem(desc, MediaBrowser.MediaItem.FLAG_BROWSABLE)
    }

    private fun catalogItemToMediaItem(item: AndroidMediaPolicy.CatalogItem): MediaBrowser.MediaItem {
        val builder = MediaDescription.Builder()
            .setMediaId(item.mediaId)
            .setTitle(item.title)
            .setSubtitle(item.subtitle)
        if (!item.cover.isNullOrBlank() && AndroidArtworkPolicy.isAllowedUrl(item.cover)) {
            runCatching { builder.setIconUri(Uri.parse(item.cover)) }
        }
        val flags = if (item.browsable) MediaBrowser.MediaItem.FLAG_BROWSABLE else MediaBrowser.MediaItem.FLAG_PLAYABLE
        return MediaBrowser.MediaItem(builder.build(), flags)
    }

    private fun persistSessionPayload(rawJson: String) {
        runCatching {
            getSharedPreferences(PREFS_SESSION, Context.MODE_PRIVATE)
                .edit()
                .putString(KEY_LAST_PAYLOAD, rawJson)
                .putLong(KEY_LAST_PAYLOAD_AT, System.currentTimeMillis())
                .apply()
        }
    }

    private fun clearPersistedSessionPayload() {
        runCatching {
            getSharedPreferences(PREFS_SESSION, Context.MODE_PRIVATE)
                .edit()
                .remove(KEY_LAST_PAYLOAD)
                .remove(KEY_LAST_PAYLOAD_AT)
                .apply()
        }
    }

    private fun restorePersistedSessionIfAvailable() {
        if (currentPayload != null && currentTitle.isNotBlank()) return
        try {
            val prefs = getSharedPreferences(PREFS_SESSION, Context.MODE_PRIVATE)
            val raw = prefs.getString(KEY_LAST_PAYLOAD, null) ?: return
            val savedAt = prefs.getLong(KEY_LAST_PAYLOAD_AT, 0L)
            if (!AndroidMediaPolicy.isPersistedSessionFresh(savedAt, System.currentTimeMillis())) return
            val parsed = AndroidMediaPolicy.parseMediaPayload(raw) ?: return
            if (parsed.title.isBlank()) return
            val pausedCopy = parsed.copy(playing = false, buffering = false)
            currentPayload = pausedCopy
            currentTitle = pausedCopy.title
            currentArtist = pausedCopy.artist
            currentAlbum = pausedCopy.album
            currentDurationMs = (pausedCopy.durationSec * 1000.0).toLong().coerceAtLeast(0L)
            currentPositionMs = (pausedCopy.positionSec * 1000.0).toLong().coerceAtLeast(0L)
            isPlaying = false
            isBuffering = false
            activeMediaSessionKnown = true
            sessionHost.publishRestoredPausedSession(currentTitle, currentArtist, currentAlbum, currentDurationMs)
        } catch (_: Throwable) {
        }
    }

    private fun loadPersistedCatalog() {
        try {
            val raw = getSharedPreferences(PREFS_CATALOG, Context.MODE_PRIVATE)
                .getString(KEY_CATALOG_JSON, null)
            if (!raw.isNullOrBlank()) {
                mediaCatalog = AndroidMediaPolicy.parseMediaCatalog(raw)
            }
        } catch (_: Throwable) {
        }
    }

    private fun updateCatalog(rawJson: String?) {
        if (rawJson.isNullOrBlank()) return
        mediaCatalog = AndroidMediaPolicy.parseMediaCatalog(rawJson)
        runCatching {
            getSharedPreferences(PREFS_CATALOG, Context.MODE_PRIVATE)
                .edit()
                .putString(KEY_CATALOG_JSON, rawJson)
                .apply()
        }
        sessionHost.publishQueue(mediaCatalog.queue)
        runCatching {
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_ROOT_ID)
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_LIKED_ID)
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_PLAYLISTS_ID)
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_DOWNLOADS_ID)
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_RECENT_ID)
            notifyChildrenChanged(AndroidMediaPolicy.BROWSE_QUEUE_ID)
        }
    }

    private fun ensureActivityAwakeForMediaWake(action: String, extraPayload: String? = null) {
        if (MainActivity.isActivityAlive()) return
        runCatching {
            val launch = Intent(this, MainActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                putExtra(MainActivity.EXTRA_WAKE_MEDIA_ACTION, action)
                if (!extraPayload.isNullOrBlank()) {
                    putExtra(MainActivity.EXTRA_WAKE_MEDIA_PAYLOAD, extraPayload)
                }
            }
            startActivity(launch)
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        val startedForeground = intent.getBooleanExtra(EXTRA_STARTED_FOREGROUND, false)
        when (intent.action) {
            ACTION_UPDATE -> handleActionUpdate(intent, startedForeground)
            ACTION_UPDATE_CATALOG -> {
                updateCatalog(intent.getStringExtra(EXTRA_CATALOG))
                if (!inForeground && !isPlaying && !isBuffering && !activeMediaSessionKnown) {
                    stopSelf(startId)
                }
            }
            ACTION_ACTIVE -> handleActionActive(intent, startedForeground)
            ACTION_PLAY, ACTION_PAUSE, ACTION_PREVIOUS, ACTION_NEXT, ACTION_MEDIA_BUTTON -> {
                handleActionTransportCommand(intent, startedForeground)
            }
            ACTION_STOP -> {
                sessionHost.cancelPauseReassert()
                currentPayload = null
                isPlaying = false
                isBuffering = false
                activeMediaSessionKnown = false
                clearPersistedSessionPayload()
                MainActivity.dispatchMediaAction("stop", hasActiveSession = false)
                stopPlaybackForeground()
                stopSelf()
            }
        }
        return START_NOT_STICKY
    }

    private fun handleActionUpdate(intent: Intent, startedForeground: Boolean) {
        val json = intent.getStringExtra(EXTRA_PAYLOAD)
        val payload = AndroidMediaPolicy.parseMediaPayload(json)
        // Guarantee foreground promotion before any further processing on Android 12+
        if (AndroidMediaPolicy.shouldPromoteForeground(payload, inForeground, startedForeground)) {
            startForegroundSafe(notificationHelper.buildFallbackNotification())
            if (AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(startedForeground, inForeground)) {
                stopSelf()
                return
            }
        }
        if (payload != null) {
            if (!json.isNullOrBlank() && payload.title.isNotBlank()) {
                persistSessionPayload(json)
            } else if (payload.title.isBlank()) {
                clearPersistedSessionPayload()
            }
            applyMediaUpdate(payload)
        } else if (!inForeground) {
            stopSelf()
        } else if (startedForeground) {
            stopPlaybackForeground()
            stopSelf()
        }
    }

    private fun handleActionActive(intent: Intent, startedForeground: Boolean) {
        val active = intent.getBooleanExtra(EXTRA_ACTIVE, false)
        if (active) {
            if (!inForeground && startedForeground) {
                startForegroundSafe(notificationHelper.buildFallbackNotification())
                if (AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(startedForeground, inForeground)) {
                    stopSelf()
                    return
                }
            }
            locks.cancelGraceLockRelease()
            locks.acquireLocks()
        } else {
            locks.cancelGraceLockRelease()
            locks.releaseLocks()
            if (!inForeground) {
                stopSelf()
            }
        }
    }

    private fun handleActionTransportCommand(intent: Intent, startedForeground: Boolean) {
        if (currentPayload == null || currentTitle.isBlank()) {
            restorePersistedSessionIfAvailable()
        }
        if (currentPayload == null || currentTitle.isBlank()) {
            activeMediaSessionKnown = false
            if (AndroidMediaPolicy.shouldPromoteFallbackBeforeIdleStop(startedForeground, inForeground)) {
                startForegroundSafe(notificationHelper.buildFallbackNotification())
                if (AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(startedForeground, inForeground)) {
                    stopSelf()
                    return
                }
            }
            if (inForeground) {
                stopPlaybackForeground()
            }
            stopSelf()
            return
        }
        val wasInForeground = inForeground
        if (!wasInForeground) {
            startForegroundSafe(notificationHelper.buildFallbackNotification())
            if (AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(startedForeground, inForeground)) {
                stopSelf()
                return
            }
        }
        val actionToDispatch = when (intent.action) {
            ACTION_PLAY -> "play"
            ACTION_PAUSE -> "pause"
            ACTION_PREVIOUS -> "previous"
            ACTION_NEXT -> "next"
            ACTION_MEDIA_BUTTON -> {
                val keyEvent = SeaowMediaSessionHost.extractKeyEvent(intent)
                val resolved = if (keyEvent != null &&
                    keyEvent.action == KeyEvent.ACTION_DOWN &&
                    keyEvent.repeatCount == 0
                ) {
                    AndroidMediaPolicy.resolveMediaButtonAction(keyEvent.keyCode, isPlaying)
                } else {
                    null
                }
                if (resolved == null) {
                    when (
                        AndroidMediaPolicy.decideInvalidMediaButtonCleanup(
                            wasInForeground = wasInForeground,
                            hasActivePayload = currentPayload != null && currentTitle.isNotBlank()
                        )
                    ) {
                        AndroidMediaPolicy.InvalidMediaButtonAction.STOP_AND_REMOVE_FOREGROUND -> {
                            stopPlaybackForeground()
                            stopSelf()
                        }
                        AndroidMediaPolicy.InvalidMediaButtonAction.REPUBLISH_SESSION_NOTIFICATION -> {
                            publishSessionAndNotification()
                        }
                        AndroidMediaPolicy.InvalidMediaButtonAction.KEEP_AS_IS -> {}
                    }
                    return
                }
                resolved
            }
            else -> return
        }
        locks.acquireLocks()
        if (AndroidMediaPolicy.isWakeMediaAction(actionToDispatch)) {
            locks.registerNoisyReceiver()
            ensureActivityAwakeForMediaWake(actionToDispatch)
        }
        MainActivity.dispatchMediaAction(
            action = actionToDispatch,
            hasActiveSession = true
        )
    }

    private fun stopPlaybackForeground() {
        if (::locks.isInitialized) {
            locks.unregisterNoisyReceiver()
            locks.releaseLocks()
        }
        if (inForeground) {
            inForeground = false
            try {
                stopForeground(STOP_FOREGROUND_REMOVE)
            } catch (_: Throwable) {
            }
        }
    }

    private fun startForegroundSafe(notification: Notification) {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                startForeground(
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                )
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            inForeground = true
        } catch (err: Throwable) {
            inForeground = false
            Log.w(TAG, "startForeground(${err.javaClass.simpleName}) failed: ${err.message}", err)
        }
    }

    private fun handleSessionTransportAction(action: String, extraPayload: String? = null) {
        val isCatalogOrVoiceAction = action == "play_media_id" || action == "play_search" || action == "queue_index"
        if (!isCatalogOrVoiceAction && (currentPayload == null || currentTitle.isBlank()) && action != "stop") {
            restorePersistedSessionIfAvailable()
        }
        if (!isCatalogOrVoiceAction && (currentPayload == null || currentTitle.isBlank()) && action != "stop") {
            return
        }
        if (AndroidMediaPolicy.isWakeMediaAction(action)) {
            if (!inForeground) {
                startForegroundSafe(notificationHelper.buildFallbackNotification())
            }
            locks.acquireLocks()
            locks.registerNoisyReceiver()
            ensureActivityAwakeForMediaWake(action, extraPayload)
        } else if (action == "pause") {
            locks.acquireLocks()
        }
        MainActivity.dispatchMediaAction(
            action = action,
            extraPayload = extraPayload,
            hasActiveSession = isCatalogOrVoiceAction || (currentPayload != null && currentTitle.isNotBlank())
        )
    }

    private fun applyMediaUpdate(payload: AndroidMediaPolicy.MediaPayload) {
        try {
            currentTitle = payload.title
            currentArtist = payload.artist
            currentAlbum = payload.album
            currentDurationMs = (payload.durationSec * 1000.0).toLong().coerceAtLeast(0L)
            currentPositionMs = (payload.positionSec * 1000.0).toLong().coerceAtLeast(0L)
            isPlaying = payload.playing
            isBuffering = payload.buffering

            when (AndroidMediaPolicy.decideLockTransition(payload.playing, payload.title.isNotBlank(), payload.buffering)) {
                AndroidMediaPolicy.LockTransition.RELEASE_NOW -> {
                    currentPayload = null
                    activeMediaSessionKnown = false
                    isPlaying = false
                    isBuffering = false
                    currentCoverUrl = null
                    currentArtwork = null
                    notificationHelper.cancelPendingArtwork()
                    sessionHost.clearSession()
                    stopPlaybackForeground()
                    return
                }
                AndroidMediaPolicy.LockTransition.ACQUIRE -> {
                    currentPayload = payload
                    activeMediaSessionKnown = true
                    locks.acquireLocks()
                    locks.registerNoisyReceiver()
                }
                AndroidMediaPolicy.LockTransition.HOLD_IN_GRACE -> {
                    currentPayload = payload
                    activeMediaSessionKnown = true
                    // Keep WakeLock/WifiLock alive through transient track swaps, pauses, or stalls
                    // until IDLE_LOCK_GRACE_MS elapses (aligned with webAudioEngine's PLAYBACK_IDLE_GRACE_MS).
                    locks.scheduleGraceLockRelease()
                }
            }

            if (payload.cover != currentCoverUrl) {
                notificationHelper.cancelPendingArtwork()
                currentCoverUrl = payload.cover
                currentArtwork = null
                val coverUrl = payload.cover
                if (!coverUrl.isNullOrBlank() && AndroidArtworkPolicy.isAllowedUrl(coverUrl)) {
                    notificationHelper.fetchArtworkAsync(coverUrl) { fetchedUrl, bmp ->
                        if (!destroyed && fetchedUrl == currentCoverUrl && currentTitle.isNotBlank()) {
                            currentArtwork = bmp
                            publishSessionAndNotification()
                            true
                        } else {
                            false
                        }
                    }
                }
            }

            publishSessionAndNotification()
        } catch (err: Throwable) {
            Log.w(TAG, "applyMediaUpdate failed: ${err.message}", err)
            if (currentTitle.isBlank()) {
                stopPlaybackForeground()
            }
        }
    }

    private fun publishSessionAndNotification() {
        val session = sessionHost.publishMetadataAndState(
            title = currentTitle,
            artist = currentArtist,
            album = currentAlbum,
            durationMs = currentDurationMs,
            coverUrl = currentCoverUrl,
            artwork = currentArtwork,
            playing = isPlaying,
            buffering = isBuffering
        ) ?: return

        val notification = notificationHelper.buildPlaybackNotification(
            session = session,
            title = currentTitle,
            artist = currentArtist,
            album = currentAlbum,
            isPlaying = isPlaying,
            artwork = currentArtwork
        )
        if (isPlaying || isBuffering || inForeground) {
            startForegroundSafe(notification)
        } else {
            try {
                getSystemService(NotificationManager::class.java)?.notify(NOTIFICATION_ID, notification)
            } catch (err: Throwable) {
                Log.w(TAG, "Notification update failed: ${err.message}", err)
            }
        }
    }

    override fun onDestroy() {
        destroyed = true
        currentPayload = null
        activeMediaSessionKnown = false
        mainHandler.removeCallbacksAndMessages(null)
        stopPlaybackForeground()
        if (::sessionHost.isInitialized) {
            sessionHost.release()
        }
        if (::notificationHelper.isInitialized) {
            notificationHelper.shutdown()
        }
        super.onDestroy()
    }
}
