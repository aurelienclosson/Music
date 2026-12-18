package com.seaow.music.media

import android.content.Context
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaRouter2
import android.media.audiofx.DynamicsProcessing
import android.media.audiofx.Equalizer
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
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
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaSession
import com.seaow.music.AndroidStoragePaths
import com.seaow.music.bridge.FfiEqBand
import com.seaow.music.bridge.FfiLoudnessGain
import com.seaow.music.bridge.FfiMediaUrlKind
import com.seaow.music.bridge.SeaowCoreBindings
import com.seaow.music.bridge.SeaowCoreBridge
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.File
import java.io.IOException

/**
 * Native Media3 [ExoPlayer] + [MediaSession] playback engine for Seaow Music Tier B.
 *
 * Bridges [SeaowNativePlayerController] and [SeaowCoreBridge] to Android's native media stack:
 * - Routes offline `.seao` v2 tracks through [SeaowSeaoDataSource] (64 KiB RAM-only AEAD chunks)
 *   and HTTPS streams through an SSRF-allowlisted [DefaultHttpDataSource] (`ffiIsAllowedMediaUrl`).
 * - Synchronizes the 10-band equalizer (`31 Hz .. 16 kHz`) and anti-clipping limiter to Android's
 *   hardware/DSP session ([DynamicsProcessing] on API 28+, [Equalizer] fallback on API 26–27).
 * - Enforces **100% hardware volume** (`exoPlayer.volume = 1.0f` — zero software volume override!)
 *   and live Bluetooth/wired/speaker discovery (`SORTIE AUDIO` vs `AUTRES APPAREILS`).
 */
@UnstableApi
class SeaowExoPlayerEngine(
    private val context: Context,
    val controller: SeaowNativePlayerController = SeaowNativePlayerController(),
    private val accountKeyProvider: () -> ByteArray? = { null },
    private val coreBridge: SeaowCoreBindings = SeaowCoreBridge
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val _stateFlow = MutableStateFlow(controller.snapshot)
    val stateFlow: StateFlow<SeaowPlayerSnapshot> = _stateFlow.asStateFlow()

    private var exoPlayer: ExoPlayer? = null
    private var mediaSession: MediaSession? = null
    private var dynamicsProcessing: DynamicsProcessing? = null
    private var fallbackEqualizer: Equalizer? = null
    private var activeAudioSessionId: Int = C.AUDIO_SESSION_ID_UNSET
    private var audioDeviceCallback: AudioDeviceCallback? = null

    private val controllerListener: (SeaowPlayerSnapshot) -> Unit = { next ->
        _stateFlow.value = next
        syncSnapshotToExoPlayer(next)
    }

    fun initialize() {
        if (exoPlayer != null) return
        controller.addListener(controllerListener)

        val seaoFactory = SeaowSeaoDataSource.Factory(
            accountKeyProvider = accountKeyProvider,
            offlineRootProvider = { AndroidStoragePaths.offlineDir(context.filesDir) },
            coreBridge = coreBridge
        )
        val httpFactory = DefaultHttpDataSource.Factory()
            .setUserAgent("SeaowMusic/1.0 (Android; Media3)")
            .setConnectTimeoutMs(8_000)
            .setReadTimeoutMs(25_000)
            .setAllowCrossProtocolRedirects(false)

        val routingDataSourceFactory = DataSource.Factory {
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

        val player = ExoPlayer.Builder(context)
            .setMediaSourceFactory(DefaultMediaSourceFactory(context).setDataSourceFactory(routingDataSourceFactory))
            .setAudioAttributes(audioAttrs, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            .build()
            .apply {
                // Critical Android invariant: hardware STREAM_MUSIC buttons own 100% of volume attenuation.
                volume = SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME
                addListener(object : Player.Listener {
                    override fun onIsPlayingChanged(isPlaying: Boolean) {
                        if (isPlaying != controller.snapshot.playing && !controller.snapshot.isRemoteConnectActive) {
                            if (isPlaying) controller.play() else controller.pause()
                        }
                    }

                    override fun onPlaybackStateChanged(playbackState: Int) {
                        val buffering = playbackState == Player.STATE_BUFFERING
                        val durSec = if (duration != C.TIME_UNSET && duration > 0L) duration / 1000.0 else 0.0
                        val posSec = currentPosition.coerceAtLeast(0L) / 1000.0
                        controller.updatePlaybackProgress(posSec, durSec, buffering = buffering)
                        if (playbackState == Player.STATE_ENDED) {
                            controller.next(autoTriggered = true)
                        }
                    }

                    override fun onAudioSessionIdChanged(audioSessionId: Int) {
                        if (audioSessionId != C.AUDIO_SESSION_ID_UNSET && audioSessionId != activeAudioSessionId) {
                            activeAudioSessionId = audioSessionId
                            attachDspEffects(audioSessionId, controller.snapshot.eqBands, controller.snapshot.loudnessGain)
                        }
                    }
                })
            }

        exoPlayer = player
        mediaSession = MediaSession.Builder(context, player)
            .setId("seaow_tierb_session")
            .build()

        registerAudioOutputObserver()
        refreshAudioOutputs()
    }

    fun selectAudioOutputOrShowSystemSwitcher(outputId: String) {
        controller.selectLocalAudioOutput(outputId)
        val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            runCatching {
                MediaRouter2.getInstance(context).showSystemOutputSwitcher()
            }
            return
        }
        val sinks = audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val matched = sinks.firstOrNull { "sink_${it.id}" == outputId }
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
                AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
                26, // TYPE_BLE_HEADSET
                27, // TYPE_BLE_SPEAKER
                30  // TYPE_BLE_BROADCAST
                -> AudioOutputKind.BLUETOOTH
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
                    id = "sink_${info.id}",
                    name = label,
                    kind = kind,
                    active = kind == AudioOutputKind.BLUETOOTH || (!hasBluetooth && kind == AudioOutputKind.WIRED)
                )
            )
        }

        discovered.add(
            AudioOutputDevice(
                id = "speaker",
                name = "Ce téléphone",
                kind = AudioOutputKind.SPEAKER,
                active = !hasBluetooth && !hasWired
            )
        )
        controller.updateLocalAudioOutputs(discovered)
    }

    fun release() {
        controller.removeListener(controllerListener)
        unregisterAudioOutputObserver()
        releaseDspEffects()
        mediaSession?.release()
        mediaSession = null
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
            val loadedId = player.currentMediaItem?.mediaId
            if (loadedId != current.id) {
                val uri = when {
                    !current.offlineSeaoPath.isNullOrBlank() -> Uri.fromFile(File(current.offlineSeaoPath))
                    !current.streamUrl.isNullOrBlank() -> Uri.parse(current.streamUrl)
                    else -> null
                }
                if (uri != null) {
                    val item = MediaItem.Builder()
                        .setMediaId(current.id)
                        .setUri(uri)
                        .setMediaMetadata(
                            MediaMetadata.Builder()
                                .setTitle(current.title)
                                .setArtist(current.artist)
                                .setAlbumTitle(current.album)
                                .setArtworkUri(current.cover?.let(Uri::parse))
                                .build()
                        )
                        .build()
                    player.setMediaItem(item)
                    player.prepare()
                }
            }
        }
        if (state.isRemoteConnectActive) {
            if (player.isPlaying) player.pause()
        } else if (state.playing != player.isPlaying && player.mediaItemCount > 0) {
            if (state.playing) player.play() else player.pause()
        }

        if (activeAudioSessionId != C.AUDIO_SESSION_ID_UNSET) {
            applyEqGainsToAttachedDsp(state.eqBands, state.loudnessGain)
        }
    }

    private fun attachDspEffects(sessionId: Int, bands: List<FfiEqBand>, loudness: FfiLoudnessGain) {
        releaseDspEffects()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            runCatching {
                val config = DynamicsProcessing.Config.Builder(
                    DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION,
                    /* channelCount = */ 2,
                    /* preEqInUse = */ false,
                    /* preEqBandCount = */ 0,
                    /* mbcInUse = */ false,
                    /* mbcBandCount = */ 0,
                    /* postEqInUse = */ true,
                    /* postEqBandCount = */ 10,
                    /* limiterInUse = */ true
                ).build()
                val dp = DynamicsProcessing(0, sessionId, config)
                dp.enabled = true
                dynamicsProcessing = dp
                applyEqGainsToAttachedDsp(bands, loudness)
                return
            }
        }
        runCatching {
            val eq = Equalizer(0, sessionId)
            eq.enabled = true
            fallbackEqualizer = eq
            applyEqGainsToAttachedDsp(bands, loudness)
        }
    }

    private fun applyEqGainsToAttachedDsp(bands: List<FfiEqBand>, loudness: FfiLoudnessGain) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val dp = dynamicsProcessing
            if (dp != null) {
                runCatching {
                    for (band in bands) {
                        val idx = band.index.toInt()
                        if (idx in 0 until 10) {
                            val stage = DynamicsProcessing.EqBand(
                                /* enabled = */ true,
                                /* cutoffFrequency = */ band.centerHz.toFloat() * 1.414f,
                                /* gain = */ band.gainDb.toFloat()
                            )
                            dp.setPostEqBandAllChannelsTo(idx, stage)
                        }
                    }
                    val limiter = DynamicsProcessing.Limiter(
                        /* inUse = */ true,
                        /* enabled = */ loudness.limiterActive,
                        /* linkGroup = */ 0,
                        /* attackTime = */ 1.5f,
                        /* releaseTime = */ 60f,
                        /* ratio = */ 10f,
                        /* threshold = */ loudness.truePeakCeilingDb.toFloat().coerceIn(-6f, 0f),
                        /* postGain = */ loudness.gainDb.toFloat().coerceIn(-12f, 12f)
                    )
                    dp.setLimiterAllChannelsTo(limiter)
                }
                return
            }
        }
        val eq = fallbackEqualizer ?: return
        runCatching {
            val count = eq.numberOfBands.toInt()
            val range = eq.bandLevelRange
            val minMb = range.getOrNull(0)?.toInt() ?: -1200
            val maxMb = range.getOrNull(1)?.toInt() ?: 1200
            for (b in 0 until count) {
                val centerHz = (eq.getCenterFreq(b.toShort()) / 1000).coerceAtLeast(1)
                val nearest = bands.minByOrNull { kotlin.math.abs(it.centerHz.toInt() - centerHz) }
                val level = (nearest?.millibels ?: 0).coerceIn(minMb, maxMb).toShort()
                eq.setBandLevel(b.toShort(), level)
            }
        }
    }

    private fun releaseDspEffects() {
        runCatching { dynamicsProcessing?.release() }
        dynamicsProcessing = null
        runCatching { fallbackEqualizer?.release() }
        fallbackEqualizer = null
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
