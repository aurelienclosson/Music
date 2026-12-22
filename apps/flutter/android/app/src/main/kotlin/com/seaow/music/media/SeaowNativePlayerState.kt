package com.seaow.music.media

import com.seaow.music.AndroidMediaPolicy
import com.seaow.music.bridge.FfiAudioSettings
import com.seaow.music.bridge.FfiConnectCommandEnvelope
import com.seaow.music.bridge.FfiConnectTrack
import com.seaow.music.bridge.FfiEqBand
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiException
import com.seaow.music.bridge.FfiLoudnessGain
import com.seaow.music.bridge.FfiSeaoContainerInfo
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.bridge.SeaowCoreBindings
import com.seaow.music.bridge.SeaowCoreBridge

/**
 * Pure-Kotlin native player state machine, 10-band EQ synchronization, output routing model
 * (**`SORTIE AUDIO`** vs **`AUTRES APPAREILS`**), hardware media-button integration, and 64 KiB
 * `.seao` v2 RAM-only chunked reader for Seaow Music Pure Native Android.
 *
 * Invariants:
 * - **100% Hardware Volume**: [SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME] (`1.0f`) is constant;
 *   software volume overrides are forbidden on Android so `STREAM_MUSIC` hardware buttons stay
 *   authoritative.
 * - **Output Ordering (`SORTIE AUDIO`)**: Bluetooth sinks always sort ahead of wired headsets and
 *   the built-in phone speaker.
 * - **Spotify-Connect Style Remote Mode (`AUTRES APPAREILS`)**: One-tap remote transfer pauses
 *   local playback immediately without mutating the local queue.
 * - **RAM-Only `.seao` v2 Streaming**: [SeaoChunkedStreamWindow] decrypts 64 KiB AEAD chunks via
 *   [SeaowCoreBindings.ffiDecryptSeaoV2Range] and zeroes sensitive buffers on [SeaoChunkedStreamWindow.close].
 */
enum class NativeRepeatMode(val wireName: String) {
    OFF("off"),
    ALL("all"),
    ONE("one");

    fun next(): NativeRepeatMode = when (this) {
        OFF -> ALL
        ALL -> ONE
        ONE -> OFF
    }
}

enum class NativeShuffleMode(val wireName: String) {
    OFF("off"),
    STANDARD("shuffle"),
    SMART("smart");

    fun next(): NativeShuffleMode = when (this) {
        OFF -> STANDARD
        STANDARD -> SMART
        SMART -> OFF
    }
}

enum class AudioOutputKind(val priorityRank: Int, val wireKind: String) {
    BLUETOOTH(0, "bluetooth"),
    WIRED(1, "wired"),
    SPEAKER(2, "speaker")
}

data class AudioOutputDevice(
    val id: String,
    val name: String,
    val kind: AudioOutputKind,
    val active: Boolean
)

data class ConnectRemoteDevice(
    val deviceId: String,
    val deviceName: String,
    val platform: String,
    val online: Boolean,
    val outputName: String = "",
    val active: Boolean = false
)

data class NativePlayerTrack(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val cover: String? = null,
    val durationSeconds: Int = 0,
    val hue: Float = 345f,
    val streamUrl: String? = null,
    val offlineSeaoPath: String? = null,
    val isLiked: Boolean = false,
    val isInPlaylist: Boolean = false,
    val artistId: String? = null,
    val albumId: String? = null,
    val setVideoId: String? = null,
    val hasVideoClip: Boolean = false
) {
    val isDownloadedOffline: Boolean get() = !offlineSeaoPath.isNullOrBlank()
}

data class SeaowPlayerSnapshot(
    val queue: List<NativePlayerTrack> = emptyList(),
    val currentIndex: Int = 0,
    val playing: Boolean = false,
    val buffering: Boolean = false,
    val positionSeconds: Double = 0.0,
    val durationSeconds: Double = 0.0,
    val repeatMode: NativeRepeatMode = NativeRepeatMode.OFF,
    val shuffleMode: NativeShuffleMode = NativeShuffleMode.OFF,
    val focusMode: Boolean = false,
    val audioSettings: FfiAudioSettings = FfiAudioSettings(
        bandsDb = List(10) { 0.0 },
        crossfade = false,
        crossfadeSeconds = 5u,
        quality = FfiStreamQuality.HIGH,
        normalize = false
    ),
    val eqBands: List<FfiEqBand> = emptyList(),
    val loudnessGain: FfiLoudnessGain = FfiLoudnessGain(
        targetLufs = -14.0,
        truePeakCeilingDb = 0.0,
        gainDb = 0.0,
        linearGain = 1.0,
        limiterActive = false
    ),
    val activePresetId: FfiEqPresetId? = FfiEqPresetId.FLAT,
    val localOutputs: List<AudioOutputDevice> = listOf(
        AudioOutputDevice("speaker", "Ce téléphone", AudioOutputKind.SPEAKER, active = true)
    ),
    val remoteDevices: List<ConnectRemoteDevice> = emptyList(),
    val activeRemoteDeviceId: String? = null,
    val lastConnectCommandJson: String? = null
) {
    companion object {
        /** Unity gain enforced on Android ExoPlayer so hardware volume buttons own 100% of attenuation. */
        const val UNITY_PLAYER_VOLUME: Float = 1.0f
    }

    val playerVolumeMultiplier: Float get() = UNITY_PLAYER_VOLUME
    val currentTrack: NativePlayerTrack? get() = queue.getOrNull(currentIndex)
    val upNextTracks: List<NativePlayerTrack>
        get() = if (currentIndex + 1 < queue.size) queue.subList(currentIndex + 1, queue.size) else emptyList()

    val isRemoteConnectActive: Boolean get() = !activeRemoteDeviceId.isNullOrBlank()

    /** `SORTIE AUDIO`: Bluetooth sinks sorted strictly before wired headsets and built-in speaker. */
    val sortedAudioOutputs: List<AudioOutputDevice>
        get() = localOutputs.sortedWith(
            compareBy<AudioOutputDevice> { it.kind.priorityRank }.thenByDescending { it.active }
        )

    val activeOutputLabel: String
        get() {
            if (isRemoteConnectActive) {
                val remote = remoteDevices.firstOrNull { it.deviceId == activeRemoteDeviceId }
                if (remote != null) return remote.deviceName
            }
            return sortedAudioOutputs.firstOrNull { it.active }?.name ?: "Ce téléphone"
        }

    val activeOutputKind: String
        get() {
            if (isRemoteConnectActive) {
                return remoteDevices.firstOrNull { it.deviceId == activeRemoteDeviceId }?.platform ?: "desktop"
            }
            return sortedAudioOutputs.firstOrNull { it.active }?.kind?.wireKind ?: "speaker"
        }
}

class SeaowNativePlayerController(
    private val coreBridge: SeaowCoreBindings = SeaowCoreBridge
) {
    private val listeners = ArrayList<(SeaowPlayerSnapshot) -> Unit>()

    /** Invoked synchronously whenever the user or transport explicitly seeks (including restart/repeat-one). */
    var onSeekRequested: ((Double) -> Unit)? = null

    /** Invoked on track transitions so TasteEngine can classify Completed / LateSkip / FastSkip / Replayed. */
    var onTrackTransition: ((previous: NativePlayerTrack, listenedSec: Double, completedNaturally: Boolean, isReplay: Boolean) -> Unit)? = null

    /** Invoked whenever Connect emits a wire command envelope to be sent over the live WebSocket. */
    var onConnectCommandReady: ((String) -> Unit)? = null

    private var unshuffledQueue: List<NativePlayerTrack> = emptyList()

    var snapshot: SeaowPlayerSnapshot = buildInitialSnapshot()
        private set

    private fun buildInitialSnapshot(): SeaowPlayerSnapshot {
        val defaultSettings = FfiAudioSettings(
            bandsDb = coreBridge.ffiEqPresetGains(FfiEqPresetId.FLAT),
            crossfade = false,
            crossfadeSeconds = 5u,
            quality = FfiStreamQuality.HIGH,
            normalize = false
        )
        return recomputeDsp(SeaowPlayerSnapshot(audioSettings = defaultSettings), FfiEqPresetId.FLAT)
    }

    fun addListener(listener: (SeaowPlayerSnapshot) -> Unit) {
        listeners.add(listener)
    }

    fun removeListener(listener: (SeaowPlayerSnapshot) -> Unit) {
        listeners.remove(listener)
    }

    private fun publish(next: SeaowPlayerSnapshot) {
        snapshot = next
        listeners.toList().forEach { it(next) }
    }

    // --- Queue & Transport Controls ---

    fun setQueue(
        tracks: List<NativePlayerTrack>,
        startIndex: Int = 0,
        autoPlay: Boolean = true,
        shuffleMode: NativeShuffleMode? = null
    ) {
        val effectiveShuffle = shuffleMode ?: snapshot.shuffleMode
        if (tracks.isEmpty()) {
            unshuffledQueue = emptyList()
            publish(snapshot.copy(queue = emptyList(), currentIndex = 0, playing = false, buffering = false, positionSeconds = 0.0, durationSeconds = 0.0, shuffleMode = effectiveShuffle))
            return
        }
        if (effectiveShuffle == NativeShuffleMode.OFF || !SeaowQueueShuffle.hasSameTrackMultiset(unshuffledQueue, tracks)) {
            unshuffledQueue = tracks.toList()
        }
        val safeIdx = startIndex.coerceIn(0, tracks.lastIndex)
        val active = tracks[safeIdx]
        publish(
            snapshot.copy(
                queue = tracks,
                currentIndex = safeIdx,
                playing = autoPlay && !snapshot.isRemoteConnectActive,
                buffering = autoPlay && !snapshot.isRemoteConnectActive,
                positionSeconds = 0.0,
                durationSeconds = active.durationSeconds.coerceAtLeast(0).toDouble(),
                shuffleMode = effectiveShuffle
            )
        )
    }

    fun playTrackAt(
        index: Int,
        completedNaturally: Boolean = false,
        updatedQueue: List<NativePlayerTrack>? = null
    ) {
        val targetQueue = updatedQueue ?: snapshot.queue
        if (index !in targetQueue.indices) return
        val prevTrack = snapshot.currentTrack
        val prevPos = snapshot.positionSeconds
        val isSameTrack = updatedQueue == null && prevTrack != null && index == snapshot.currentIndex
        if (prevTrack != null && (prevPos > 0.5 || completedNaturally)) {
            onTrackTransition?.invoke(prevTrack, prevPos, completedNaturally, isSameTrack)
        }
        val active = targetQueue[index]
        publish(
            snapshot.copy(
                queue = targetQueue,
                currentIndex = index,
                playing = !snapshot.isRemoteConnectActive,
                buffering = !snapshot.isRemoteConnectActive && !isSameTrack,
                positionSeconds = 0.0,
                durationSeconds = active.durationSeconds.coerceAtLeast(0).toDouble()
            )
        )
        if (isSameTrack) {
            onSeekRequested?.invoke(0.0)
        }
    }

    fun playNextInQueue(track: NativePlayerTrack) {
        val q = snapshot.queue.toMutableList()
        if (q.isEmpty()) {
            setQueue(listOf(track), 0, autoPlay = true)
            return
        }
        val insertIdx = (snapshot.currentIndex + 1).coerceAtMost(q.size)
        q.add(insertIdx, track)
        publish(snapshot.copy(queue = q))
    }

    fun enqueueTrack(track: NativePlayerTrack) {
        val q = snapshot.queue.toMutableList()
        if (q.isEmpty()) {
            setQueue(listOf(track), 0, autoPlay = true)
            return
        }
        q.add(track)
        publish(snapshot.copy(queue = q))
    }

    fun replaceUpcomingTracks(upcoming: List<NativePlayerTrack>) {
        val current = snapshot.currentTrack ?: return
        val prefix = snapshot.queue.subList(0, (snapshot.currentIndex + 1).coerceAtMost(snapshot.queue.size))
        publish(snapshot.copy(queue = prefix + upcoming.filter { it.id != current.id }))
    }

    fun play() {
        if (snapshot.currentTrack == null) return
        if (snapshot.isRemoteConnectActive) {
            dispatchRemoteConnectCommand("play")
            return
        }
        publish(snapshot.copy(playing = true))
    }

    fun pause() {
        if (snapshot.isRemoteConnectActive) {
            dispatchRemoteConnectCommand("pause")
            return
        }
        publish(snapshot.copy(playing = false))
    }

    fun togglePlayPause() {
        if (snapshot.playing) pause() else play()
    }

    fun next(autoTriggered: Boolean = false) {
        val q = snapshot.queue
        if (q.isEmpty()) return
        if (snapshot.isRemoteConnectActive) {
            dispatchRemoteConnectCommand("next")
            return
        }
        if (autoTriggered && snapshot.repeatMode == NativeRepeatMode.ONE) {
            snapshot.currentTrack?.let { onTrackTransition?.invoke(it, snapshot.positionSeconds, true, true) }
            publish(snapshot.copy(positionSeconds = 0.0, playing = true))
            onSeekRequested?.invoke(0.0)
            return
        }
        val nextIdx = snapshot.currentIndex + 1
        if (nextIdx < q.size) {
            playTrackAt(nextIdx, completedNaturally = autoTriggered)
        } else if (snapshot.repeatMode == NativeRepeatMode.ALL || !autoTriggered) {
            val reshuffled = if (snapshot.shuffleMode == NativeShuffleMode.STANDARD && q.size > 1) {
                SeaowQueueShuffle.shuffleAll(q, avoidFirstId = snapshot.currentTrack?.id)
            } else {
                null
            }
            playTrackAt(0, completedNaturally = autoTriggered, updatedQueue = reshuffled)
        } else {
            snapshot.currentTrack?.let { onTrackTransition?.invoke(it, snapshot.durationSeconds, true, false) }
            publish(snapshot.copy(playing = false, positionSeconds = snapshot.durationSeconds))
        }
    }

    fun previous() {
        val q = snapshot.queue
        if (q.isEmpty()) return
        if (snapshot.isRemoteConnectActive) {
            dispatchRemoteConnectCommand("prev")
            return
        }
        if (snapshot.positionSeconds > 3.5) {
            snapshot.currentTrack?.let { onTrackTransition?.invoke(it, snapshot.positionSeconds, false, true) }
            publish(snapshot.copy(positionSeconds = 0.0))
            onSeekRequested?.invoke(0.0)
            return
        }
        val prevIdx = if (snapshot.currentIndex > 0) snapshot.currentIndex - 1 else q.lastIndex
        playTrackAt(prevIdx, completedNaturally = false)
    }

    fun seekToSeconds(seconds: Double) {
        val dur = snapshot.durationSeconds
        val clamped = if (seconds.isFinite()) {
            if (dur > 0.0) seconds.coerceIn(0.0, dur) else seconds.coerceAtLeast(0.0)
        } else {
            0.0
        }
        if (snapshot.isRemoteConnectActive) {
            dispatchRemoteConnectCommand("seek", seekSeconds = clamped)
            return
        }
        publish(snapshot.copy(positionSeconds = clamped))
        onSeekRequested?.invoke(clamped)
    }

    fun updatePlaybackProgress(positionSeconds: Double, durationSeconds: Double, buffering: Boolean = false) {
        val safePos = if (positionSeconds.isFinite() && positionSeconds >= 0.0) positionSeconds else snapshot.positionSeconds
        val safeDur = if (durationSeconds.isFinite() && durationSeconds > 0.0) durationSeconds else snapshot.durationSeconds
        publish(snapshot.copy(positionSeconds = safePos, durationSeconds = safeDur, buffering = buffering))
    }

    fun setBuffering(buffering: Boolean) {
        if (snapshot.buffering != buffering) {
            publish(snapshot.copy(buffering = buffering))
        }
    }

    fun cycleRepeatMode() {
        publish(snapshot.copy(repeatMode = snapshot.repeatMode.next()))
    }

    fun setRepeatMode(mode: NativeRepeatMode) {
        if (snapshot.repeatMode != mode) publish(snapshot.copy(repeatMode = mode))
    }

    fun cycleShuffleMode() {
        setShuffleMode(snapshot.shuffleMode.next())
    }

    fun setShuffleMode(
        mode: NativeShuffleMode,
        syncedQueue: List<NativePlayerTrack>? = null,
        syncedCurrentIndex: Int? = null
    ) {
        val prevMode = snapshot.shuffleMode
        if (syncedQueue != null && syncedQueue.isNotEmpty()) {
            if (prevMode == NativeShuffleMode.OFF && mode != NativeShuffleMode.OFF && unshuffledQueue.isEmpty()) {
                unshuffledQueue = snapshot.queue.toList()
            }
            val safeIdx = (syncedCurrentIndex ?: 0).coerceIn(0, syncedQueue.lastIndex)
            publish(snapshot.copy(queue = syncedQueue, currentIndex = safeIdx, shuffleMode = mode))
            return
        }
        if (mode == NativeShuffleMode.STANDARD && prevMode != NativeShuffleMode.STANDARD && snapshot.queue.size > 1) {
            if (unshuffledQueue.isEmpty()) unshuffledQueue = snapshot.queue.toList()
            val shuffled = SeaowQueueShuffle.shuffleKeepingAnchorAtZero(snapshot.queue, snapshot.currentIndex)
            publish(snapshot.copy(queue = shuffled, currentIndex = 0, shuffleMode = mode))
        } else if (mode == NativeShuffleMode.OFF && prevMode != NativeShuffleMode.OFF && unshuffledQueue.isNotEmpty() && snapshot.queue.size > 1) {
            val (restored, idx) = SeaowQueueShuffle.restoreUnshuffled(unshuffledQueue, snapshot.queue, snapshot.currentIndex)
            publish(snapshot.copy(queue = restored, currentIndex = idx, shuffleMode = mode))
        } else if (prevMode != mode) {
            publish(snapshot.copy(shuffleMode = mode))
        }
    }

    fun toggleFocusMode() {
        publish(snapshot.copy(focusMode = !snapshot.focusMode))
    }

    fun setFocusMode(enabled: Boolean) {
        if (snapshot.focusMode != enabled) {
            publish(snapshot.copy(focusMode = enabled))
        }
    }

    fun toggleLikeTrack(trackId: String) {
        val updated = snapshot.queue.map { tr -> if (tr.id == trackId) tr.copy(isLiked = !tr.isLiked) else tr }
        publish(snapshot.copy(queue = updated))
    }

    fun setTrackLiked(trackId: String, liked: Boolean) {
        val updated = snapshot.queue.map { tr -> if (tr.id == trackId) tr.copy(isLiked = liked) else tr }
        publish(snapshot.copy(queue = updated))
    }

    fun toggleTrackInPlaylist(trackId: String) {
        val updated = snapshot.queue.map { tr -> if (tr.id == trackId) tr.copy(isInPlaylist = !tr.isInPlaylist) else tr }
        publish(snapshot.copy(queue = updated))
    }

    fun setTrackInPlaylist(trackId: String, inPlaylist: Boolean) {
        val updated = snapshot.queue.map { tr -> if (tr.id == trackId) tr.copy(isInPlaylist = inPlaylist) else tr }
        publish(snapshot.copy(queue = updated))
    }

    fun updateTrackOfflinePath(trackId: String, offlineSeaoPath: String?) {
        val updated = snapshot.queue.map { tr ->
            if (tr.id == trackId) tr.copy(offlineSeaoPath = offlineSeaoPath) else tr
        }
        publish(snapshot.copy(queue = updated))
    }

    fun clearUpcomingQueue() {
        val current = snapshot.currentTrack ?: return
        publish(snapshot.copy(queue = listOf(current), currentIndex = 0))
    }

    // --- 10-Band EQ & Audio DSP via SeaowCoreBridge ---

    fun applyEqPreset(presetId: FfiEqPresetId) {
        val gains = coreBridge.ffiEqPresetGains(presetId)
        val updated = snapshot.audioSettings.copy(bandsDb = gains)
        publish(recomputeDsp(snapshot.copy(audioSettings = updated), presetId))
    }

    fun setEqBandGain(bandIndex: Int, gainDb: Double) {
        if (bandIndex !in 0 until 10) return
        val base = if (snapshot.audioSettings.bandsDb.size == 10) {
            snapshot.audioSettings.bandsDb.toMutableList()
        } else {
            MutableList(10) { 0.0 }
        }
        base[bandIndex] = if (gainDb.isFinite()) {
            gainDb.coerceIn(-SeaowCoreBridge.EQ_MAX_GAIN_DB, SeaowCoreBridge.EQ_MAX_GAIN_DB)
        } else {
            0.0
        }
        val matchingPreset = FfiEqPresetId.entries.firstOrNull { preset ->
            val pGains = coreBridge.ffiEqPresetGains(preset)
            pGains.indices.all { i -> kotlin.math.abs(pGains[i] - base[i]) < 0.01 }
        }
        publish(recomputeDsp(snapshot.copy(audioSettings = snapshot.audioSettings.copy(bandsDb = base)), matchingPreset))
    }

    fun setLoudnessNormalization(enabled: Boolean) {
        publish(recomputeDsp(snapshot.copy(audioSettings = snapshot.audioSettings.copy(normalize = enabled)), snapshot.activePresetId))
    }

    fun setCrossfade(enabled: Boolean, seconds: Int = snapshot.audioSettings.crossfadeSeconds.toInt()) {
        val clampedSec = seconds.coerceIn(1, 12).toUInt()
        val updated = snapshot.copy(audioSettings = snapshot.audioSettings.copy(crossfade = enabled, crossfadeSeconds = clampedSec))
        publish(recomputeDsp(updated, snapshot.activePresetId))
    }

    fun setStreamQuality(quality: FfiStreamQuality) {
        publish(recomputeDsp(snapshot.copy(audioSettings = snapshot.audioSettings.copy(quality = quality)), snapshot.activePresetId))
    }

    fun applyAudioSettings(settings: FfiAudioSettings) {
        val bands = if (settings.bandsDb.size == 10) settings.bandsDb else List(10) { i ->
            settings.bandsDb.getOrElse(i) { 0.0 }
        }
        val matchingPreset = FfiEqPresetId.entries.firstOrNull { preset ->
            val pGains = coreBridge.ffiEqPresetGains(preset)
            pGains.indices.all { i -> kotlin.math.abs(pGains[i] - bands[i]) < 0.01 }
        }
        publish(recomputeDsp(snapshot.copy(audioSettings = settings.copy(bandsDb = bands)), matchingPreset))
    }

    private fun recomputeDsp(state: SeaowPlayerSnapshot, presetId: FfiEqPresetId?): SeaowPlayerSnapshot {
        val sanitized = coreBridge.ffiSanitizeAudioSettings(state.audioSettings)
        val bandsForClamp = if (sanitized.bandsDb.isEmpty()) List(10) { 0.0 } else sanitized.bandsDb
        val eqBands = coreBridge.ffiClampEqBands(bandsForClamp)
        val loudness = coreBridge.ffiCalculateLoudnessGain(null, null, bandsForClamp, sanitized.normalize)
        return state.copy(audioSettings = sanitized.copy(bandsDb = bandsForClamp), eqBands = eqBands, loudnessGain = loudness, activePresetId = presetId)
    }

    // --- Audio Output Routing (`SORTIE AUDIO` vs `AUTRES APPAREILS`) ---

    fun updateLocalAudioOutputs(outputs: List<AudioOutputDevice>) {
        if (outputs.isEmpty()) return
        val hasActive = outputs.any { it.active }
        val normalized = if (hasActive) outputs else {
            val preferredId = outputs.minByOrNull { it.kind.priorityRank }?.id
            outputs.map { it.copy(active = it.id == preferredId) }
        }
        publish(snapshot.copy(localOutputs = normalized))
    }

    fun selectLocalAudioOutput(outputId: String): Boolean {
        val target = snapshot.localOutputs.firstOrNull { it.id == outputId } ?: return false
        val updatedOutputs = snapshot.localOutputs.map { it.copy(active = it.id == target.id) }
        val clearedRemotes = snapshot.remoteDevices.map { it.copy(active = false) }
        publish(snapshot.copy(localOutputs = updatedOutputs, remoteDevices = clearedRemotes, activeRemoteDeviceId = null))
        return true
    }

    fun updateRemoteConnectDevices(devices: List<ConnectRemoteDevice>) {
        val activeId = devices.firstOrNull { it.active && it.online }?.deviceId ?: snapshot.activeRemoteDeviceId
        val validActiveId = activeId?.takeIf { id -> devices.any { it.deviceId == id && it.online } }
        publish(snapshot.copy(remoteDevices = devices, activeRemoteDeviceId = validActiveId))
    }

    fun transferToRemoteDevice(deviceId: String): String? {
        val remote = snapshot.remoteDevices.firstOrNull { it.deviceId == deviceId && it.online } ?: return null
        val connectQueue = snapshot.queue.map { tr ->
            FfiConnectTrack(
                id = tr.id,
                title = tr.title,
                artist = tr.artist,
                album = tr.album,
                cover = tr.cover,
                durationSeconds = tr.durationSeconds.coerceAtLeast(0).toUInt(),
                hue = tr.hue.toInt().coerceIn(0, 359).toUInt()
            )
        }
        val envelope = FfiConnectCommandEnvelope(
            targetDeviceId = remote.deviceId,
            command = "transfer",
            tracks = connectQueue,
            queueIndex = snapshot.currentIndex.coerceAtLeast(0).toUInt(),
            playing = snapshot.playing,
            positionSeconds = snapshot.positionSeconds
        )
        val wireJson = coreBridge.ffiSerializeConnectCommandJson(envelope)
        val updatedRemotes = snapshot.remoteDevices.map { it.copy(active = it.deviceId == remote.deviceId) }
        publish(snapshot.copy(playing = false, remoteDevices = updatedRemotes, activeRemoteDeviceId = remote.deviceId, lastConnectCommandJson = wireJson))
        onConnectCommandReady?.invoke(wireJson)
        return wireJson
    }

    private fun dispatchRemoteConnectCommand(command: String, seekSeconds: Double? = null) {
        val remoteId = snapshot.activeRemoteDeviceId ?: return
        val envelope = FfiConnectCommandEnvelope(targetDeviceId = remoteId, command = command, seekSeconds = seekSeconds)
        val wireJson = coreBridge.ffiSerializeConnectCommandJson(envelope)
        publish(snapshot.copy(lastConnectCommandJson = wireJson))
        onConnectCommandReady?.invoke(wireJson)
    }

    // --- Hardware Media Button & WakeLock Policy Integration (AndroidMediaPolicy) ---

    fun handleHardwareMediaButton(keyCode: Int): String? {
        val action = AndroidMediaPolicy.resolveMediaButtonAction(keyCode, isPlaying = snapshot.playing) ?: return null
        when (action) {
            "play" -> play()
            "pause" -> pause()
            "next" -> next(autoTriggered = false)
            "previous" -> previous()
            "stop" -> pause()
        }
        return action
    }

    internal fun evaluateWakeLockTransition(): AndroidMediaPolicy.LockTransition =
        AndroidMediaPolicy.decideLockTransition(
            playing = snapshot.playing,
            hasTitle = snapshot.currentTrack?.title?.isNotBlank() == true,
            buffering = snapshot.buffering
        )
}

/**
 * RAM-only 64 KiB chunked `.seao` v2 AEAD decryption reader backed by [SeaowCoreBindings].
 */
class SeaoChunkedStreamWindow(
    private val seaoFilePath: String,
    accountKey: ByteArray,
    private val coreBridge: SeaowCoreBindings = SeaowCoreBridge,
    private val windowChunkBytes: Int = SeaowCoreBridge.SEAO_CHUNK_BYTES
) : AutoCloseable {
    private val keyCopy: ByteArray = accountKey.copyOf()
    private var containerInfo: FfiSeaoContainerInfo? = null
    private var readPosition: Long = 0L
    private var endLimitExclusive: Long = 0L
    private var cachedChunkStart: Long = -1L
    private var cachedChunkBytes: ByteArray = ByteArray(0)
    private var closed: Boolean = false

    val payloadLength: Long get() = containerInfo?.payloadLen?.toLong() ?: 0L
    val mimeType: String get() = containerInfo?.mimeType.orEmpty()
    val currentPosition: Long get() = readPosition
    val bytesRemaining: Long get() = (endLimitExclusive - readPosition).coerceAtLeast(0L)

    @Throws(FfiException::class)
    fun open(startPosition: Long = 0L, requestedLength: Long = -1L): Long {
        check(!closed) { "SeaoChunkedStreamWindow is already closed" }
        val info = coreBridge.ffiInspectSeaoV2(seaoFilePath, keyCopy)
        containerInfo = info
        val total = info.payloadLen.toLong()
        if (startPosition < 0L || (total > 0L && startPosition >= total) || (total == 0L && startPosition > 0L)) {
            throw FfiException.RangeNotSatisfiable("start_position_out_of_bounds")
        }
        readPosition = startPosition
        endLimitExclusive = if (requestedLength >= 0L) minOf(total, startPosition + requestedLength) else total
        cachedChunkStart = -1L
        cachedChunkBytes = ByteArray(0)
        return bytesRemaining
    }

    @Throws(FfiException::class)
    fun read(target: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (closed || readPosition >= endLimitExclusive) return -1
        val windowSize = windowChunkBytes.coerceAtLeast(1024).toLong()
        val alignedChunkStart = (readPosition / windowSize) * windowSize
        if (alignedChunkStart != cachedChunkStart || cachedChunkBytes.isEmpty()) {
            val chunkEndInclusive = minOf(payloadLength - 1L, alignedChunkStart + windowSize - 1L)
            val slice = coreBridge.ffiDecryptSeaoV2Range(seaoFilePath, keyCopy, alignedChunkStart.toULong(), chunkEndInclusive.toULong())
            cachedChunkBytes.fill(0)
            cachedChunkStart = alignedChunkStart
            cachedChunkBytes = slice.bytes
        }
        val offsetInChunk = (readPosition - cachedChunkStart).toInt()
        val availableInChunk = (cachedChunkBytes.size - offsetInChunk).coerceAtLeast(0)
        val remainingInSpec = (endLimitExclusive - readPosition).coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
        val toCopy = minOf(length, minOf(availableInChunk, remainingInSpec))
        if (toCopy <= 0) return -1
        System.arraycopy(cachedChunkBytes, offsetInChunk, target, offset, toCopy)
        readPosition += toCopy.toLong()
        return toCopy
    }

    override fun close() {
        closed = true
        cachedChunkBytes.fill(0)
        cachedChunkBytes = ByteArray(0)
        cachedChunkStart = -1L
        keyCopy.fill(0)
    }
}
