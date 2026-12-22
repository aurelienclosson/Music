package com.seaow.music.media

import android.content.Context
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaRouter2
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceException
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.AndroidStoragePaths
import com.seaow.music.bridge.FfiMediaUrlKind
import com.seaow.music.bridge.RuntimeResolvedStream
import com.seaow.music.bridge.SeaowCoreBindings
import com.seaow.music.bridge.SeaowCoreBridge
import com.seaow.music.bridge.SeaowRuntimeGateway
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

/**
 * Native Media3 [ExoPlayer] playback engine owned by `SeaowMediaService`.
 *
 * Implements all 5 production playback guarantees:
 * 1. Wires real `.seao` v2 AEAD decryption key (`runtime.offlineVaultKey()`) into [SeaowSeaoDataSource].
 * 2. Drives a 250 ms main-thread progress ticker while playing/buffering to animate `PixelWaveScrubber`
 *    and keep synced lyrics locked to real playback timestamps.
 * 3. Forwards every `seekToSeconds()` / restart / repeat-one action directly to `exoPlayer.seekTo(ms)`.
 * 4. Resolves tracks lazily via `FfiSeaowRuntime.resolveAudioStream(id, quality)` (offline `.seao` v2
 *    first, else InnerTube `WEB_REMIX` <-> `ANDROID_VR` with per-stream `User-Agent`), handles
 *    `onPlayerError` failover via `notePlaybackFailure(id)`, and reports playback via
 *    `registerPlayback(pingUrl)` after 8 seconds of active playback.
 * 5. Enforces 100% hardware volume (`exoPlayer.volume = 1.0f`) and single clean `AudioFocus` ownership
 *    (`handleAudioFocus = true`, `handleAudioBecomingNoisy = true`).
 */
@UnstableApi
class SeaowExoPlayerEngine(
    private val context: Context,
    private val runtimeProvider: () -> SeaowRuntimeGateway?,
    val controller: SeaowNativePlayerController = SeaowNativePlayerController(),
    private val coreBridge: SeaowCoreBindings = SeaowCoreBridge
) {
    companion object {
        private const val TAG = "SeaowExoPlayer"
        private const val PROGRESS_TICK_MS = 250L
        private const val REGISTER_PLAYBACK_DELAY_MS = 8_000L
        private const val DEFAULT_USER_AGENT = "SeaowMusic/2.0 (Android; Media3)"
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private val engineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private val _stateFlow = MutableStateFlow(controller.snapshot)
    val stateFlow: StateFlow<SeaowPlayerSnapshot> = _stateFlow.asStateFlow()

    private val _playbackError = MutableStateFlow<String?>(null)
    val playbackError: StateFlow<String?> = _playbackError.asStateFlow()

    private var exoPlayer: ExoPlayer? = null
    private val dspController = SeaowAudioDspController()
    private var activeAudioSessionId: Int = C.AUDIO_SESSION_ID_UNSET
    private var audioDeviceCallback: AudioDeviceCallback? = null

    private var lastBusyPlaying: Boolean? = null
    private var lastBusyBuffering: Boolean? = null
    private var lastMediaTrackId: String? = null
    private var lastMediaCover: String? = null
    private var lastMediaPlaying: Boolean? = null
    private var lastMediaBuffering: Boolean? = null

    @Volatile private var activeStreamUserAgent: String = DEFAULT_USER_AGENT
    @Volatile private var syncingPlayWhenReady: Boolean = false
    private var activeTrackIdLoadingOrLoaded: String? = null
    private var activeTrackFailedOnce: Boolean = false
    private var activePingUrl: String? = null
    private var pingSentForTrackId: String? = null
    private var resolveJob: Job? = null
    private var progressTickerJob: Job? = null
    private var playbackPingJob: Job? = null
    private var prefetchNextJob: Job? = null
    private var prefetchedNextTrackId: String? = null

    var onPlaybackBusyChanged: ((playing: Boolean, buffering: Boolean) -> Unit)? = null
    var onMediaStateChanged: ((requireForeground: Boolean) -> Unit)? = null

    val playerOrNull: ExoPlayer? get() = exoPlayer

    private val controllerListener: (SeaowPlayerSnapshot) -> Unit = { next ->
        _stateFlow.value = next
        syncSnapshotToExoPlayer(next)
        if (next.playing != lastBusyPlaying || next.buffering != lastBusyBuffering) {
            lastBusyPlaying = next.playing
            lastBusyBuffering = next.buffering
            onPlaybackBusyChanged?.invoke(next.playing, next.buffering)
        }
        val mediaTrackId = next.currentTrack?.id
        val mediaCover = next.currentTrack?.cover
        if (mediaTrackId != lastMediaTrackId ||
            mediaCover != lastMediaCover ||
            next.playing != lastMediaPlaying ||
            next.buffering != lastMediaBuffering
        ) {
            lastMediaTrackId = mediaTrackId
            lastMediaCover = mediaCover
            lastMediaPlaying = next.playing
            lastMediaBuffering = next.buffering
            onMediaStateChanged?.invoke(next.playing || next.buffering)
        }
    }

    fun initialize(): ExoPlayer {
        exoPlayer?.let { return it }
        controller.addListener(controllerListener)
        controller.onSeekRequested = { seconds ->
            val targetMs = (seconds * 1000.0).toLong().coerceAtLeast(0L)
            exoPlayer?.let { player ->
                val wantPlay = controller.snapshot.playing && !controller.snapshot.isRemoteConnectActive
                syncingPlayWhenReady = true
                try {
                    player.seekTo(targetMs)
                    if (wantPlay && !player.playWhenReady) {
                        player.playWhenReady = true
                    }
                } finally {
                    syncingPlayWhenReady = false
                }
            }
        }

        val seaoFactory = SeaowSeaoDataSource.Factory(
            accountKeyProvider = { runtimeProvider()?.offlineVaultKey() },
            offlineRootProvider = { File(AndroidStoragePaths.offlineDir(context.filesDir), "tracks") },
            coreBridge = coreBridge
        )

        val routingDataSourceFactory = DataSource.Factory {
            val ua = activeStreamUserAgent.ifBlank { DEFAULT_USER_AGENT }
            val isBrowserUa = !ua.contains("com.google.android") && !ua.contains("Dalvik")
            val headers = if (isBrowserUa) {
                mapOf(
                    "Origin" to "https://music.youtube.com",
                    "Referer" to "https://music.youtube.com/"
                )
            } else {
                emptyMap()
            }
            val httpFactory = DefaultHttpDataSource.Factory()
                .setUserAgent(ua)
                .setDefaultRequestProperties(headers)
                .setConnectTimeoutMs(8_000)
                .setReadTimeoutMs(25_000)
                .setAllowCrossProtocolRedirects(false)
            RoutingSeaowDataSource(
                seaoDelegate = seaoFactory.createDataSource(),
                httpDelegate = httpFactory.createDataSource(),
                coreBridge = coreBridge
            )
        }

        val audioAttrs = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(
                /* minBufferMs = */ 30_000,
                /* maxBufferMs = */ 90_000,
                /* bufferForPlaybackMs = */ 1_500,
                /* bufferForPlaybackAfterRebufferMs = */ 3_000
            )
            .build()

        val player = ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(context).setDataSourceFactory(routingDataSourceFactory))
            .setLoadControl(loadControl)
            .setAudioAttributes(audioAttrs, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
            .apply {
                volume = SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME
                addListener(object : Player.Listener {
                    override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                        if (syncingPlayWhenReady || controller.snapshot.isRemoteConnectActive) {
                            return
                        }
                        if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) {
                            return
                        }
                        // Only mirror genuine external play/pause transitions (audio focus loss,
                        // headset unplug, lockscreen/Bluetooth MediaSession commands) into state.
                        if (playWhenReady != controller.snapshot.playing) {
                            if (playWhenReady) controller.play() else controller.pause()
                        }
                        onMediaStateChanged?.invoke(playWhenReady)
                    }

                    override fun onIsPlayingChanged(isPlaying: Boolean) {
                        // Never call controller.pause() here: ExoPlayer sets isPlaying=false during
                        // every seek, buffer stall, and track switch while playWhenReady stays true.
                        if (isPlaying) {
                            startProgressTicker()
                            schedulePlaybackPingIfNeeded()
                        } else {
                            cancelPlaybackPing()
                            if (playbackState != Player.STATE_BUFFERING) stopProgressTicker()
                        }
                        onMediaStateChanged?.invoke(isPlaying || playWhenReady)
                    }

                    override fun onPlaybackStateChanged(playbackState: Int) {
                        val buffering = playbackState == Player.STATE_BUFFERING
                        val durSec = if (duration != C.TIME_UNSET && duration > 0L) duration / 1000.0 else 0.0
                        val posSec = currentPosition.coerceAtLeast(0L) / 1000.0
                        controller.updatePlaybackProgress(posSec, durSec, buffering = buffering)
                        if (buffering || isPlaying) startProgressTicker() else stopProgressTicker()
                        if (playbackState == Player.STATE_READY) {
                            _playbackError.value = null
                            if (controller.snapshot.playing &&
                                !controller.snapshot.isRemoteConnectActive &&
                                !playWhenReady
                            ) {
                                syncingPlayWhenReady = true
                                try {
                                    playWhenReady = true
                                } finally {
                                    syncingPlayWhenReady = false
                                }
                            }
                            onMediaStateChanged?.invoke(playWhenReady)
                        } else if (playbackState == Player.STATE_ENDED) {
                            stopProgressTicker()
                            controller.next(autoTriggered = true)
                        }
                    }

                    override fun onPlayerError(error: PlaybackException) {
                        val failedTrack = controller.snapshot.currentTrack ?: return
                        Log.w(TAG, "ExoPlayer error on ${failedTrack.id}: ${error.errorCodeName} ${error.message}")
                        runtimeProvider()?.notePlaybackFailure(failedTrack.id)
                        if (!activeTrackFailedOnce) {
                            activeTrackFailedOnce = true
                            resolveAndPrepareTrack(failedTrack, forceResolve = true)
                        } else {
                            controller.setBuffering(false)
                            controller.pause()
                            _playbackError.value = "Lecture impossible pour ${failedTrack.title}"
                        }
                    }

                    override fun onAudioSessionIdChanged(audioSessionId: Int) {
                        if (audioSessionId != C.AUDIO_SESSION_ID_UNSET && audioSessionId != activeAudioSessionId) {
                            activeAudioSessionId = audioSessionId
                            dspController.sync(audioSessionId, controller.snapshot.eqBands, controller.snapshot.loudnessGain)
                        }
                    }
                })
            }

        exoPlayer = player
        registerAudioOutputObserver()
        refreshAudioOutputs()
        return player
    }

    fun clearPlaybackError() {
        _playbackError.value = null
    }

    fun setPreferredAudioDevice(device: AudioDeviceInfo?) {
        runCatching {
            exoPlayer?.setPreferredAudioDevice(device)
        }
    }

    fun selectAudioOutputOrShowSystemSwitcher(outputId: String) {
        controller.selectLocalAudioOutput(outputId)
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            runCatching { MediaRouter2.getInstance(context).showSystemOutputSwitcher() }
            return
        }
        val sinks = audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val matched = sinks.firstOrNull { "sink_${it.id}" == outputId || outputId.endsWith("-${it.id}") }
        if (matched != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            if (matched.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER) {
                runCatching { audioManager.clearCommunicationDevice() }
            }
        }
    }

    fun refreshAudioOutputs() {
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        val sinks = audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val discovered = ArrayList<AudioOutputDevice>()
        var hasBluetooth = false
        var hasWired = false
        for (info in sinks) {
            if (!info.isSink) continue
            val kind = when (info.type) {
                AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, 26, 27, 30 -> AudioOutputKind.BLUETOOTH
                AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                AudioDeviceInfo.TYPE_WIRED_HEADSET,
                AudioDeviceInfo.TYPE_USB_HEADSET,
                AudioDeviceInfo.TYPE_USB_DEVICE -> AudioOutputKind.WIRED
                else -> null
            } ?: continue
            if (kind == AudioOutputKind.BLUETOOTH) hasBluetooth = true
            if (kind == AudioOutputKind.WIRED) hasWired = true
            val label = info.productName?.toString()?.trim()?.takeIf { it.isNotEmpty() }
                ?: if (kind == AudioOutputKind.BLUETOOTH) "Audio Bluetooth" else "Casque filaire"
            discovered.add(
                AudioOutputDevice(
                    id = "android-${kind.wireKind}-${info.id}",
                    name = label,
                    kind = kind,
                    active = kind == AudioOutputKind.BLUETOOTH || (!hasBluetooth && kind == AudioOutputKind.WIRED)
                )
            )
        }
        discovered.add(
            AudioOutputDevice(
                id = "android-speaker",
                name = "Ce téléphone",
                kind = AudioOutputKind.SPEAKER,
                active = !hasBluetooth && !hasWired
            )
        )
        controller.updateLocalAudioOutputs(discovered)
    }

    fun stopForTaskRemoved() {
        resolveJob?.cancel()
        resolveJob = null
        prefetchNextJob?.cancel()
        prefetchNextJob = null
        prefetchedNextTrackId = null
        stopProgressTicker()
        cancelPlaybackPing()
        activeTrackIdLoadingOrLoaded = null
        activePingUrl = null
        pingSentForTrackId = null
        controller.setQueue(emptyList(), 0, autoPlay = false)
        runCatching {
            exoPlayer?.playWhenReady = false
            exoPlayer?.stop()
            exoPlayer?.clearMediaItems()
        }
    }

    fun release() {
        resolveJob?.cancel()
        prefetchNextJob?.cancel()
        prefetchNextJob = null
        prefetchedNextTrackId = null
        progressTickerJob?.cancel()
        playbackPingJob?.cancel()
        engineScope.cancel()
        controller.removeListener(controllerListener)
        controller.onSeekRequested = null
        unregisterAudioOutputObserver()
        dspController.release()
        activeAudioSessionId = C.AUDIO_SESSION_ID_UNSET
        lastBusyPlaying = null
        lastBusyBuffering = null
        lastMediaTrackId = null
        lastMediaCover = null
        lastMediaPlaying = null
        lastMediaBuffering = null
        exoPlayer?.release()
        exoPlayer = null
    }

    private fun syncSnapshotToExoPlayer(state: SeaowPlayerSnapshot) {
        val player = exoPlayer ?: return
        if (player.volume != SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME) {
            player.volume = SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME
        }
        val current = state.currentTrack
        if (current != null) {
            val sameTrack = activeTrackIdLoadingOrLoaded == current.id
            val needsInitialOrRetryLoad = !sameTrack ||
                (state.playing &&
                    resolveJob?.isActive != true &&
                    player.currentMediaItem?.mediaId != current.id)
            if (needsInitialOrRetryLoad) {
                activeTrackFailedOnce = false
                pingSentForTrackId = null
                activePingUrl = null
                cancelPlaybackPing()
                if (state.playing || !current.offlineSeaoPath.isNullOrBlank() || !current.streamUrl.isNullOrBlank()) {
                    resolveAndPrepareTrack(current, forceResolve = false)
                }
            } else if (state.playing) { scheduleNextTrackPrefetch(current.id) }
        } else {
            activeTrackIdLoadingOrLoaded = null
            resolveJob?.cancel()
            stopProgressTicker()
            cancelPlaybackPing()
            syncingPlayWhenReady = true
            try {
                player.playWhenReady = false
                player.stop()
                player.clearMediaItems()
            } finally {
                syncingPlayWhenReady = false
            }
        }

        if (state.isRemoteConnectActive) {
            if (player.isPlaying || player.playWhenReady) {
                syncingPlayWhenReady = true
                try {
                    player.pause()
                } finally {
                    syncingPlayWhenReady = false
                }
            }
        } else if (current != null && player.currentMediaItem?.mediaId == current.id) {
            syncingPlayWhenReady = true
            try {
                if (state.playing && player.playbackState == Player.STATE_ENDED) {
                    player.seekTo(0L)
                } else if (state.playing && player.playbackState == Player.STATE_IDLE) {
                    player.prepare()
                }
                if (state.playing != player.playWhenReady) {
                    player.playWhenReady = state.playing
                }
            } finally {
                syncingPlayWhenReady = false
            }
        }

        val sessionId = if (activeAudioSessionId != C.AUDIO_SESSION_ID_UNSET) {
            activeAudioSessionId
        } else if (player.audioSessionId != C.AUDIO_SESSION_ID_UNSET) {
            activeAudioSessionId = player.audioSessionId
            activeAudioSessionId
        } else {
            C.AUDIO_SESSION_ID_UNSET
        }
        if (sessionId != C.AUDIO_SESSION_ID_UNSET) {
            dspController.sync(sessionId, state.eqBands, state.loudnessGain)
        }
    }

    private fun resolveAndPrepareTrack(track: NativePlayerTrack, forceResolve: Boolean) {
        activeTrackIdLoadingOrLoaded = track.id
        resolveJob?.cancel()
        val player = exoPlayer ?: return
        controller.setBuffering(true)
        _playbackError.value = null

        val offlinePath = track.offlineSeaoPath?.takeIf { !forceResolve && File(it).isFile }
        if (offlinePath != null) {
            prepareMediaItem(player, track, Uri.fromFile(File(offlinePath)), DEFAULT_USER_AGENT, null)
            return
        }

        val preResolvedUrl = track.streamUrl?.takeIf { !forceResolve && it.isNotBlank() }
        if (preResolvedUrl != null) {
            prepareMediaItem(player, track, Uri.parse(preResolvedUrl), DEFAULT_USER_AGENT, null)
            return
        }

        val quality = controller.snapshot.audioSettings.quality
        resolveJob = engineScope.launch {
            val resolvedResult = withContext(Dispatchers.IO) {
                runCatching {
                    val rt = runtimeProvider() ?: error("runtime_not_initialized")
                    rt.resolveAudioStream(track.id, quality)
                }
            }
            if (controller.snapshot.currentTrack?.id != track.id) return@launch
            resolvedResult.onSuccess { resolved ->
                applyResolvedStream(player, track, resolved)
            }.onFailure { err ->
                Log.w(TAG, "Stream resolution failed for ${track.id}: ${err.message}")
                controller.setBuffering(false)
                controller.pause()
                _playbackError.value = err.message ?: "Impossible de charger le flux audio"
            }
        }
    }

    private fun applyResolvedStream(
        player: ExoPlayer,
        track: NativePlayerTrack,
        resolved: RuntimeResolvedStream
    ) {
        val uri = when {
            resolved.isOffline && !resolved.offlineSeaoPath.isNullOrBlank() ->
                Uri.fromFile(File(resolved.offlineSeaoPath))
            !resolved.url.isNullOrBlank() -> Uri.parse(resolved.url)
            else -> null
        }
        if (uri == null) {
            controller.setBuffering(false)
            controller.pause()
            _playbackError.value = "Flux audio indisponible"
            return
        }
        val ua = resolved.userAgent?.takeIf { it.isNotBlank() } ?: DEFAULT_USER_AGENT
        prepareMediaItem(player, track, uri, ua, resolved.pingUrl)
    }

    private fun prepareMediaItem(
        player: ExoPlayer,
        track: NativePlayerTrack,
        uri: Uri,
        userAgent: String,
        pingUrl: String?
    ) {
        activeStreamUserAgent = userAgent
        activePingUrl = pingUrl
        val metadataBuilder = MediaMetadata.Builder()
            .setTitle(track.title)
            .setArtist(track.artist)
            .setDisplayTitle(track.title)
            .setSubtitle(track.artist)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .setIsPlayable(true)
            .setIsBrowsable(false)
        if (track.album.isNotBlank()) {
            metadataBuilder.setAlbumTitle(track.album)
        }
        AndroidArtworkPolicy.upgradeCoverUrlHiRes(track.cover)?.let {
            metadataBuilder.setArtworkUri(Uri.parse(it))
        }
        val item = MediaItem.Builder()
            .setMediaId(track.id)
            .setUri(uri)
            .setMediaMetadata(metadataBuilder.build())
            .build()
        val wantPlay = controller.snapshot.playing && !controller.snapshot.isRemoteConnectActive
        syncingPlayWhenReady = true
        try {
            player.setMediaItem(item)
            player.prepare()
            player.playWhenReady = wantPlay
        } finally {
            syncingPlayWhenReady = false
        }
        if (wantPlay) startProgressTicker()
        onMediaStateChanged?.invoke(wantPlay)
    }

    private fun startProgressTicker() {
        if (progressTickerJob?.isActive == true) return
        progressTickerJob = engineScope.launch {
            while (isActive) {
                val p = exoPlayer ?: break
                val durSec = if (p.duration != C.TIME_UNSET && p.duration > 0L) p.duration / 1000.0 else 0.0
                val posSec = p.currentPosition.coerceAtLeast(0L) / 1000.0
                val buffering = p.playbackState == Player.STATE_BUFFERING
                controller.updatePlaybackProgress(posSec, durSec, buffering = buffering)
                if (!p.isPlaying && !buffering) break
                delay(PROGRESS_TICK_MS)
            }
        }
    }

    private fun stopProgressTicker() {
        progressTickerJob?.cancel()
        progressTickerJob = null
    }

    private fun schedulePlaybackPingIfNeeded() {
        val trackId = controller.snapshot.currentTrack?.id ?: return
        scheduleNextTrackPrefetch(trackId)
        val pingUrl = activePingUrl?.takeIf { it.isNotBlank() } ?: return
        if (pingSentForTrackId == trackId || playbackPingJob?.isActive == true) return
        playbackPingJob = engineScope.launch {
            delay(REGISTER_PLAYBACK_DELAY_MS)
            val p = exoPlayer ?: return@launch
            if (!p.isPlaying || controller.snapshot.currentTrack?.id != trackId) return@launch
            pingSentForTrackId = trackId
            withContext(Dispatchers.IO) {
                runCatching { runtimeProvider()?.registerPlayback(pingUrl) }
            }
        }
    }

    private fun scheduleNextTrackPrefetch(currentTrackId: String) {
        val snap = controller.snapshot
        if (snap.queue.size <= 1) return
        val nextIdx = (snap.currentIndex + 1).takeIf { it < snap.queue.size } ?: return
        val nextTrack = snap.queue[nextIdx]
        if (nextTrack.id == currentTrackId || !nextTrack.offlineSeaoPath.isNullOrBlank()) return
        if (prefetchedNextTrackId == nextTrack.id) return
        prefetchedNextTrackId = nextTrack.id
        prefetchNextJob?.cancel()
        val quality = snap.audioSettings.quality
        prefetchNextJob = engineScope.launch {
            delay(2_000L)
            if (controller.snapshot.currentTrack?.id != currentTrackId) return@launch
            withContext(Dispatchers.IO) {
                runCatching { runtimeProvider()?.resolveAudioStream(nextTrack.id, quality) }
            }
        }
    }

    private fun cancelPlaybackPing() {
        playbackPingJob?.cancel()
        playbackPingJob = null
    }

    private fun registerAudioOutputObserver() {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        val cb = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) = refreshAudioOutputs()
            override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) = refreshAudioOutputs()
        }
        audioDeviceCallback = cb
        am.registerAudioDeviceCallback(cb, mainHandler)
    }

    private fun unregisterAudioOutputObserver() {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        audioDeviceCallback?.let { am.unregisterAudioDeviceCallback(it) }
        audioDeviceCallback = null
    }

    private class RoutingSeaowDataSource(
        private val seaoDelegate: DataSource,
        private val httpDelegate: DataSource,
        private val coreBridge: SeaowCoreBindings
    ) : DataSource {
        private var current: DataSource? = null

        override fun addTransferListener(transferListener: TransferListener) {
            seaoDelegate.addTransferListener(transferListener)
            httpDelegate.addTransferListener(transferListener)
        }

        @Throws(IOException::class)
        override fun open(dataSpec: DataSpec): Long {
            val uri = dataSpec.uri
            val target = if (SeaowSeaoDataSource.isSeaoUri(uri)) {
                seaoDelegate
            } else {
                if (!coreBridge.ffiIsAllowedMediaUrl(uri.toString(), FfiMediaUrlKind.STREAM)) {
                    throw DataSourceException(
                        IOException("Blocked untrusted media stream origin"),
                        PlaybackException.ERROR_CODE_IO_CLEARTEXT_NOT_PERMITTED
                    )
                }
                httpDelegate
            }
            current = target
            return target.open(dataSpec)
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            current?.read(buffer, offset, length) ?: C.RESULT_END_OF_INPUT

        override fun getUri(): Uri? = current?.uri

        override fun close() {
            try {
                current?.close()
            } finally {
                current = null
            }
        }
    }
}
