package com.seaow.music.ui

import com.seaow.music.bridge.RuntimeTasteSignalKind
import com.seaow.music.bridge.SeaowRuntimeGateway
import com.seaow.music.bridge.SeaowRuntimeJson
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowNativePlayerController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Calendar

/**
 * Coordinates on-device `TasteEngine` (`Smart Flow` implicit signals, Bayesian/Markov queue
 * ranking, Anti-15-Skips Session Pivot after 2 consecutive fast skips) and the Sleep Timer.
 */
class SeaowTasteCoordinator(
    private val scope: CoroutineScope,
    private val runtimeProvider: () -> SeaowRuntimeGateway,
    private val playerController: SeaowNativePlayerController,
    private val isCarMode: () -> Boolean
) {
    private val _sleepTimer = MutableStateFlow(SleepTimerUiState())
    val sleepTimer: StateFlow<SleepTimerUiState> = _sleepTimer.asStateFlow()

    private val recentTrackIds = ArrayDeque<String>(24)
    private var consecutiveFastSkips = 0
    private var sleepTimerJob: Job? = null
    private var pendingEndOfTrackSleep = false

    fun currentLocalHour(): Int = Calendar.getInstance().get(Calendar.HOUR_OF_DAY)

    fun isCarOrBluetoothContext(): Boolean =
        isCarMode() || playerController.snapshot.activeOutputKind == "bluetooth"

    fun rememberRecentTrack(id: String) {
        if (recentTrackIds.size >= 20) recentTrackIds.removeFirst()
        recentTrackIds.addLast(id)
    }

    fun onTrackTransition(
        prev: NativePlayerTrack,
        listenedSec: Double,
        completedNaturally: Boolean,
        isReplay: Boolean
    ) {
        if (pendingEndOfTrackSleep && completedNaturally) {
            pendingEndOfTrackSleep = false
            cancelSleepTimer()
            playerController.pause()
        }
        val dur = prev.durationSeconds.toDouble()
        val ratio = if (dur > 0.0) listenedSec / dur else 0.0
        val signalKind = when {
            isReplay -> RuntimeTasteSignalKind.REPLAYED
            completedNaturally || listenedSec >= 180.0 || (dur > 0.0 && ratio >= 0.80) -> RuntimeTasteSignalKind.COMPLETED
            listenedSec < 12.0 || (dur > 0.0 && ratio < 0.15) -> RuntimeTasteSignalKind.FAST_SKIP
            dur > 0.0 && ratio >= 0.60 -> RuntimeTasteSignalKind.LATE_SKIP
            else -> null
        } ?: return

        if (signalKind == RuntimeTasteSignalKind.FAST_SKIP) consecutiveFastSkips++ else consecutiveFastSkips = 0
        recordSignal(signalKind, prev, listenedSec.toInt())

        if (consecutiveFastSkips >= 2 || playerController.snapshot.shuffleMode == NativeShuffleMode.SMART) {
            playerController.snapshot.currentTrack?.let { cur -> reRankUpcomingQueue(cur.id) }
        }
    }

    fun recordSignal(kind: RuntimeTasteSignalKind, track: NativePlayerTrack, listenedSecs: Int? = null) {
        val hour = currentLocalHour()
        val carOrBt = isCarOrBluetoothContext()
        scope.launch(Dispatchers.IO) {
            runCatching {
                val json = SeaowRuntimeJson.serializeTasteSignalJson(
                    kind = kind,
                    track = track.toTasteCandidate(),
                    hourOfDay = hour,
                    carOrBluetooth = carOrBt,
                    listenedSecs = listenedSecs
                )
                runtimeProvider().tasteRecordSignal(json)
            }
        }
    }

    fun reRankUpcomingQueue(currentTrackId: String) {
        val upcoming = playerController.snapshot.upNextTracks
        if (upcoming.size < 2) return
        scope.launch {
            val ranked = rankTracks(upcoming, currentTrackId = currentTrackId)
            playerController.replaceUpcomingTracks(ranked)
        }
    }

    suspend fun rankTracks(
        tracks: List<NativePlayerTrack>,
        currentTrackId: String?
    ): List<NativePlayerTrack> = withContext(Dispatchers.IO) {
        val byId = tracks.associateBy { it.id }
        val candidatesJson = SeaowRuntimeJson.serializeTasteCandidatesJson(tracks.map { it.toTasteCandidate() })
        val rankedJson = runCatching {
            runtimeProvider().tasteRankQueueJson(
                candidatesJson = candidatesJson,
                currentTrackId = currentTrackId,
                recentIds = recentTrackIds.toList(),
                hourOfDay = currentLocalHour(),
                carMode = isCarOrBluetoothContext()
            )
        }.getOrNull() ?: return@withContext tracks
        val parsed = runCatching { SeaowRuntimeJson.parseTasteCandidatesJson(rankedJson) }.getOrDefault(emptyList())
        val ordered = parsed.mapNotNull { byId[it.id] }
        if (ordered.size == tracks.size) ordered else tracks
    }

    fun setSleepTimerMinutes(minutes: Int) {
        sleepTimerJob?.cancel()
        pendingEndOfTrackSleep = false
        if (minutes <= 0) {
            _sleepTimer.value = SleepTimerUiState()
            return
        }
        val totalSec = minutes * 60
        _sleepTimer.value = SleepTimerUiState(active = true, remainingSeconds = totalSec)
        sleepTimerJob = scope.launch {
            var rem = totalSec
            while (isActive && rem > 0) {
                delay(1_000L)
                rem--
                _sleepTimer.value = SleepTimerUiState(active = true, remainingSeconds = rem)
            }
            if (rem <= 0) {
                playerController.pause()
                _sleepTimer.value = SleepTimerUiState()
            }
        }
    }

    fun setSleepTimerEndOfTrack() {
        sleepTimerJob?.cancel()
        pendingEndOfTrackSleep = true
        _sleepTimer.value = SleepTimerUiState(active = true, endOfTrack = true)
    }

    fun cancelSleepTimer() {
        sleepTimerJob?.cancel()
        pendingEndOfTrackSleep = false
        _sleepTimer.value = SleepTimerUiState()
    }

    fun dispose() {
        sleepTimerJob?.cancel()
    }
}
