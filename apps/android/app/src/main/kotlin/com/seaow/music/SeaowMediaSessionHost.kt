package com.seaow.music

import android.app.PendingIntent
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.media.MediaDescription
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.util.Log
import android.view.KeyEvent

/**
 * Hosts the native Android `MediaSession` for [SeaowMediaService], wiring lockscreen,
 * Bluetooth AVRCP, Android Auto, and Google Assistant voice controls.
 *
 * Invariants:
 * - Wires [SeaowMediaButtonReceiver] via both `setMediaButtonReceiver` and API 33+
 *   `setMediaButtonBroadcastReceiver` so hardware headset keys wake paused/screen-off sessions.
 * - Re-asserts `STATE_PAUSED` after `AndroidMediaPolicy.PAUSE_REASSERT_DELAY_MS` (200 ms) so
 *   Chromium's `MediaSessionAndroid` cannot steal Android's `mMediaButtonSession` priority.
 * - Emits `PlaybackState.STATE_BUFFERING` while loading/recovering and publishes the live queue.
 * - Never claims Android AudioFocus (owned exclusively by Chromium WebView's `AudioFocusDelegateAndroid`).
 */
internal class SeaowMediaSessionHost(
    private val context: Context,
    private val mainHandler: Handler,
    private val callbacks: Callbacks
) {
    interface Callbacks {
        fun isDestroyed(): Boolean
        fun isPlaying(): Boolean
        fun isBuffering(): Boolean
        fun hasActiveTrack(): Boolean
        fun currentPositionMs(): Long
        fun restorePersistedSessionIfNeeded()
        fun onTransportAction(action: String, extraPayload: String? = null)
        fun onSeekTo(posMs: Long)
        fun onStop()
    }

    companion object {
        private const val TAG = "SeaowMediaService"

        fun extractKeyEvent(intent: Intent): KeyEvent? {
            return try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT)
                }
            } catch (_: Throwable) {
                null
            }
        }
    }

    private var mediaSession: MediaSession? = null

    private val pauseReassertRunnable = Runnable {
        if (callbacks.isDestroyed() || callbacks.isPlaying() || callbacks.isBuffering() || !callbacks.hasActiveTrack()) {
            return@Runnable
        }
        val session = mediaSession ?: return@Runnable
        try {
            session.isActive = true
            session.setPlaybackState(buildPlaybackState(playing = false, buffering = false))
        } catch (err: Throwable) {
            Log.w(TAG, "Failed to re-assert paused PlaybackState: ${err.message}", err)
        }
    }

    val session: MediaSession?
        get() = mediaSession

    val sessionToken: MediaSession.Token?
        get() = mediaSession?.sessionToken

    init {
        initMediaSession()
    }

    private fun initMediaSession() {
        mediaSession = MediaSession(context, "SeaowMediaSession").apply {
            val mediaButtonIntent = Intent(Intent.ACTION_MEDIA_BUTTON).apply {
                component = ComponentName(context, SeaowMediaButtonReceiver::class.java)
            }
            val mediaButtonFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
            } else {
                PendingIntent.FLAG_UPDATE_CURRENT
            }
            val mediaButtonPendingIntent = PendingIntent.getBroadcast(
                context,
                10,
                mediaButtonIntent,
                mediaButtonFlags
            )
            @Suppress("DEPRECATION")
            setMediaButtonReceiver(mediaButtonPendingIntent)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                setMediaButtonBroadcastReceiver(
                    ComponentName(context, SeaowMediaButtonReceiver::class.java)
                )
            }
            setCallback(object : MediaSession.Callback() {
                override fun onMediaButtonEvent(mediaButtonIntent: Intent): Boolean {
                    if (mediaButtonIntent.action != Intent.ACTION_MEDIA_BUTTON) {
                        return super.onMediaButtonEvent(mediaButtonIntent)
                    }
                    val keyEvent = extractKeyEvent(mediaButtonIntent)
                        ?: return super.onMediaButtonEvent(mediaButtonIntent)
                    val mappedAction = AndroidMediaPolicy.resolveMediaButtonAction(
                        keyEvent.keyCode,
                        callbacks.isPlaying()
                    ) ?: return super.onMediaButtonEvent(mediaButtonIntent)
                    if (keyEvent.action == KeyEvent.ACTION_UP) {
                        return true
                    }
                    if (keyEvent.action != KeyEvent.ACTION_DOWN || keyEvent.repeatCount > 0) {
                        return true
                    }
                    if (!callbacks.hasActiveTrack()) {
                        callbacks.restorePersistedSessionIfNeeded()
                    }
                    if (!callbacks.hasActiveTrack()) {
                        return false
                    }
                    callbacks.onTransportAction(mappedAction)
                    return true
                }

                override fun onPlay() {
                    callbacks.onTransportAction("play")
                }

                override fun onPause() {
                    callbacks.onTransportAction("pause")
                }

                override fun onSkipToPrevious() {
                    callbacks.onTransportAction("previous")
                }

                override fun onSkipToNext() {
                    callbacks.onTransportAction("next")
                }

                override fun onSeekTo(pos: Long) {
                    callbacks.onSeekTo(pos)
                }

                override fun onPlayFromMediaId(mediaId: String?, extras: Bundle?) {
                    val id = mediaId?.trim().orEmpty()
                    if (id.isNotEmpty() && id.length <= 256) {
                        callbacks.onTransportAction("play_media_id", id)
                    }
                }

                override fun onPrepareFromMediaId(mediaId: String?, extras: Bundle?) {
                    val id = mediaId?.trim().orEmpty()
                    if (id.isNotEmpty() && id.length <= 256) {
                        callbacks.onTransportAction("play_media_id", id)
                    }
                }

                override fun onPlayFromSearch(query: String?, extras: Bundle?) {
                    val q = query?.trim().orEmpty()
                    if (q.isEmpty()) {
                        callbacks.onTransportAction("play")
                    } else {
                        callbacks.onTransportAction("play_search", q.take(200))
                    }
                }

                override fun onPrepareFromSearch(query: String?, extras: Bundle?) {
                    val q = query?.trim().orEmpty()
                    if (q.isNotEmpty()) {
                        callbacks.onTransportAction("play_search", q.take(200))
                    }
                }

                override fun onSkipToQueueItem(id: Long) {
                    if (id >= 0L) {
                        callbacks.onTransportAction("queue_index", id.toString())
                    }
                }

                override fun onStop() {
                    callbacks.onStop()
                }
            })
            isActive = true
        }
    }

    fun buildPlaybackState(playing: Boolean, buffering: Boolean = false): PlaybackState {
        val actions = PlaybackState.ACTION_PLAY or
            PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_PLAY_PAUSE or
            PlaybackState.ACTION_SKIP_TO_PREVIOUS or
            PlaybackState.ACTION_SKIP_TO_NEXT or
            PlaybackState.ACTION_SEEK_TO or
            PlaybackState.ACTION_STOP or
            PlaybackState.ACTION_PLAY_FROM_MEDIA_ID or
            PlaybackState.ACTION_PREPARE_FROM_MEDIA_ID or
            PlaybackState.ACTION_PLAY_FROM_SEARCH or
            PlaybackState.ACTION_PREPARE_FROM_SEARCH or
            PlaybackState.ACTION_SKIP_TO_QUEUE_ITEM

        val state = when {
            buffering -> PlaybackState.STATE_BUFFERING
            playing -> PlaybackState.STATE_PLAYING
            else -> PlaybackState.STATE_PAUSED
        }
        val speed = if (playing && !buffering) 1.0f else 0.0f

        return PlaybackState.Builder()
            .setActions(actions)
            .setState(state, callbacks.currentPositionMs(), speed)
            .build()
    }

    fun publishRestoredPausedSession(
        title: String,
        artist: String,
        album: String,
        durationMs: Long
    ) {
        mediaSession?.let { session ->
            session.isActive = true
            session.setMetadata(
                MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                    .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
                    .putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs)
                    .build()
            )
            session.setPlaybackState(buildPlaybackState(playing = false, buffering = false))
        }
    }

    fun publishMetadataAndState(
        title: String,
        artist: String,
        album: String,
        durationMs: Long,
        coverUrl: String?,
        artwork: Bitmap?,
        playing: Boolean,
        buffering: Boolean
    ): MediaSession? {
        val session = mediaSession ?: return null
        if (title.isBlank()) return null
        session.isActive = true

        val metaBuilder = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, durationMs)

        coverUrl?.takeIf { it.isNotBlank() && AndroidArtworkPolicy.isAllowedUrl(it) }?.let { coverUri ->
            metaBuilder.putString(MediaMetadata.METADATA_KEY_ALBUM_ART_URI, coverUri)
            metaBuilder.putString(MediaMetadata.METADATA_KEY_DISPLAY_ICON_URI, coverUri)
        }
        artwork?.let {
            metaBuilder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, it)
        }
        session.setMetadata(metaBuilder.build())
        session.setPlaybackState(buildPlaybackState(playing, buffering))

        mainHandler.removeCallbacks(pauseReassertRunnable)
        if (!playing && !buffering) {
            // Re-assert PlaybackState shortly after pausing so Chromium's MediaSessionAndroid
            // cannot steal Android's mMediaButtonSession priority.
            mainHandler.postDelayed(pauseReassertRunnable, AndroidMediaPolicy.PAUSE_REASSERT_DELAY_MS)
        }
        return session
    }

    fun publishQueue(items: List<AndroidMediaPolicy.CatalogItem>) {
        val session = mediaSession ?: return
        runCatching {
            val queueItems = items.mapIndexed { idx, item ->
                val descBuilder = MediaDescription.Builder()
                    .setMediaId(item.mediaId)
                    .setTitle(item.title)
                    .setSubtitle(item.subtitle)
                if (!item.cover.isNullOrBlank() && AndroidArtworkPolicy.isAllowedUrl(item.cover)) {
                    runCatching { descBuilder.setIconUri(Uri.parse(item.cover)) }
                }
                MediaSession.QueueItem(descBuilder.build(), idx.toLong())
            }
            session.setQueue(queueItems)
            session.setQueueTitle("File d'attente")
        }
    }

    fun cancelPauseReassert() {
        mainHandler.removeCallbacks(pauseReassertRunnable)
    }

    fun clearSession() {
        cancelPauseReassert()
        mediaSession?.setMetadata(null)
        mediaSession?.setPlaybackState(
            PlaybackState.Builder().setState(PlaybackState.STATE_STOPPED, 0L, 0f).build()
        )
        mediaSession?.isActive = false
    }

    fun release() {
        cancelPauseReassert()
        mediaSession?.release()
        mediaSession = null
    }
}
