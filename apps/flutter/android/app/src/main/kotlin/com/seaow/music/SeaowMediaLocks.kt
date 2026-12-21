package com.seaow.music

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.PowerManager
import android.util.Log

/**
 * Manages playback continuity locks (`PARTIAL_WAKE_LOCK` + `WifiLock`) and the
 * `ACTION_AUDIO_BECOMING_NOISY` headset-unplug receiver for [SeaowMediaService].
 *
 * Invariants:
 * - Preserves `AndroidMediaPolicy.IDLE_LOCK_GRACE_MS` (3500 ms) grace release so screen-off
 *   track swaps and transient stalls never drop CPU/Wi-Fi locks mid-transition.
 * - Renews `PARTIAL_WAKE_LOCK` every 5 hours (6-hour timeout) while locks are actively wanted.
 * - Registers `ACTION_AUDIO_BECOMING_NOISY` with `Context.RECEIVER_NOT_EXPORTED` on Android 13+.
 * - Never claims Android AudioFocus (owned exclusively by Chromium WebView).
 */
internal class SeaowMediaLocks(
    private val context: Context,
    private val mainHandler: Handler,
    private val isServiceDestroyed: () -> Boolean,
    private val isPlaybackBusy: () -> Boolean,
    private val isPlayingNow: () -> Boolean,
    private val onBecomingNoisy: () -> Unit
) {
    companion object {
        private const val TAG = "SeaowMediaService"
        private const val WAKE_LOCK_TIMEOUT_MS = 6 * 60 * 60 * 1000L
        private const val WAKE_LOCK_RENEW_INTERVAL_MS = 5 * 60 * 60 * 1000L
    }

    private var wakeLock: PowerManager.WakeLock? = null
    private var wifiLock: WifiManager.WifiLock? = null
    private var noisyReceiverRegistered = false
    private var locksWanted = false
    private var graceReleaseScheduled = false

    private val wakeLockRenewal = object : Runnable {
        override fun run() {
            if (!isServiceDestroyed() && locksWanted) {
                try {
                    wakeLock?.acquire(WAKE_LOCK_TIMEOUT_MS)
                } catch (err: Throwable) {
                    Log.w(TAG, "WakeLock renewal failed: ${err.message}", err)
                }
                mainHandler.postDelayed(this, WAKE_LOCK_RENEW_INTERVAL_MS)
            }
        }
    }

    private val graceLockRelease = Runnable {
        graceReleaseScheduled = false
        if (!isServiceDestroyed() && !isPlaybackBusy()) {
            releaseLocks()
            unregisterNoisyReceiver()
        }
    }

    private val becomingNoisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY && isPlayingNow()) {
                onBecomingNoisy()
            }
        }
    }

    init {
        val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        wakeLock = pm?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SeaowMusic::AudioPlaybackWakeLock")?.apply {
            setReferenceCounted(false)
        }
        val wm = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            @Suppress("DEPRECATION")
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        wifiLock = wm?.createWifiLock(mode, "SeaowMusic::AudioWifiLock")?.apply {
            setReferenceCounted(false)
        }
    }

    fun cancelGraceLockRelease() {
        if (graceReleaseScheduled) {
            graceReleaseScheduled = false
            mainHandler.removeCallbacks(graceLockRelease)
        }
    }

    fun scheduleGraceLockRelease() {
        if (graceReleaseScheduled) return
        graceReleaseScheduled = true
        mainHandler.postDelayed(graceLockRelease, AndroidMediaPolicy.IDLE_LOCK_GRACE_MS)
    }

    fun acquireLocks() {
        cancelGraceLockRelease()
        locksWanted = true
        mainHandler.removeCallbacks(wakeLockRenewal)
        try {
            wakeLock?.acquire(WAKE_LOCK_TIMEOUT_MS)
            mainHandler.postDelayed(wakeLockRenewal, WAKE_LOCK_RENEW_INTERVAL_MS)
            if (wifiLock?.isHeld == false) {
                wifiLock?.acquire()
            }
        } catch (err: Throwable) {
            Log.w(TAG, "Failed to acquire playback locks: ${err.message}", err)
        }
    }

    fun releaseLocks() {
        cancelGraceLockRelease()
        locksWanted = false
        mainHandler.removeCallbacks(wakeLockRenewal)
        try {
            if (wakeLock?.isHeld == true) wakeLock?.release()
            if (wifiLock?.isHeld == true) wifiLock?.release()
        } catch (err: Throwable) {
            Log.w(TAG, "Failed to release playback locks: ${err.message}", err)
        }
    }

    fun registerNoisyReceiver() {
        if (noisyReceiverRegistered) return
        try {
            val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.registerReceiver(becomingNoisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                context.registerReceiver(becomingNoisyReceiver, filter)
            }
            noisyReceiverRegistered = true
        } catch (_: Throwable) {
        }
    }

    fun unregisterNoisyReceiver() {
        if (!noisyReceiverRegistered) return
        noisyReceiverRegistered = false
        try {
            context.unregisterReceiver(becomingNoisyReceiver)
        } catch (_: Throwable) {
        }
    }
}
