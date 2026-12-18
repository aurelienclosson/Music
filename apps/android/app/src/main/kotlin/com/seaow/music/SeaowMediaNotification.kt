package com.seaow.music

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.session.MediaSession
import android.os.Build
import android.os.Handler
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.HttpURLConnection
import java.util.concurrent.Executors
import java.util.concurrent.Future

/**
 * Builds Android playback notifications (`MediaStyle` + fallback foreground notification) and
 * manages bounded off-main-thread artwork downloading and subsampled `RGB_565` bitmap decoding.
 *
 * Invariants:
 * - Always uses the monochrome status-bar icon `R.drawable.ic_stat_seaow`.
 * - Enforces [AndroidArtworkPolicy] allowlists, redirect disabling, byte limits, and dimension caps.
 * - Routes notification actions through `AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction`.
 */
internal class SeaowMediaNotification(
    private val context: Context,
    private val mainHandler: Handler
) {
    private val artworkExecutor = Executors.newSingleThreadExecutor()
    private var artworkTask: Future<*>? = null

    fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                SeaowMediaService.CHANNEL_ID,
                "Seaow Music Playback",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Background audio playback and lockscreen controls"
                setShowBadge(false)
            }
            val manager = context.getSystemService(NotificationManager::class.java)
            manager?.createNotificationChannel(channel)
        }
    }

    fun buildFallbackNotification(): Notification {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(context, SeaowMediaService.CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context)
        }
        return builder
            .setSmallIcon(R.drawable.ic_stat_seaow)
            .setContentTitle("Seaow Music")
            .setOngoing(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .build()
    }

    fun buildPlaybackNotification(
        session: MediaSession,
        title: String,
        artist: String,
        album: String,
        isPlaying: Boolean,
        artwork: Bitmap?
    ): Notification {
        val openAppIntent = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentPending = PendingIntent.getActivity(
            context,
            0,
            openAppIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        @Suppress("DEPRECATION")
        val prevAction = Notification.Action.Builder(
            android.R.drawable.ic_media_previous,
            "Previous",
            serviceActionIntent(SeaowMediaService.ACTION_PREVIOUS, 1)
        ).build()

        @Suppress("DEPRECATION")
        val playPauseAction = if (isPlaying) {
            Notification.Action.Builder(
                android.R.drawable.ic_media_pause,
                "Pause",
                serviceActionIntent(SeaowMediaService.ACTION_PAUSE, 2)
            ).build()
        } else {
            Notification.Action.Builder(
                android.R.drawable.ic_media_play,
                "Play",
                serviceActionIntent(SeaowMediaService.ACTION_PLAY, 2)
            ).build()
        }

        @Suppress("DEPRECATION")
        val nextAction = Notification.Action.Builder(
            android.R.drawable.ic_media_next,
            "Next",
            serviceActionIntent(SeaowMediaService.ACTION_NEXT, 3)
        ).build()

        val style = Notification.MediaStyle()
            .setMediaSession(session.sessionToken)
            .setShowActionsInCompactView(0, 1, 2)

        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(context, SeaowMediaService.CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context)
        }

        builder
            .setStyle(style)
            .setSmallIcon(R.drawable.ic_stat_seaow)
            .setContentTitle(title)
            .setContentText(artist)
            .setSubText(album)
            .setContentIntent(contentPending)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(isPlaying)
            .addAction(prevAction)
            .addAction(playPauseAction)
            .addAction(nextAction)

        artwork?.let {
            builder.setLargeIcon(it)
        }

        return builder.build()
    }

    fun cancelPendingArtwork() {
        artworkTask?.cancel(true)
        artworkTask = null
    }

    /**
     * Fetches and decodes bounded artwork asynchronously, then invokes [onBitmapReady] on the main
     * thread. If [onBitmapReady] returns `false` (stale track or destroyed service), the bitmap is
     * recycled immediately.
     */
    fun fetchArtworkAsync(url: String, onBitmapReady: (url: String, bitmap: Bitmap) -> Boolean) {
        artworkTask = artworkExecutor.submit {
            var conn: HttpURLConnection? = null
            try {
                val validatedUri = AndroidArtworkPolicy.validatedUri(url) ?: return@submit
                val connection = (validatedUri.toURL().openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    doInput = true
                    instanceFollowRedirects = false
                }
                conn = connection
                connection.connect()
                if (connection.responseCode in 200..299) {
                    val contentLength = connection.contentLengthLong
                    if (contentLength > AndroidArtworkPolicy.MAX_ARTWORK_BYTES) return@submit
                    val rawBytes = connection.inputStream.use {
                        readBoundedBytes(it, AndroidArtworkPolicy.MAX_ARTWORK_BYTES)
                    } ?: return@submit
                    val bmp = decodeBoundedBitmap(rawBytes)
                    if (bmp != null && !Thread.currentThread().isInterrupted) {
                        // All session state is owned by the main thread. A late artwork request
                        // must not republish a cleared track or resurrect a destroyed service.
                        mainHandler.post {
                            if (!onBitmapReady(url, bmp)) {
                                bmp.recycle()
                            }
                        }
                    }
                }
            } catch (_: Throwable) {
            } finally {
                conn?.disconnect()
            }
        }
    }

    fun shutdown() {
        cancelPendingArtwork()
        artworkExecutor.shutdownNow()
    }

    private fun serviceActionIntent(action: String, requestCode: Int): PendingIntent {
        val useForeground = AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
            action = action,
            sdkInt = Build.VERSION.SDK_INT
        )
        val intent = Intent(context, SeaowMediaService::class.java).apply {
            this.action = action
            if (useForeground) {
                putExtra(SeaowMediaService.EXTRA_STARTED_FOREGROUND, true)
            }
        }
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        return if (useForeground && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            PendingIntent.getForegroundService(context, requestCode, intent, flags)
        } else {
            PendingIntent.getService(context, requestCode, intent, flags)
        }
    }

    private fun readBoundedBytes(stream: InputStream, maxBytes: Int): ByteArray? {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(16 * 1024)
        var total = 0
        while (true) {
            if (Thread.currentThread().isInterrupted) return null
            val n = stream.read(buf)
            if (n < 0) break
            total += n
            if (total > maxBytes) return null
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }

    private fun decodeBoundedBitmap(bytes: ByteArray): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        val opts = BitmapFactory.Options().apply {
            inSampleSize = AndroidArtworkPolicy.computeInSampleSize(
                bounds.outWidth,
                bounds.outHeight,
                AndroidArtworkPolicy.MAX_ARTWORK_DIMENSION
            )
            inPreferredConfig = Bitmap.Config.RGB_565
        }
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
    }
}
