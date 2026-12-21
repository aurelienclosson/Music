package com.seaow.music

import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import androidx.annotation.OptIn
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.LifecycleOwner
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
import com.seaow.music.bridge.FfiMediaUrlKind
import com.seaow.music.bridge.SeaowCoreBridge
import com.seaow.music.media.SeaowPlayerSnapshot
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import kotlin.math.abs

/**
 * Flutter `PlatformViewFactory` for `"seaow/video_clip_view"`, hosting a muted Media3 `PlayerView`
 * synced to the primary audio engine so `Titre | Clip` toggles never disturb audio focus.
 */
@OptIn(UnstableApi::class)
internal class SeaowVideoClipViewFactory(
    private val lifecycleOwner: LifecycleOwner
) : PlatformViewFactory(StandardMessageCodec.INSTANCE) {

    companion object {
        const val VIEW_TYPE = "seaow/video_clip_view"
    }

    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val params = args as? Map<*, *> ?: emptyMap<String, Any?>()
        return SeaowVideoClipPlatformView(context, lifecycleOwner, params)
    }
}

@OptIn(UnstableApi::class)
private class SeaowVideoClipPlatformView(
    context: Context,
    private val lifecycleOwner: LifecycleOwner,
    creationParams: Map<*, *>
) : PlatformView {

    companion object {
        private const val DEFAULT_USER_AGENT = "SeaowMusic/2.4 (Android; Media3)"
        private const val DRIFT_THRESHOLD_MS = 1_200L
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val container = FrameLayout(context).apply {
        setBackgroundColor(Color.BLACK)
        layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT
        )
    }

    private val videoId: String = creationParams["videoId"]?.toString()?.trim().orEmpty()
    private var videoPlayer: ExoPlayer? = null
    private var playerView: PlayerView? = null
    private var desiredPlaying: Boolean = creationParams["playing"] == true
    private var lifecycleStopped: Boolean = false
    private var disposed: Boolean = false

    private val lifecycleObserver = LifecycleEventObserver { _, event ->
        when (event) {
            Lifecycle.Event.ON_STOP -> {
                lifecycleStopped = true
                videoPlayer?.playWhenReady = false
            }
            Lifecycle.Event.ON_START -> {
                lifecycleStopped = false
                videoPlayer?.playWhenReady = desiredPlaying
            }
            else -> Unit
        }
    }

    private val syncListener: (SeaowPlayerSnapshot) -> Unit = { snap ->
        mainHandler.post {
            if (disposed) return@post
            val player = videoPlayer ?: return@post
            val currentId = snap.currentTrack?.id
            if (videoId.isNotEmpty() && currentId != null && currentId != videoId) {
                desiredPlaying = false
                player.playWhenReady = false
                return@post
            }
            desiredPlaying = snap.playing
            player.playWhenReady = desiredPlaying && !lifecycleStopped
            val targetMs = (snap.positionSeconds * 1000.0).toLong().coerceAtLeast(0L)
            if (abs(player.currentPosition - targetMs) > DRIFT_THRESHOLD_MS) {
                player.seekTo(targetMs)
            }
        }
    }

    init {
        val rawUrl = creationParams["streamUrl"]?.toString()?.trim().orEmpty()
        val userAgent = creationParams["userAgent"]?.toString()?.trim()
            ?.takeIf { it.isNotEmpty() } ?: DEFAULT_USER_AGENT
        val initialPosSec = FlutterChannelPayloads.numberToDouble(creationParams["positionSeconds"], 0.0)
            .coerceAtLeast(0.0)

        val allowed = rawUrl.isNotEmpty() &&
            (SeaowCoreBridge.ffiIsAllowedMediaUrl(rawUrl, FfiMediaUrlKind.STREAM) ||
                AndroidArtworkPolicy.isAllowedUrl(rawUrl))

        if (allowed) {
            val httpFactory = DefaultHttpDataSource.Factory()
                .setUserAgent(userAgent)
                .setConnectTimeoutMs(8_000)
                .setReadTimeoutMs(25_000)
                .setAllowCrossProtocolRedirects(false)

            val player = ExoPlayer.Builder(context)
                .setMediaSourceFactory(
                    DefaultMediaSourceFactory(context).setDataSourceFactory(httpFactory)
                )
                .build()
                .apply {
                    volume = 0f
                    setMediaItem(MediaItem.fromUri(Uri.parse(rawUrl)))
                    prepare()
                    seekTo((initialPosSec * 1000.0).toLong().coerceAtLeast(0L))
                    playWhenReady = desiredPlaying
                }

            val view = PlayerView(context).apply {
                useController = false
                resizeMode = AspectRatioFrameLayout.RESIZE_MODE_ZOOM
                layoutParams = FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
                this.player = player
            }

            videoPlayer = player
            playerView = view
            container.addView(view)
            lifecycleOwner.lifecycle.addObserver(lifecycleObserver)
            SeaowMediaService.controller().addListener(syncListener)
        }
    }

    override fun getView(): View = container

    override fun dispose() {
        if (disposed) return
        disposed = true
        mainHandler.removeCallbacksAndMessages(null)
        runCatching { lifecycleOwner.lifecycle.removeObserver(lifecycleObserver) }
        SeaowMediaService.controller().removeListener(syncListener)
        playerView?.player = null
        container.removeAllViews()
        playerView = null
        runCatching { videoPlayer?.release() }
        videoPlayer = null
    }
}
