package com.seaow.music

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat
import org.json.JSONObject

/**
 * Coordinates bidirectional media and update dispatch between native Android components
 * (`SeaowMediaService`, `AndroidUpdateController`) and the trusted main Tauri `WebView`.
 *
 * Invariants:
 * - Inbound media actions arriving while the Activity or `WebView` is not yet ready are held in a
 *   single-slot `PendingMediaAction` buffer bounded by `AndroidMediaPolicy.PENDING_MEDIA_ACTION_TTL_MS`.
 * - Wakes `WebView.onResume()` and `WebView.resumeTimers()` before evaluating JS media actions so
 *   screen-off hardware media keys execute reliably.
 * - Never executes JavaScript unless `MainActivity.trustedMainWebView()` confirms the trusted origin.
 */
internal object AndroidMediaDispatch {
    private const val TAG = "SeaowMedia"
    private const val DRAIN_RETRY_DELAY_MS = 200L
    private const val MAX_CATALOG_JSON_BYTES = 262_144

    private data class PendingMediaAction(
        val action: String,
        val seekSeconds: Double?,
        val extraPayload: String?,
        val enqueuedAtMs: Long,
        val hasActiveSession: Boolean
    )

    private val pendingMediaLock = Any()
    private var pendingMediaAction: PendingMediaAction? = null

    private val pendingMediaDrainRunnable = Runnable {
        MainActivity.currentActivity?.get()?.let { activity ->
            drainPendingMediaAction(activity)
        }
    }

    private fun storePendingMediaAction(
        action: String,
        seekSeconds: Double?,
        extraPayload: String?,
        hasActiveSession: Boolean,
        explicitEnqueuedAtMs: Long? = null
    ) {
        synchronized(pendingMediaLock) {
            val nowMs = SystemClock.elapsedRealtime()
            val enqueuedAtMs = explicitEnqueuedAtMs?.takeIf {
                AndroidMediaPolicy.shouldDispatchPendingMediaAction(action, it, nowMs)
            } ?: nowMs
            pendingMediaAction = PendingMediaAction(
                action = action,
                seekSeconds = seekSeconds,
                extraPayload = extraPayload,
                enqueuedAtMs = enqueuedAtMs,
                hasActiveSession = hasActiveSession
            )
        }
    }

    fun dispatchAndroidUpdate(jsonPayload: String) {
        val activity = MainActivity.currentActivity?.get() ?: return
        activity.runOnUiThread {
            val webView = MainActivity.trustedMainWebView() ?: return@runOnUiThread
            webView.evaluateJavascript(
                "window.__SEAOW_ON_ANDROID_UPDATE__ && window.__SEAOW_ON_ANDROID_UPDATE__($jsonPayload);",
                null
            )
        }
    }

    fun dispatchMediaAction(
        action: String,
        seekSeconds: Double? = null,
        extraPayload: String? = null,
        hasActiveSession: Boolean = false
    ) {
        dispatchMediaActionInternal(
            action = action,
            seekSeconds = seekSeconds,
            extraPayload = extraPayload,
            hasActiveSession = hasActiveSession,
            enqueuedAtMs = null
        )
    }

    private fun dispatchMediaActionInternal(
        action: String,
        seekSeconds: Double?,
        extraPayload: String?,
        hasActiveSession: Boolean,
        enqueuedAtMs: Long?
    ) {
        val activity = MainActivity.currentActivity?.get()
        if (activity == null) {
            storePendingMediaAction(action, seekSeconds, extraPayload, hasActiveSession, enqueuedAtMs)
            return
        }
        activity.runOnUiThread {
            val webView = MainActivity.trustedMainWebView()
            if (webView == null) {
                storePendingMediaAction(action, seekSeconds, extraPayload, hasActiveSession, enqueuedAtMs)
                schedulePendingMediaDrain(activity)
                return@runOnUiThread
            }
            val attemptAtMs = enqueuedAtMs ?: SystemClock.elapsedRealtime()
            // Wake WebView timers & AudioContext before dispatching JS media action when screen-off/paused.
            webView.onResume()
            webView.resumeTimers()
            val knownSession = hasActiveSession ||
                activity.mediaServiceExpectedRunning ||
                activity.playbackActive
            if (AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch(action, knownSession)) {
                activity.playbackActive = true
                activity.lastPlaybackActiveAtMs = SystemClock.elapsedRealtime()
            }
            val quotedAction = JSONObject.quote(action)
            val arg = when {
                seekSeconds != null && seekSeconds.isFinite() -> seekSeconds.toString()
                extraPayload != null -> JSONObject.quote(extraPayload)
                else -> "undefined"
            }
            webView.evaluateJavascript(
                "(function(){if(typeof window.__SEAOW_MEDIA_ACTION__==='function'){window.__SEAOW_MEDIA_ACTION__($quotedAction,$arg);return '1';}return '0';})();"
            ) { raw ->
                if (raw?.trim()?.removeSurrounding("\"") != "1") {
                    val nowMs = SystemClock.elapsedRealtime()
                    if (AndroidMediaPolicy.shouldDispatchPendingMediaAction(action, attemptAtMs, nowMs)) {
                        storePendingMediaAction(action, seekSeconds, extraPayload, hasActiveSession, attemptAtMs)
                        schedulePendingMediaDrain(activity)
                    }
                }
            }
        }
    }

    fun schedulePendingMediaDrain(activity: MainActivity) {
        activity.mainHandler.removeCallbacks(pendingMediaDrainRunnable)
        activity.mainHandler.postDelayed(pendingMediaDrainRunnable, DRAIN_RETRY_DELAY_MS)
    }

    fun drainPendingMediaAction(activity: MainActivity) {
        val pending = synchronized(pendingMediaLock) {
            val current = pendingMediaAction ?: return
            val valid = AndroidMediaPolicy.shouldDispatchPendingMediaAction(
                action = current.action,
                enqueuedAtMs = current.enqueuedAtMs,
                nowMs = SystemClock.elapsedRealtime()
            )
            if (!valid) {
                pendingMediaAction = null
                return
            }
            if (MainActivity.trustedMainWebView() == null) {
                schedulePendingMediaDrain(activity)
                return
            }
            pendingMediaAction = null
            current
        }
        dispatchMediaActionInternal(
            action = pending.action,
            seekSeconds = pending.seekSeconds,
            extraPayload = pending.extraPayload,
            hasActiveSession = pending.hasActiveSession,
            enqueuedAtMs = pending.enqueuedAtMs
        )
    }

    fun handleUpdateMedia(activity: MainActivity, payloadJson: String) {
        val payload = AndroidMediaPolicy.parseMediaPayload(payloadJson)
        val active = payload?.playing == true || payload?.buffering == true
        activity.playbackActive = active
        if (active) {
            activity.lastPlaybackActiveAtMs = SystemClock.elapsedRealtime()
            activity.bluetoothRouter.snapshotActiveMusicVolume()
            MainActivity.mainWebViewRef?.get()?.onResume()
            MainActivity.mainWebViewRef?.get()?.resumeTimers()
        }
        val dispatchMode = AndroidMediaPolicy.decideUpdateDispatch(payload, Build.VERSION.SDK_INT)
        if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.SKIP) return
        if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.BACKGROUND_ONLY &&
            !activity.mediaServiceExpectedRunning &&
            payload?.title.isNullOrBlank()
        ) {
            return
        }
        val intent = Intent(activity, SeaowMediaService::class.java).apply {
            action = SeaowMediaService.ACTION_UPDATE
            putExtra(SeaowMediaService.EXTRA_PAYLOAD, payloadJson)
            if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND) {
                putExtra(SeaowMediaService.EXTRA_STARTED_FOREGROUND, true)
            }
        }
        try {
            if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND) {
                ContextCompat.startForegroundService(activity, intent)
                activity.mediaServiceExpectedRunning = true
            } else {
                activity.startService(intent)
                activity.mediaServiceExpectedRunning = !payload?.title.isNullOrBlank()
            }
        } catch (err: Throwable) {
            Log.w(TAG, "updateMedia dispatch failed ($dispatchMode): ${err.message}", err)
        }
    }

    fun handleSetPlaybackActive(activity: MainActivity, active: Boolean) {
        activity.playbackActive = active
        if (active) {
            activity.lastPlaybackActiveAtMs = SystemClock.elapsedRealtime()
            activity.bluetoothRouter.snapshotActiveMusicVolume()
            MainActivity.mainWebViewRef?.get()?.onResume()
            MainActivity.mainWebViewRef?.get()?.resumeTimers()
        }
        val dispatchMode = AndroidMediaPolicy.decideActiveDispatch(
            active = active,
            serviceExpectedRunning = activity.mediaServiceExpectedRunning,
            sdkInt = Build.VERSION.SDK_INT
        )
        if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.SKIP) return
        val intent = Intent(activity, SeaowMediaService::class.java).apply {
            action = SeaowMediaService.ACTION_ACTIVE
            putExtra(SeaowMediaService.EXTRA_ACTIVE, active)
            if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND) {
                putExtra(SeaowMediaService.EXTRA_STARTED_FOREGROUND, true)
            }
        }
        try {
            if (dispatchMode == AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND) {
                ContextCompat.startForegroundService(activity, intent)
                activity.mediaServiceExpectedRunning = true
            } else {
                activity.startService(intent)
            }
        } catch (err: Throwable) {
            Log.w(TAG, "setPlaybackActive($active) dispatch failed ($dispatchMode): ${err.message}", err)
        }
    }

    fun handleUpdateMediaCatalog(activity: MainActivity, catalogJson: String) {
        if (catalogJson.length > MAX_CATALOG_JSON_BYTES) return
        runCatching {
            activity.getSharedPreferences(SeaowMediaService.PREFS_CATALOG, Context.MODE_PRIVATE)
                .edit()
                .putString(SeaowMediaService.KEY_CATALOG_JSON, catalogJson)
                .apply()
        }
        if (activity.mediaServiceExpectedRunning) {
            try {
                val intent = Intent(activity, SeaowMediaService::class.java).apply {
                    action = SeaowMediaService.ACTION_UPDATE_CATALOG
                    putExtra(SeaowMediaService.EXTRA_CATALOG, catalogJson)
                }
                activity.startService(intent)
            } catch (_: Throwable) {
            }
        }
    }
}
