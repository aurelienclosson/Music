package com.seaow.music

import android.app.Activity
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.WindowManager
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import com.seaow.music.bridge.SeaowRuntimeHost
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.SeaowExoPlayerEngine
import com.seaow.music.media.SeaowPlayerSnapshot
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/**
 * Wires Flutter's `MethodChannel("com.seaow.music/platform")` and 4 `EventChannel`s to the
 * hardened native Android Media3, OAuth, Bluetooth audio-routing, and APK OTA update services.
 */
@OptIn(UnstableApi::class)
internal class FlutterPlatformBridge(
    private val activity: Activity,
    messenger: BinaryMessenger
) : MethodChannel.MethodCallHandler {

    companion object {
        private const val TAG = "SeaowPlatformBridge"
        const val CHANNEL_PLATFORM = "com.seaow.music/platform"
        const val CHANNEL_PLAYER_EVENTS = "com.seaow.music/player_events"
        const val CHANNEL_UPDATE_EVENTS = "com.seaow.music/update_events"
        const val CHANNEL_AUDIO_OUTPUT_EVENTS = "com.seaow.music/audio_output_events"
        const val CHANNEL_DEEPLINK_EVENTS = "com.seaow.music/deeplink_events"
    }

    private val appContext = activity.applicationContext
    private val mainHandler = Handler(Looper.getMainLooper())
    private val coroutineErrorHandler = CoroutineExceptionHandler { _, err ->
        Log.e(TAG, "Uncaught platform bridge coroutine error", err)
    }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate + coroutineErrorHandler)

    private val methodChannel = MethodChannel(messenger, CHANNEL_PLATFORM)
    private val playerEventsChannel = EventChannel(messenger, CHANNEL_PLAYER_EVENTS)
    private val updateEventsChannel = EventChannel(messenger, CHANNEL_UPDATE_EVENTS)
    private val audioOutputEventsChannel = EventChannel(messenger, CHANNEL_AUDIO_OUTPUT_EVENTS)
    private val deeplinkEventsChannel = EventChannel(messenger, CHANNEL_DEEPLINK_EVENTS)

    private var playerSink: EventChannel.EventSink? = null
    private var updateSink: EventChannel.EventSink? = null
    private var audioOutputSink: EventChannel.EventSink? = null
    private var deeplinkSink: EventChannel.EventSink? = null

    private val pendingDeeplinks = ArrayDeque<String>()
    private var pendingSignInResult: MethodChannel.Result? = null
    private var updateObserverJob: Job? = null
    private var errorObserverJob: Job? = null
    private var deeplinkObserverJob: Job? = null
    private var sleepTimerJob: Job? = null

    @Volatile private var lastPlaybackActiveAtMs: Long = 0L
    @Volatile private var currentPlaybackError: String? = null
    @Volatile private var sleepTimerRemainingSeconds: Int? = null
    @Volatile private var sleepTimerEndOfTrack: Boolean = false
    @Volatile private var sleepEndOfTrackArmedId: String? = null
    @Volatile private var disposed: Boolean = false

    private val authFlow = AndroidAuthFlow(activity) { result ->
        handleAuthFlowResult(result)
    }

    private val bluetoothRouter = AndroidBluetoothRouter(
        activity = activity,
        isPlaybackActive = { SeaowMediaService.controller().snapshot.playing },
        lastPlaybackActiveAtMs = { lastPlaybackActiveAtMs },
        onAudioOutputsChanged = { outputs -> handleAudioOutputsChanged(outputs) },
        onPostCallRouteRestored = { shouldResume ->
            if (shouldResume && !SeaowMediaService.controller().snapshot.playing) {
                SeaowMediaService.controller().play()
            }
        },
        onPreferredAudioDevice = { device ->
            SeaowMediaService.ensureEngine(appContext).setPreferredAudioDevice(device)
        }
    )

    private val controllerListener: (SeaowPlayerSnapshot) -> Unit = { snap ->
        if (snap.playing || snap.buffering) {
            lastPlaybackActiveAtMs = SystemClock.elapsedRealtime()
            bluetoothRouter.snapshotActiveMusicVolume()
        }
        handleSleepEndOfTrackIfNeeded(snap)
        emitPlayerSnapshot(snap)
    }

    init {
        methodChannel.setMethodCallHandler(this)
        setupEventChannels()
        runCatching { SeaowMediaService.controller().addListener(controllerListener) }
        runCatching { bluetoothRouter.register() }
        runCatching { AndroidMediaDispatch.consumePendingDeepLink()?.let { dispatchDeeplink(it) } }
        runCatching { startDeeplinkCollector() }
        runCatching { startUpdateCollector() }
    }

    fun onResume() {
        if (!disposed) {
            bluetoothRouter.notifyAudioOutputsChanged()
        }
    }

    fun dispatchDeeplink(canonicalUri: String) {
        val clean = canonicalUri.trim()
        if (clean.isEmpty() || disposed) return
        mainHandler.post {
            if (disposed) return@post
            val sink = deeplinkSink
            if (sink != null) {
                sink.success(clean)
            } else {
                pendingDeeplinks.addLast(clean)
            }
        }
    }

    fun dispose() {
        if (disposed) return
        disposed = true
        methodChannel.setMethodCallHandler(null)
        playerEventsChannel.setStreamHandler(null)
        updateEventsChannel.setStreamHandler(null)
        audioOutputEventsChannel.setStreamHandler(null)
        deeplinkEventsChannel.setStreamHandler(null)
        playerSink = null
        updateSink = null
        audioOutputSink = null
        deeplinkSink = null
        SeaowMediaService.controller().removeListener(controllerListener)
        applyKeepScreenOn(false)
        cancelPendingSignIn()
        cancelSleepTimerInternal(emit = false)
        deeplinkObserverJob?.cancel()
        updateObserverJob?.cancel()
        errorObserverJob?.cancel()
        authFlow.dispose()
        bluetoothRouter.unregister()
        scope.cancel()
        mainHandler.removeCallbacksAndMessages(null)
    }

    private fun applyKeepScreenOn(enabled: Boolean) {
        activity.runOnUiThread {
            runCatching {
                if (enabled && !disposed) {
                    activity.window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                } else {
                    activity.window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                }
            }
        }
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (disposed) {
            result.error("disposed", "Platform bridge disposed", null)
            return
        }
        try {
            handleMethodCallLocked(call, result)
        } catch (err: Throwable) {
            Log.e(TAG, "MethodChannel ${call.method} failed", err)
            runCatching { result.error("platform_error", err.message ?: "platform_error", null) }
        }
    }

    private fun handleMethodCallLocked(call: MethodCall, result: MethodChannel.Result) {
        val args = call.arguments as? Map<*, *> ?: emptyMap<String, Any?>()
        when (call.method) {
            "getStoragePaths" -> handleGetStoragePaths(result)
            "getAppInfo" -> handleGetAppInfo(result)
            "shareTrack" -> handleShareTrack(args, result)
            "playerLoadQueue" -> handlePlayerLoadQueue(args, result)
            "playerPlay" -> {
                SeaowMediaService.startServiceIfNeeded(appContext, promoteForeground = true)
                ensureEngine().controller.play()
                result.success(null)
            }
            "playerPause" -> {
                ensureEngine().controller.pause()
                result.success(null)
            }
            "playerSeek" -> {
                val pos = FlutterChannelPayloads.numberToDouble(args["positionSeconds"], 0.0)
                ensureEngine().controller.seekToSeconds(pos)
                result.success(null)
            }
            "playerSkipNext" -> {
                SeaowMediaService.startServiceIfNeeded(appContext, promoteForeground = true)
                ensureEngine().controller.next(autoTriggered = false)
                result.success(null)
            }
            "playerSkipPrevious" -> {
                SeaowMediaService.startServiceIfNeeded(appContext, promoteForeground = true)
                ensureEngine().controller.previous()
                result.success(null)
            }
            "playerSetRepeat" -> {
                val mode = FlutterChannelPayloads.parseRepeatMode(args["mode"])
                ensureEngine().controller.setRepeatMode(mode)
                result.success(null)
            }
            "playerSetShuffle" -> {
                val enabled = args["enabled"] == true
                val mode = FlutterChannelPayloads.parseShuffleMode(enabled, args["mode"])
                val syncedQueue = args["queue"]?.let { FlutterChannelPayloads.parseTracks(it) }?.takeIf { it.isNotEmpty() }
                val syncedIndex = (args["currentIndex"] as? Number)?.toInt()
                ensureEngine().controller.setShuffleMode(mode, syncedQueue, syncedIndex)
                result.success(null)
            }
            "playerSetFocusMode" -> {
                val enabled = args["enabled"] == true
                SeaowMediaService.controller().setFocusMode(enabled)
                applyKeepScreenOn(enabled)
                result.success(null)
            }
            "playerApplyAudioSettings" -> {
                val settings = FlutterChannelPayloads.parseAudioSettings(args)
                ensureEngine().controller.applyAudioSettings(settings)
                result.success(null)
            }
            "playerGetSnapshot" -> {
                val snap = SeaowMediaService.controller().snapshot
                result.success(
                    FlutterChannelPayloads.playerSnapshotToMap(
                        snapshot = snap,
                        playbackError = currentPlaybackError,
                        sleepTimerRemainingSeconds = sleepTimerRemainingSeconds,
                        sleepTimerEndOfTrack = sleepTimerEndOfTrack
                    )
                )
            }
            "playerSetSleepTimer" -> handleSetSleepTimer(args, result)
            "getAudioOutputs" -> {
                val outputs = bluetoothRouter.discoverAudioOutputs()
                result.success(FlutterChannelPayloads.audioOutputsToList(outputs))
            }
            "selectAudioOutput" -> {
                val outputId = args["outputId"]?.toString()?.trim().orEmpty()
                if (outputId.isEmpty()) {
                    result.success(false)
                } else {
                    SeaowMediaService.controller().selectLocalAudioOutput(outputId)
                    val ok = bluetoothRouter.selectAudioOutput(outputId)
                    result.success(ok)
                }
            }
            "showSystemOutputSwitcher" -> {
                bluetoothRouter.showSystemOutputSwitcher()
                result.success(null)
            }
            "startGoogleSignIn" -> handleStartGoogleSignIn(args, result)
            "updateCheck" -> handleUpdateCheck(args, result)
            "updateStart" -> {
                AndroidUpdateController.get(appContext).downloadAvailableUpdate()
                result.success(null)
            }
            "updateRetryConfirmation" -> {
                AndroidUpdateController.get(appContext).retryConfirmation()
                result.success(null)
            }
            "updateDismiss" -> {
                AndroidUpdateController.get(appContext).dismiss()
                result.success(null)
            }
            "updateGetState" -> {
                val st = AndroidUpdateController.get(appContext).uiState.value
                result.success(FlutterChannelPayloads.updateStateToMap(st))
            }
            else -> result.notImplemented()
        }
    }

    private fun ensureEngine(): SeaowExoPlayerEngine {
        val engine = SeaowMediaService.ensureEngine(appContext)
        if (errorObserverJob == null || errorObserverJob?.isActive != true) {
            startErrorCollector()
        }
        return engine
    }

    private fun setupEventChannels() {
        playerEventsChannel.setStreamHandler(object : EventChannel.StreamHandler {
            override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                playerSink = events
                runCatching { emitPlayerSnapshot(SeaowMediaService.controller().snapshot) }
                    .onFailure { Log.e(TAG, "Failed to emit initial player snapshot", it) }
            }

            override fun onCancel(arguments: Any?) {
                playerSink = null
            }
        })

        updateEventsChannel.setStreamHandler(object : EventChannel.StreamHandler {
            override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                updateSink = events
                runCatching {
                    val current = AndroidUpdateController.get(appContext).uiState.value
                    events?.success(FlutterChannelPayloads.updateStateToMap(current))
                }.onFailure { Log.e(TAG, "Failed to emit initial update state", it) }
            }

            override fun onCancel(arguments: Any?) {
                updateSink = null
            }
        })

        audioOutputEventsChannel.setStreamHandler(object : EventChannel.StreamHandler {
            override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                audioOutputSink = events
                runCatching {
                    val outputs = bluetoothRouter.discoverAudioOutputs()
                    events?.success(FlutterChannelPayloads.audioOutputsToList(outputs))
                }.onFailure { Log.e(TAG, "Failed to emit initial audio outputs", it) }
            }

            override fun onCancel(arguments: Any?) {
                audioOutputSink = null
            }
        })

        deeplinkEventsChannel.setStreamHandler(object : EventChannel.StreamHandler {
            override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                deeplinkSink = events
                if (events != null) {
                    while (pendingDeeplinks.isNotEmpty()) {
                        runCatching { events.success(pendingDeeplinks.removeFirst()) }
                    }
                }
            }

            override fun onCancel(arguments: Any?) {
                deeplinkSink = null
            }
        })
    }

    private fun startDeeplinkCollector() {
        deeplinkObserverJob?.cancel()
        deeplinkObserverJob = scope.launch {
            AndroidMediaDispatch.deepLinkEvents.collect { uri ->
                dispatchDeeplink(uri)
            }
        }
    }

    private fun startUpdateCollector() {
        updateObserverJob?.cancel()
        updateObserverJob = scope.launch {
            AndroidUpdateController.get(appContext).uiState.collect { st ->
                updateSink?.success(FlutterChannelPayloads.updateStateToMap(st))
            }
        }
    }

    private fun startErrorCollector() {
        errorObserverJob?.cancel()
        val engine = SeaowMediaService.ensureEngine(appContext)
        errorObserverJob = scope.launch {
            engine.playbackError.collect { err ->
                currentPlaybackError = err
                emitPlayerSnapshot(SeaowMediaService.controller().snapshot)
            }
        }
    }

    private fun handleGetStoragePaths(result: MethodChannel.Result) {
        val localRoot = SeaowRuntimeHost.ensureLocalRootReady(appContext)
        val cacheRoot = AndroidStoragePaths.appRoot(appContext.cacheDir).apply { mkdirs() }
        result.success(
            mapOf(
                "localDir" to localRoot.absolutePath,
                "configDir" to localRoot.absolutePath,
                "cacheDir" to cacheRoot.absolutePath
            )
        )
    }

    private fun handleGetAppInfo(result: MethodChannel.Result) {
        val (versionName, versionCode) = resolveAppVersion()
        val distribution = AndroidUpdateApkValidator.resolveDistribution(appContext).flavor
        result.success(
            mapOf(
                "version" to versionName,
                "versionCode" to versionCode.toInt(),
                "distribution" to distribution,
                "deviceName" to bluetoothRouter.resolveUserDeviceName()
            )
        )
    }

    private fun handleShareTrack(args: Map<*, *>, result: MethodChannel.Result) {
        val rawId = args["videoId"]?.toString()?.trim().orEmpty()
        val url = FlutterChannelPayloads.buildShareUrl(rawId)
        if (url == null) {
            result.success(false)
            return
        }
        val title = args["title"]?.toString()?.trim().orEmpty()
        val artist = args["artist"]?.toString()?.trim().orEmpty()
        val headline = when {
            title.isNotEmpty() && artist.isNotEmpty() -> "$title — $artist"
            title.isNotEmpty() -> title
            else -> ""
        }
        val textBody = if (headline.isNotEmpty()) "$headline\n$url" else url
        val ok = runCatching {
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                if (headline.isNotEmpty()) putExtra(Intent.EXTRA_SUBJECT, headline)
                putExtra(Intent.EXTRA_TEXT, textBody)
            }
            activity.startActivity(Intent.createChooser(send, headline.ifEmpty { null }))
            true
        }.getOrDefault(false)
        result.success(ok)
    }

    private fun handlePlayerLoadQueue(args: Map<*, *>, result: MethodChannel.Result) {
        val tracks = FlutterChannelPayloads.parseTracks(args["tracks"])
        val startIndex = FlutterChannelPayloads.numberToInt(args["startIndex"], 0)
        val autoPlay = args["autoPlay"] != false
        val qualityRaw = args["quality"]
        if (tracks.isNotEmpty()) {
            SeaowMediaService.startServiceIfNeeded(appContext, promoteForeground = autoPlay)
        }
        val engine = ensureEngine()
        engine.clearPlaybackError()
        if (qualityRaw != null) {
            engine.controller.setStreamQuality(FlutterChannelPayloads.parseStreamQuality(qualityRaw))
        }
        val shuffleMode = args["shuffleMode"]?.let { raw ->
            FlutterChannelPayloads.parseShuffleMode(raw.toString().lowercase() != "off", raw)
        }
        engine.controller.setQueue(tracks, startIndex, autoPlay = autoPlay, shuffleMode = shuffleMode)
        result.success(null)
    }

    private fun handleSetSleepTimer(args: Map<*, *>, result: MethodChannel.Result) {
        val endOfTrack = args["endOfTrack"] == true
        val minutes = args["minutes"]?.let { FlutterChannelPayloads.numberToInt(it, 0) }
        cancelSleepTimerInternal(emit = false)
        if (endOfTrack) {
            sleepTimerEndOfTrack = true
            sleepEndOfTrackArmedId = SeaowMediaService.controller().snapshot.currentTrack?.id
        } else if (minutes != null && minutes > 0) {
            val totalSeconds = minutes.coerceAtMost(720) * 60
            sleepTimerRemainingSeconds = totalSeconds
            sleepTimerJob = scope.launch {
                var remaining = totalSeconds
                while (isActive && remaining > 0) {
                    delay(1000L)
                    remaining -= 1
                    if (remaining <= 0) {
                        sleepTimerRemainingSeconds = null
                        SeaowMediaService.controller().pause()
                        emitPlayerSnapshot(SeaowMediaService.controller().snapshot)
                        break
                    } else {
                        sleepTimerRemainingSeconds = remaining
                        emitPlayerSnapshot(SeaowMediaService.controller().snapshot)
                    }
                }
            }
        }
        emitPlayerSnapshot(SeaowMediaService.controller().snapshot)
        result.success(null)
    }

    private fun handleSleepEndOfTrackIfNeeded(snapshot: SeaowPlayerSnapshot) {
        if (!sleepTimerEndOfTrack) return
        val armedId = sleepEndOfTrackArmedId
        val activeId = snapshot.currentTrack?.id
        if (armedId != null && activeId != armedId) {
            sleepTimerEndOfTrack = false
            sleepEndOfTrackArmedId = null
            if (snapshot.playing) {
                mainHandler.post { SeaowMediaService.controller().pause() }
            }
        }
    }

    private fun cancelSleepTimerInternal(emit: Boolean) {
        sleepTimerJob?.cancel()
        sleepTimerJob = null
        sleepTimerRemainingSeconds = null
        sleepTimerEndOfTrack = false
        sleepEndOfTrackArmedId = null
        if (emit) emitPlayerSnapshot(SeaowMediaService.controller().snapshot)
    }

    private fun handleStartGoogleSignIn(args: Map<*, *>, result: MethodChannel.Result) {
        cancelPendingSignIn()
        pendingSignInResult = result
        val darkTheme = args["darkTheme"] != false
        val lang = args["lang"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
        val switchAccount = args["switchAccount"] == true
        authFlow.openSignIn(switchAccount = switchAccount, darkTheme = darkTheme, lang = lang)
    }

    private fun handleAuthFlowResult(flowResult: AuthFlowResult) {
        val callback = pendingSignInResult ?: return
        pendingSignInResult = null
        when (flowResult) {
            is AuthFlowResult.Cancelled -> callback.success(
                mapOf("ok" to false, "cancelled" to true, "error" to null)
            )
            is AuthFlowResult.Failed -> callback.success(
                mapOf("ok" to false, "cancelled" to false, "error" to flowResult.reason)
            )
            is AuthFlowResult.Captured -> {
                scope.launch {
                    val commitRes = withContext(Dispatchers.IO) {
                        runCatching {
                            val rt = SeaowRuntimeHost.getOrOpen(appContext)
                            rt.verifyAndCommitCookies(
                                cookieHeader = flowResult.cookieHeader,
                                authuser = flowResult.authUser,
                                pageId = flowResult.pageId,
                                cookieScopeVersion = flowResult.cookieScopeVersion
                            )
                        }
                    }
                    commitRes.onSuccess {
                        callback.success(mapOf("ok" to true, "cancelled" to false, "error" to null))
                    }.onFailure { err ->
                        callback.success(
                            mapOf("ok" to false, "cancelled" to false, "error" to (err.message ?: "auth_failed"))
                        )
                    }
                }
            }
        }
    }

    private fun cancelPendingSignIn() {
        val pending = pendingSignInResult ?: return
        pendingSignInResult = null
        runCatching {
            pending.success(mapOf("ok" to false, "cancelled" to true, "error" to null))
        }
    }

    private fun handleUpdateCheck(args: Map<String, Any?>, result: MethodChannel.Result) {
        val controller = AndroidUpdateController.get(appContext)
        val (versionName, versionCode) = resolveAppVersion()
        val channel = args["channel"]?.toString()?.trim()?.takeIf { it.isNotEmpty() }
        controller.checkForUpdates(versionName, versionCode, channel)
        scope.launch {
            val settled = withTimeoutOrNull(18_000L) {
                controller.uiState.first { !it.checking }
            } ?: controller.uiState.value
            result.success(FlutterChannelPayloads.updateStateToMap(settled))
        }
    }

    private fun handleAudioOutputsChanged(outputs: List<AudioOutputDevice>) {
        runCatching { SeaowMediaService.controller().updateLocalAudioOutputs(outputs) }
            .onFailure { Log.e(TAG, "Failed to update local audio outputs", it) }
        val payload = FlutterChannelPayloads.audioOutputsToList(outputs)
        mainHandler.post {
            if (!disposed) {
                runCatching { audioOutputSink?.success(payload) }
            }
        }
    }

    private fun emitPlayerSnapshot(snapshot: SeaowPlayerSnapshot) {
        val sink = playerSink ?: return
        val payload = FlutterChannelPayloads.playerSnapshotToMap(
            snapshot = snapshot,
            playbackError = currentPlaybackError,
            sleepTimerRemainingSeconds = sleepTimerRemainingSeconds,
            sleepTimerEndOfTrack = sleepTimerEndOfTrack
        )
        mainHandler.post {
            if (!disposed && playerSink === sink) {
                runCatching { sink.success(payload) }
            }
        }
    }

    private fun resolveAppVersion(): Pair<String, Long> {
        val pkgInfo = runCatching {
            appContext.packageManager.getPackageInfo(appContext.packageName, 0)
        }.getOrNull()
        val versionName = pkgInfo?.versionName?.takeIf { it.isNotBlank() } ?: BuildConfig.VERSION_NAME
        val versionCode = if (pkgInfo != null) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) pkgInfo.longVersionCode
            else @Suppress("DEPRECATION") pkgInfo.versionCode.toLong()
        } else {
            BuildConfig.VERSION_CODE.toLong()
        }
        return versionName to versionCode
    }
}
