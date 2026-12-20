package com.seaow.music.ui

import android.content.Context
import android.os.Build
import android.provider.Settings
import com.seaow.music.bridge.FfiConnectPlaybackSnapshot
import com.seaow.music.bridge.FfiConnectTrack
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.bridge.RuntimeConnectCredentials
import com.seaow.music.bridge.RuntimeConnectDevice
import com.seaow.music.bridge.RuntimeConnectWsEvent
import com.seaow.music.bridge.RuntimeTogetherStartConfig
import com.seaow.music.bridge.RuntimeTogetherWsEvent
import com.seaow.music.bridge.SeaowCoreBridge
import com.seaow.music.bridge.SeaowRuntimeGateway
import com.seaow.music.bridge.SeaowRuntimeJson
import com.seaow.music.media.ConnectRemoteDevice
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.SeaowNativePlayerController
import com.seaow.music.ui.components.stableHueForId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.UUID

/**
 * Coordinates Seaow Connect multi-device pairing/WebSocket sync (`api.seaow.com`) and end-to-end
 * encrypted Listen Together rooms (`wss://together.seaow.com`) via [SeaowRuntimeGateway].
 */
class SeaowConnectCoordinator(
    private val appContext: Context,
    private val scope: CoroutineScope,
    private val runtimeProvider: () -> SeaowRuntimeGateway,
    private val playerController: SeaowNativePlayerController,
    private val onLog: (String) -> Unit
) {
    private val prefs = appContext.getSharedPreferences("seaow_connect_prefs", Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(ConnectUiState())
    val state: StateFlow<ConnectUiState> = _state.asStateFlow()

    private var connectPollJob: Job? = null
    private var togetherPollJob: Job? = null
    private var lastStatePushAtMs: Long = 0L

    private fun deviceId(): String {
        val existing = prefs.getString("device_id", null)?.takeIf { it.length >= 4 }
        if (existing != null) return existing
        val generated = "and_${UUID.randomUUID().toString().replace("-", "").take(16)}"
        prefs.edit().putString("device_id", generated).apply()
        return generated
    }

    fun deviceName(): String {
        val global = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N_MR1) {
                Settings.Global.getString(appContext.contentResolver, Settings.Global.DEVICE_NAME)?.trim()
            } else {
                null
            }
        }.getOrNull()
        if (!global.isNullOrEmpty()) return global
        return Build.MODEL?.trim()?.takeIf { it.isNotEmpty() } ?: "Android"
    }

    private fun loadCredentials(): RuntimeConnectCredentials? {
        val gid = prefs.getString("group_id", null)?.takeIf { it.isNotBlank() } ?: return null
        val did = prefs.getString("device_id", null)?.takeIf { it.isNotBlank() } ?: return null
        val tok = prefs.getString("device_token", null)?.takeIf { it.length >= 16 } ?: return null
        return RuntimeConnectCredentials(gid, did, tok, deviceName())
    }

    private fun saveCredentials(creds: RuntimeConnectCredentials) {
        prefs.edit()
            .putString("group_id", creds.groupId)
            .putString("device_id", creds.deviceId)
            .putString("device_token", creds.deviceToken)
            .apply()
    }

    private fun clearCredentials() {
        prefs.edit().remove("group_id").remove("device_token").apply()
    }

    fun initialize() {
        playerController.onConnectCommandReady = { commandWireJson ->
            sendConnectCommand(commandWireJson)
        }
        val creds = loadCredentials() ?: return
        _state.update { it.copy(paired = true) }
        startConnectSession(creds)
    }

    fun createPairingCode() {
        scope.launch {
            _state.update { it.copy(busy = true, error = null) }
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val raw = runtimeProvider().connectPairCreateJson(deviceId(), deviceName(), "android")
                    SeaowRuntimeJson.parsePairCreateResultJson(raw)
                }
            }
            result.onSuccess { res ->
                val token = res.deviceToken ?: loadCredentials()?.deviceToken
                if (!token.isNullOrBlank()) {
                    val creds = RuntimeConnectCredentials(res.groupId, res.deviceId, token, deviceName())
                    saveCredentials(creds)
                    startConnectSession(creds)
                }
                applyDevices(res.activeDeviceId, res.devices)
                _state.update {
                    it.copy(
                        busy = false,
                        paired = true,
                        pairingCode = res.code,
                        pairQrUri = res.qrUri,
                        error = null
                    )
                }
                onLog("[seaow::connect] Code d'appairage généré (${res.code})")
            }.onFailure { err ->
                _state.update { it.copy(busy = false, error = err.message ?: "Appairage indisponible") }
            }
        }
    }

    fun claimPairingCode(rawInput: String) {
        val cleanCode = SeaowCoreBridge.ffiExtractConnectPairCode(rawInput)
        if (cleanCode == null) {
            _state.update { it.copy(error = "Code d'appairage invalide (6 caractères attendus)") }
            return
        }
        scope.launch {
            _state.update { it.copy(busy = true, error = null) }
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val raw = runtimeProvider().connectPairClaimJson(cleanCode, deviceId(), deviceName(), "android")
                    SeaowRuntimeJson.parsePairClaimResultJson(raw)
                }
            }
            result.onSuccess { res ->
                val creds = RuntimeConnectCredentials(res.groupId, res.deviceId, res.deviceToken, deviceName())
                saveCredentials(creds)
                applyDevices(res.activeDeviceId, res.devices)
                _state.update { it.copy(busy = false, paired = true, pairingCode = null, error = null) }
                onLog("[seaow::connect] Appareil lié au groupe ${res.groupId.take(8)}")
                startConnectSession(creds)
            }.onFailure { err ->
                _state.update { it.copy(busy = false, error = err.message ?: "Échec de l'appairage") }
            }
        }
    }

    fun refreshDevices() {
        val creds = loadCredentials() ?: return
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val raw = runtimeProvider().connectDevicesJson(SeaowRuntimeJson.serializeConnectCredentialsJson(creds))
                    SeaowRuntimeJson.parseConnectDevicesJson(raw)
                }
            }
            result.onSuccess { res ->
                applyDevices(res.activeDeviceId, res.devices)
            }
        }
    }

    fun unlinkDevice(targetDeviceId: String) {
        val creds = loadCredentials() ?: return
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching {
                    val raw = runtimeProvider().connectUnlinkDeviceJson(
                        SeaowRuntimeJson.serializeConnectCredentialsJson(creds),
                        targetDeviceId
                    )
                    SeaowRuntimeJson.parseConnectDevicesJson(raw)
                }
            }.onSuccess { res ->
                if (targetDeviceId == creds.deviceId) {
                    stopConnectSession()
                    clearCredentials()
                    applyDevices(null, emptyList())
                    _state.update { it.copy(paired = false, connected = false, pairingCode = null) }
                } else {
                    applyDevices(res.activeDeviceId, res.devices)
                }
            }
        }
    }

    fun publishLocalPlaybackState(claimActive: Boolean = false) {
        if (!_state.value.connected) return
        val now = System.currentTimeMillis()
        if (!claimActive && now - lastStatePushAtMs < 1_500L) return
        lastStatePushAtMs = now
        val snap = playerController.snapshot
        val connectSnap = FfiConnectPlaybackSnapshot(
            trackId = snap.currentTrack?.id,
            title = snap.currentTrack?.title.orEmpty(),
            artist = snap.currentTrack?.artist.orEmpty(),
            album = snap.currentTrack?.album.orEmpty(),
            cover = snap.currentTrack?.cover,
            playing = snap.playing,
            positionSeconds = snap.positionSeconds,
            durationSeconds = snap.durationSeconds,
            volumePercent = 100u,
            shuffleMode = snap.shuffleMode.wireName,
            repeatMode = snap.repeatMode.wireName,
            outputName = snap.activeOutputLabel,
            queue = snap.queue.take(25).map { tr ->
                FfiConnectTrack(
                    id = tr.id,
                    title = tr.title,
                    artist = tr.artist,
                    album = tr.album,
                    cover = tr.cover,
                    durationSeconds = tr.durationSeconds.coerceAtLeast(0).toUInt(),
                    hue = tr.hue.toInt().coerceIn(0, 359).toUInt()
                )
            },
            queueIndex = snap.currentIndex.coerceAtLeast(0).toUInt(),
            priorityCount = 0u,
            updatedAtMs = now.toULong()
        )
        scope.launch(Dispatchers.IO) {
            runCatching {
                val frame = SeaowRuntimeJson.serializeConnectStateFrameJson(connectSnap, deviceName(), claimActive)
                runtimeProvider().connectWsSend(frame)
            }
        }
    }

    // --- Listen Together E2E ---

    fun startTogetherRoom(shortCode: String, asLeader: Boolean, displayName: String) {
        val clean = shortCode.trim().uppercase()
        if (clean.length < 6) {
            _state.update { it.copy(error = "Code de salon Listen Together invalide") }
            return
        }
        scope.launch {
            _state.update { it.copy(busy = true, error = null) }
            val started = withContext(Dispatchers.IO) {
                runCatching {
                    val rt = runtimeProvider()
                    val derived = rt.deriveTogetherShortCode(clean)
                        ?: error("Code salon invalide (9 caractères XXXX-XXXXX)")
                    val role = if (asLeader) "leader" else "peer"
                    val cfg = RuntimeTogetherStartConfig(
                        roomId = derived.first,
                        roomKeyBase64Url = derived.second,
                        localSenderId = deviceId(),
                        role = role
                    )
                    rt.togetherWsStart(SeaowRuntimeJson.serializeTogetherStartConfigJson(cfg))
                    rt.togetherWsSend(SeaowRuntimeJson.serializeTogetherHelloJson(displayName.ifBlank { deviceName() }))
                    if (asLeader) {
                        val snap = playerController.snapshot
                        if (snap.queue.isNotEmpty()) {
                            rt.togetherWsSend(
                                SeaowRuntimeJson.serializeTogetherQueueJson(
                                    tracks = snap.queue.map { it.toFfiTrack() },
                                    index = snap.currentIndex,
                                    playing = snap.playing,
                                    position = snap.positionSeconds
                                )
                            )
                        }
                    }
                    role
                }
            }
            started.onSuccess { role ->
                _state.update {
                    it.copy(
                        busy = false,
                        togetherRoomCode = clean,
                        togetherConnected = true,
                        togetherRole = role,
                        error = null
                    )
                }
                onLog("[seaow::together] Salon E2E actif ($clean · $role)")
                startTogetherPoller()
            }.onFailure { err ->
                _state.update { it.copy(busy = false, error = err.message ?: "Salon Listen Together indisponible") }
            }
        }
    }

    fun leaveTogetherRoom() {
        togetherPollJob?.cancel()
        togetherPollJob = null
        scope.launch(Dispatchers.IO) { runCatching { runtimeProvider().togetherWsStop() } }
        _state.update {
            it.copy(
                togetherRoomCode = null,
                togetherConnected = false,
                togetherRole = null,
                togetherPeers = emptyList()
            )
        }
    }

    fun broadcastTogetherTransport(playing: Boolean, position: Double) {
        if (!_state.value.togetherConnected || _state.value.togetherRole != "leader") return
        scope.launch(Dispatchers.IO) {
            runCatching {
                runtimeProvider().togetherWsSend(SeaowRuntimeJson.serializeTogetherTransportJson(playing, position))
            }
        }
    }

    fun stopAll() {
        stopConnectSession()
        leaveTogetherRoom()
    }

    private fun startConnectSession(creds: RuntimeConnectCredentials) {
        connectPollJob?.cancel()
        connectPollJob = scope.launch(Dispatchers.IO) {
            runCatching {
                runtimeProvider().connectWsStart(SeaowRuntimeJson.serializeConnectCredentialsJson(creds))
            }.onFailure { err ->
                _state.update { it.copy(connected = false, error = err.message) }
                return@launch
            }
            while (isActive) {
                val rawEvents = runtimeProvider().connectWsPollEvents()
                for (raw in rawEvents) {
                    handleConnectEvent(SeaowRuntimeJson.parseConnectWsEventJson(raw) ?: continue)
                }
                delay(650L)
            }
        }
    }

    private fun stopConnectSession() {
        connectPollJob?.cancel()
        connectPollJob = null
        scope.launch(Dispatchers.IO) { runCatching { runtimeProvider().connectWsStop() } }
    }

    private fun startTogetherPoller() {
        togetherPollJob?.cancel()
        togetherPollJob = scope.launch(Dispatchers.IO) {
            while (isActive) {
                val rawEvents = runtimeProvider().togetherWsPollEvents()
                for (raw in rawEvents) {
                    handleTogetherEvent(SeaowRuntimeJson.parseTogetherWsEventJson(raw) ?: continue)
                }
                delay(500L)
            }
        }
    }

    private suspend fun handleConnectEvent(event: RuntimeConnectWsEvent) {
        when (event) {
            RuntimeConnectWsEvent.Connected -> {
                _state.update { it.copy(connected = true, error = null) }
                publishLocalPlaybackState(claimActive = false)
            }
            is RuntimeConnectWsEvent.DevicesUpdated -> applyDevices(event.activeDeviceId, event.devices)
            is RuntimeConnectWsEvent.RemoteCommand -> withContext(Dispatchers.Main) {
                when (event.command) {
                    "play" -> playerController.play()
                    "pause" -> playerController.pause()
                    "toggle" -> playerController.togglePlayPause()
                    "next" -> playerController.next(autoTriggered = false)
                    "prev" -> playerController.previous()
                    "seek" -> event.seekSeconds?.let { playerController.seekToSeconds(it) }
                    "transfer" -> if (event.transferTracks.isNotEmpty()) {
                        val tracks = event.transferTracks.map { ct ->
                            NativePlayerTrack(
                                id = ct.id,
                                title = ct.title,
                                artist = ct.artist,
                                album = ct.album,
                                cover = ct.cover,
                                durationSeconds = ct.durationSeconds.toInt(),
                                hue = stableHueForId(ct.id)
                            )
                        }
                        playerController.setQueue(tracks, event.transferIndex, autoPlay = event.transferPlaying)
                        if (event.transferPosition > 0.5) {
                            playerController.seekToSeconds(event.transferPosition)
                        }
                    }
                }
            }
            is RuntimeConnectWsEvent.Disconnected -> _state.update { it.copy(connected = false) }
            is RuntimeConnectWsEvent.AuthRejected -> {
                clearCredentials()
                _state.update { it.copy(paired = false, connected = false, error = event.reason) }
            }
            is RuntimeConnectWsEvent.Error -> _state.update { it.copy(error = event.reason) }
        }
    }

    private suspend fun handleTogetherEvent(event: RuntimeTogetherWsEvent) {
        when (event) {
            RuntimeTogetherWsEvent.Connected -> _state.update { it.copy(togetherConnected = true) }
            is RuntimeTogetherWsEvent.Disconnected -> _state.update { it.copy(togetherConnected = false) }
            is RuntimeTogetherWsEvent.RoomUnavailable -> _state.update { it.copy(togetherConnected = false, error = event.reason) }
            is RuntimeTogetherWsEvent.RejectedFrame -> onLog("[seaow::together] Trame rejetée: ${event.reason}")
            is RuntimeTogetherWsEvent.Message -> withContext(Dispatchers.Main) {
                when (event.type) {
                    "hello", "here" -> event.name?.let { peer ->
                        _state.update { s -> s.copy(togetherPeers = (s.togetherPeers + peer).distinct()) }
                    }
                    "queue" -> if (event.queueTracks.isNotEmpty() && _state.value.togetherRole == "peer") {
                        val tracks = event.queueTracks.map { tr ->
                            NativePlayerTrack(
                                id = tr.id,
                                title = tr.title,
                                artist = tr.artist,
                                album = tr.album,
                                cover = tr.cover,
                                durationSeconds = tr.durationSeconds.toInt(),
                                hue = stableHueForId(tr.id)
                            )
                        }
                        playerController.setQueue(tracks, event.queueIndex, autoPlay = event.playing ?: true)
                        event.position?.let { pos -> if (pos > 0.5) playerController.seekToSeconds(pos) }
                    }
                    "transport" -> if (_state.value.togetherRole == "peer") {
                        if (event.playing == true) playerController.play() else playerController.pause()
                        event.position?.let { playerController.seekToSeconds(it) }
                    }
                    "seek" -> if (_state.value.togetherRole == "peer") {
                        event.position?.let { playerController.seekToSeconds(it) }
                    }
                }
            }
        }
    }

    private fun applyDevices(activeDeviceId: String?, devices: List<RuntimeConnectDevice>) {
        val localId = deviceId()
        val remoteOnly = devices.filter { it.deviceId != localId }
        _state.update { it.copy(devices = remoteOnly, activeDeviceId = activeDeviceId) }
        playerController.updateRemoteConnectDevices(
            remoteOnly.map { dev ->
                ConnectRemoteDevice(
                    deviceId = dev.deviceId,
                    deviceName = dev.deviceName,
                    platform = dev.platform,
                    online = dev.online,
                    outputName = dev.outputName,
                    active = dev.active
                )
            }
        )
    }

    private fun sendConnectCommand(commandWireJson: String) {
        scope.launch(Dispatchers.IO) {
            runCatching {
                val env = SeaowCoreBridge.ffiParseConnectCommandJson(commandWireJson)
                val frameJson = SeaowRuntimeJson.serializeConnectCommandFrameJson(env)
                runtimeProvider().connectWsSend(frameJson)
            }
        }
    }
}
