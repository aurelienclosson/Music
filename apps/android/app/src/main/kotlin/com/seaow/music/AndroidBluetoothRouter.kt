package com.seaow.music

import android.bluetooth.BluetoothA2dp
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHeadset
import android.bluetooth.BluetoothProfile
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaRoute2Info
import android.media.MediaRouter2
import android.media.RouteDiscoveryPreference
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import androidx.activity.ComponentActivity
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.AudioOutputKind
import java.util.Locale

/**
 * Manages Android audio output discovery, Bluetooth A2DP/BLE/SCO routing, Car Mode disconnect
 * detection, and post-call HFP SCO volume-0 recovery for Pure Native Android.
 *
 * Invariants:
 * - Never overrides hardware `STREAM_MUSIC` volume on startup or normal playback.
 * - Guards against car hands-free kits zeroing `STREAM_MUSIC` after HFP/SCO hangup by checking
 *   at +250 ms, +900 ms, and +1800 ms and invoking [onPostCallRouteRestored].
 * - Reads `Settings.Global.DEVICE_NAME` for user-friendly local device naming in Seaow Connect.
 * - Falls back to `MediaRouter2.showSystemOutputSwitcher()` / system output dialog when Android 14+
 *   restricts direct Bluetooth/Speaker route transfers.
 */
internal class AndroidBluetoothRouter(
    private val activity: ComponentActivity,
    private val isPlaybackActive: () -> Boolean,
    private val lastPlaybackActiveAtMs: () -> Long,
    private val onAudioOutputsChanged: (List<AudioOutputDevice>) -> Unit,
    private val onBluetoothCarDisconnected: () -> Unit,
    private val onPostCallRouteRestored: (Boolean) -> Unit
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var audioDeviceCallback: AudioDeviceCallback? = null
    private var audioModeChangedListener: Any? = null
    private var mediaRouterTransferCallback: Any? = null
    private var mediaRouterRouteCallback: Any? = null
    private var bluetoothReceiverRegistered = false

    private var inPhoneCallOrSco = false
    private var lastActiveMusicVolume = -1
    private var preCallStreamMusicVolume = -1
    private var wasPlayingBeforeCall = false

    private val bluetoothDisconnectReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val action = intent?.action ?: return
            when (action) {
                AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED -> {
                    val scoState = intent.getIntExtra(
                        AudioManager.EXTRA_SCO_AUDIO_STATE,
                        AudioManager.SCO_AUDIO_STATE_ERROR
                    )
                    if (scoState == AudioManager.SCO_AUDIO_STATE_CONNECTED) {
                        onCallOrScoStarted()
                    } else if (scoState == AudioManager.SCO_AUDIO_STATE_DISCONNECTED) {
                        onCallOrScoEnded()
                    }
                }
                BluetoothHeadset.ACTION_AUDIO_STATE_CHANGED -> {
                    val audioState = intent.getIntExtra(BluetoothProfile.EXTRA_STATE, -1)
                    if (audioState == BluetoothHeadset.STATE_AUDIO_CONNECTED) {
                        onCallOrScoStarted()
                    } else if (audioState == BluetoothHeadset.STATE_AUDIO_DISCONNECTED) {
                        onCallOrScoEnded()
                    }
                }
                BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED,
                BluetoothHeadset.ACTION_CONNECTION_STATE_CHANGED -> {
                    val state = intent.getIntExtra(BluetoothProfile.EXTRA_STATE, -1)
                    if (state == BluetoothProfile.STATE_DISCONNECTED) {
                        mainHandler.postDelayed({
                            val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                            if (am == null || !hasConnectedBluetoothAudioSink(am)) {
                                onBluetoothCarDisconnected()
                            }
                            notifyAudioOutputsChanged()
                        }, 300)
                    } else if (state == BluetoothProfile.STATE_CONNECTED) {
                        mainHandler.postDelayed({ notifyAudioOutputsChanged() }, 300)
                    }
                }
                BluetoothDevice.ACTION_ACL_DISCONNECTED -> {
                    mainHandler.postDelayed({
                        val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                        if (am == null || !hasConnectedBluetoothAudioSink(am)) {
                            onBluetoothCarDisconnected()
                        }
                        notifyAudioOutputsChanged()
                    }, 350)
                }
                "android.media.VOLUME_CHANGED_ACTION" -> {
                    val stream = intent.getIntExtra("android.media.EXTRA_VOLUME_STREAM_TYPE", -1)
                    if (stream == AudioManager.STREAM_MUSIC && !inPhoneCallOrSco) {
                        val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                        if (am != null) {
                            val curVol = am.getStreamVolume(AudioManager.STREAM_MUSIC)
                            if (curVol > 0) lastActiveMusicVolume = curVol
                            notifyAudioOutputsChanged()
                        }
                    }
                }
            }
        }
    }

    fun register() {
        registerAudioCallbacks()
        registerBluetoothReceiver()
        registerMediaRouterCallbacks()
        notifyAudioOutputsChanged()
    }

    fun unregister() {
        mainHandler.removeCallbacksAndMessages(null)
        try {
            val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
            audioDeviceCallback?.let { cb -> am?.unregisterAudioDeviceCallback(cb) }
            audioDeviceCallback = null
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                (audioModeChangedListener as? AudioManager.OnModeChangedListener)?.let { ml ->
                    am?.removeOnModeChangedListener(ml)
                }
            }
            audioModeChangedListener = null
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val router = MediaRouter2.getInstance(activity)
                (mediaRouterTransferCallback as? MediaRouter2.TransferCallback)?.let {
                    router.unregisterTransferCallback(it)
                }
                (mediaRouterRouteCallback as? MediaRouter2.RouteCallback)?.let {
                    router.unregisterRouteCallback(it)
                }
            }
            mediaRouterTransferCallback = null
            mediaRouterRouteCallback = null
        } catch (_: Throwable) {
        }
        if (bluetoothReceiverRegistered) {
            bluetoothReceiverRegistered = false
            runCatching { activity.unregisterReceiver(bluetoothDisconnectReceiver) }
        }
    }

    fun snapshotActiveMusicVolume() {
        try {
            val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
            if (inPhoneCallOrSco) return
            val vol = am.getStreamVolume(AudioManager.STREAM_MUSIC)
            if (vol > 0) lastActiveMusicVolume = vol
        } catch (_: Throwable) {
        }
    }

    fun resolveUserDeviceName(): String {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N_MR1) {
                val globalName = Settings.Global.getString(
                    activity.contentResolver,
                    Settings.Global.DEVICE_NAME
                )?.trim()
                if (!globalName.isNullOrEmpty()) return globalName
            }
            val btName = Settings.Secure.getString(activity.contentResolver, "bluetooth_name")?.trim()
            if (!btName.isNullOrEmpty()) return btName
        } catch (_: Throwable) {
        }
        val model = Build.MODEL?.trim().orEmpty()
        val mfg = Build.MANUFACTURER?.trim().orEmpty()
        if (model.isNotEmpty()) {
            return if (mfg.isNotEmpty() && !model.startsWith(mfg, ignoreCase = true)) {
                "${mfg.replaceFirstChar { it.uppercase() }} $model"
            } else {
                model
            }
        }
        return "Ce téléphone"
    }

    fun discoverAudioOutputs(): List<AudioOutputDevice> {
        return try {
            val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
            val (activeKind, activeName) = resolveActiveRouteKindAndName(am)
            val discovered = ArrayList<AudioOutputDevice>()
            var markedExternalActive = false
            val seenNames = HashSet<String>()
            val outputs = am?.getDevices(AudioManager.GET_DEVICES_OUTPUTS) ?: emptyArray()
            for (dev in outputs) {
                if (!dev.isSink) continue
                val kind = when (dev.type) {
                    AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, 26, 27, 30 -> AudioOutputKind.BLUETOOTH
                    AudioDeviceInfo.TYPE_WIRED_HEADSET,
                    AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                    AudioDeviceInfo.TYPE_USB_HEADSET,
                    AudioDeviceInfo.TYPE_USB_DEVICE -> AudioOutputKind.WIRED
                    else -> continue
                }
                val rawName = dev.productName?.toString()?.trim().orEmpty()
                val label = if (rawName.isNotEmpty()) rawName else if (kind == AudioOutputKind.BLUETOOTH) "Bluetooth" else "Casque filaire"
                val key = "${kind.wireKind}:${label.lowercase(Locale.ROOT)}"
                if (!seenNames.add(key)) continue
                val matchesActive = activeKind == kind.wireKind &&
                    !markedExternalActive &&
                    (activeName.isNullOrEmpty() || activeName.equals(label, ignoreCase = true))
                if (matchesActive) markedExternalActive = true
                discovered.add(
                    AudioOutputDevice(
                        id = "android-${kind.wireKind}-${dev.id}",
                        name = label,
                        kind = kind,
                        active = matchesActive
                    )
                )
            }
            if (!markedExternalActive && (activeKind == "bluetooth" || activeKind == "wired")) {
                val idx = discovered.indexOfFirst { it.kind.wireKind == activeKind }
                if (idx >= 0) {
                    discovered[idx] = discovered[idx].copy(active = true)
                    markedExternalActive = true
                }
            }
            discovered.add(
                AudioOutputDevice(
                    id = "android-speaker",
                    name = resolveUserDeviceName(),
                    kind = AudioOutputKind.SPEAKER,
                    active = !markedExternalActive
                )
            )
            discovered
        } catch (_: Throwable) {
            listOf(AudioOutputDevice("android-speaker", "Ce téléphone", AudioOutputKind.SPEAKER, active = true))
        }
    }

    fun selectAudioOutput(outputId: String): Boolean {
        val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return false
        val wantSpeaker = outputId == "android-speaker" || outputId == "speaker"
        val (curKind, curName) = resolveActiveRouteKindAndName(am)
        val alreadyActive = if (wantSpeaker) {
            curKind == "speaker"
        } else {
            val targetSuffix = outputId.substringAfterLast('-', "")
            val targetDev = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
                .firstOrNull { it.id.toString() == targetSuffix }
            val targetName = targetDev?.productName?.toString()?.trim().orEmpty()
            curKind != "speaker" && (targetName.isEmpty() || curName.equals(targetName, ignoreCase = true))
        }
        if (alreadyActive) {
            notifyAudioOutputsChanged()
            return true
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            var attemptedDirect = false
            runCatching {
                val router = MediaRouter2.getInstance(activity)
                val candidates = buildList {
                    addAll(router.systemController.transferableRoutes)
                    addAll(router.routes)
                }
                val targetSuffix = outputId.substringAfterLast('-', "")
                val targetDevName = if (wantSpeaker) "" else {
                    am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
                        .firstOrNull { it.id.toString() == targetSuffix }
                        ?.productName?.toString()?.trim().orEmpty()
                }
                val match = candidates.firstOrNull { route ->
                    if (wantSpeaker) {
                        route.type == MediaRoute2Info.TYPE_BUILTIN_SPEAKER
                    } else {
                        val isBtOrWired = route.type == MediaRoute2Info.TYPE_BLUETOOTH_A2DP ||
                            route.type == MediaRoute2Info.TYPE_HEARING_AID ||
                            route.type == MediaRoute2Info.TYPE_WIRED_HEADSET ||
                            route.type == MediaRoute2Info.TYPE_WIRED_HEADPHONES ||
                            route.type == MediaRoute2Info.TYPE_USB_HEADSET ||
                            route.type == 26 || route.type == 27 || route.type == 30
                        isBtOrWired && (targetDevName.isEmpty() || route.name.toString().trim().equals(targetDevName, ignoreCase = true))
                    }
                }
                if (match != null) {
                    router.transferTo(match)
                    attemptedDirect = true
                }
            }
            mainHandler.postDelayed({
                val (afterKind, _) = resolveActiveRouteKindAndName(am)
                val switched = if (wantSpeaker) afterKind == "speaker" else afterKind != "speaker"
                if (!switched) openNativeOutputSwitcher()
                notifyAudioOutputsChanged()
            }, if (attemptedDirect) 140L else 0L)
            return true
        }
        runCatching {
            @Suppress("DEPRECATION")
            am.isSpeakerphoneOn = wantSpeaker
        }
        openNativeOutputSwitcher()
        notifyAudioOutputsChanged()
        return true
    }

    fun notifyAudioOutputsChanged() {
        activity.runOnUiThread {
            onAudioOutputsChanged(discoverAudioOutputs())
        }
    }

    private fun registerAudioCallbacks() {
        try {
            val audioManager = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
            val cb = object : AudioDeviceCallback() {
                override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
                    notifyAudioOutputsChanged()
                }

                override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
                    if (removedDevices == null) return
                    var a2dpOrBleRemoved = false
                    var scoRemoved = false
                    for (dev in removedDevices) {
                        if (!dev.isSink) continue
                        when (dev.type) {
                            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, 26, 27, 30 -> a2dpOrBleRemoved = true
                            AudioDeviceInfo.TYPE_BLUETOOTH_SCO -> scoRemoved = true
                        }
                    }
                    if (a2dpOrBleRemoved || (scoRemoved && !hasConnectedBluetoothAudioSink(audioManager))) {
                        activity.runOnUiThread { onBluetoothCarDisconnected() }
                    }
                    notifyAudioOutputsChanged()
                }
            }
            audioDeviceCallback = cb
            audioManager.registerAudioDeviceCallback(cb, mainHandler)

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                val modeListener = AudioManager.OnModeChangedListener { mode ->
                    when (mode) {
                        AudioManager.MODE_IN_CALL,
                        AudioManager.MODE_RINGTONE,
                        AudioManager.MODE_IN_COMMUNICATION -> onCallOrScoStarted()
                        AudioManager.MODE_NORMAL -> onCallOrScoEnded()
                    }
                }
                audioModeChangedListener = modeListener
                audioManager.addOnModeChangedListener(activity.mainExecutor, modeListener)
            }
        } catch (_: Throwable) {
        }
    }

    private fun registerBluetoothReceiver() {
        try {
            val filter = IntentFilter().apply {
                addAction(AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED)
                addAction(BluetoothHeadset.ACTION_AUDIO_STATE_CHANGED)
                addAction(BluetoothDevice.ACTION_ACL_DISCONNECTED)
                addAction(BluetoothA2dp.ACTION_CONNECTION_STATE_CHANGED)
                addAction(BluetoothHeadset.ACTION_CONNECTION_STATE_CHANGED)
                addAction("android.media.VOLUME_CHANGED_ACTION")
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                activity.registerReceiver(bluetoothDisconnectReceiver, filter, Context.RECEIVER_EXPORTED)
            } else {
                activity.registerReceiver(bluetoothDisconnectReceiver, filter)
            }
            bluetoothReceiverRegistered = true
        } catch (_: Throwable) {
        }
    }

    private fun registerMediaRouterCallbacks() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
        runCatching {
            val router = MediaRouter2.getInstance(activity)
            val transferCb = object : MediaRouter2.TransferCallback() {
                override fun onTransfer(old: MediaRouter2.RoutingController, next: MediaRouter2.RoutingController) {
                    notifyAudioOutputsChanged()
                }

                override fun onStop(controller: MediaRouter2.RoutingController) {
                    notifyAudioOutputsChanged()
                }
            }
            val routeCb = object : MediaRouter2.RouteCallback() {
                @Suppress("DEPRECATION")
                override fun onRoutesUpdated(routes: List<MediaRoute2Info>) {
                    notifyAudioOutputsChanged()
                }
            }
            mediaRouterTransferCallback = transferCb
            mediaRouterRouteCallback = routeCb
            router.registerTransferCallback(activity.mainExecutor, transferCb)
            router.registerRouteCallback(
                activity.mainExecutor,
                routeCb,
                RouteDiscoveryPreference.Builder(emptyList(), false).build()
            )
        }
    }

    private fun onCallOrScoStarted() {
        activity.runOnUiThread {
            if (!inPhoneCallOrSco) {
                runCatching {
                    val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
                    val currentVol = am?.getStreamVolume(AudioManager.STREAM_MUSIC) ?: 0
                    preCallStreamMusicVolume = when {
                        currentVol > 0 -> currentVol
                        lastActiveMusicVolume > 0 -> lastActiveMusicVolume
                        else -> -1
                    }
                }
                wasPlayingBeforeCall = AndroidMediaPolicy.wasRecentlyPlayingForCall(
                    playbackActive = isPlaybackActive(),
                    lastActiveAtMs = lastPlaybackActiveAtMs(),
                    nowMs = SystemClock.elapsedRealtime()
                )
                inPhoneCallOrSco = true
            }
        }
    }

    private fun restoreStreamVolumeIfZeroed(
        savedVol: Int,
        shouldNotifyResume: Boolean,
        resumeIfRestored: Boolean
    ) {
        var restored = false
        try {
            val am = activity.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
            val currentVol = am.getStreamVolume(AudioManager.STREAM_MUSIC)
            if (AndroidMediaPolicy.shouldRestoreStreamVolumeAfterCall(
                    wasInCall = true,
                    preCallVolume = savedVol,
                    currentVolume = currentVol
                )
            ) {
                val maxVol = am.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                am.setStreamVolume(AudioManager.STREAM_MUSIC, savedVol.coerceIn(1, maxVol), 0)
                restored = true
                Log.i("SeaowAudio", "Restored STREAM_MUSIC volume from 0 to $savedVol after call/SCO")
            }
        } catch (err: Throwable) {
            Log.w("SeaowAudio", "Failed to restore post-call volume: ${err.message}", err)
        }
        val effectiveResume = shouldNotifyResume || (restored && resumeIfRestored)
        onPostCallRouteRestored(effectiveResume)
    }

    private fun onCallOrScoEnded() {
        activity.runOnUiThread {
            if (!inPhoneCallOrSco) return@runOnUiThread
            val savedVol = preCallStreamMusicVolume
            val shouldResume = wasPlayingBeforeCall
            inPhoneCallOrSco = false
            preCallStreamMusicVolume = -1
            wasPlayingBeforeCall = false
            mainHandler.postDelayed({ restoreStreamVolumeIfZeroed(savedVol, shouldResume, shouldResume) }, 250L)
            mainHandler.postDelayed({ restoreStreamVolumeIfZeroed(savedVol, false, shouldResume) }, 900L)
            mainHandler.postDelayed({ restoreStreamVolumeIfZeroed(savedVol, false, shouldResume) }, 1800L)
        }
    }

    private fun resolveActiveRouteKindAndName(am: AudioManager?): Pair<String?, String?> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            runCatching {
                val router = MediaRouter2.getInstance(activity)
                for (route in router.systemController.selectedRoutes) {
                    val rName = route.name.toString().trim()
                    when (route.type) {
                        MediaRoute2Info.TYPE_BUILTIN_SPEAKER -> return "speaker" to rName
                        MediaRoute2Info.TYPE_BLUETOOTH_A2DP,
                        MediaRoute2Info.TYPE_HEARING_AID,
                        26, 27, 30 -> return "bluetooth" to rName
                        MediaRoute2Info.TYPE_WIRED_HEADSET,
                        MediaRoute2Info.TYPE_WIRED_HEADPHONES,
                        MediaRoute2Info.TYPE_USB_HEADSET,
                        MediaRoute2Info.TYPE_USB_DEVICE -> return "wired" to rName
                    }
                }
            }
        }
        val outputs = am?.getDevices(AudioManager.GET_DEVICES_OUTPUTS) ?: emptyArray()
        for (dev in outputs) {
            if (dev.isSink && dev.type in setOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP, 26, 27, 30)) {
                return "bluetooth" to (dev.productName?.toString()?.trim() ?: "")
            }
        }
        for (dev in outputs) {
            if (dev.isSink && dev.type in setOf(
                    AudioDeviceInfo.TYPE_WIRED_HEADSET,
                    AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
                    AudioDeviceInfo.TYPE_USB_HEADSET,
                    AudioDeviceInfo.TYPE_USB_DEVICE
                )
            ) {
                return "wired" to (dev.productName?.toString()?.trim() ?: "")
            }
        }
        return "speaker" to ""
    }

    private fun openNativeOutputSwitcher() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val opened = runCatching {
                MediaRouter2.getInstance(activity).showSystemOutputSwitcher()
            }.getOrDefault(false)
            if (opened) return
        }
        val broadcastSent = runCatching {
            val intent = Intent("com.android.systemui.action.LAUNCH_MEDIA_OUTPUT_DIALOG").apply {
                setPackage("com.android.systemui")
                putExtra("package_name", activity.packageName)
            }
            activity.sendBroadcast(intent)
            true
        }.getOrDefault(false)
        if (!broadcastSent) {
            runCatching {
                activity.startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                })
            }
        }
    }

    private fun hasConnectedBluetoothAudioSink(audioManager: AudioManager): Boolean {
        return try {
            audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any { dev ->
                dev.type == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP ||
                    dev.type == 26 || dev.type == 27 || dev.type == 30
            }
        } catch (_: Throwable) {
            false
        }
    }
}
