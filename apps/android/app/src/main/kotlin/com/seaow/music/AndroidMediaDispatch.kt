package com.seaow.music

import android.os.SystemClock
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow

/**
 * Pure native event dispatcher connecting Android receivers (`SeaowMediaButtonReceiver`,
 * `MainActivity` deep links, `AndroidUpdateController`) to `SeaowMediaService` and
 * `SeaowAppViewModel` with zero WebView or JavaScript evaluation paths.
 *
 * Invariants:
 * - Preserves bounded `PendingMediaAction` TTL via [AndroidMediaPolicy.shouldDispatchPendingMediaAction].
 * - Never acquires duplicate AudioFocus or touches any WebView.
 */
internal object AndroidMediaDispatch {

    data class NativeMediaAction(
        val action: String,
        val seekSeconds: Double? = null,
        val extraPayload: String? = null,
        val enqueuedAtMs: Long = SystemClock.elapsedRealtime()
    )

    private val pendingLock = Any()
    private var pendingAction: NativeMediaAction? = null

    @Volatile
    private var mediaActionListener: ((NativeMediaAction) -> Unit)? = null

    private val _deepLinkEvents = MutableSharedFlow<String>(extraBufferCapacity = 4)
    val deepLinkEvents: SharedFlow<String> = _deepLinkEvents.asSharedFlow()

    @Volatile
    private var pendingDeepLinkUri: String? = null

    fun setMediaActionListener(listener: ((NativeMediaAction) -> Unit)?) {
        mediaActionListener = listener
        if (listener != null) {
            drainPendingMediaAction(listener)
        }
    }

    fun dispatchMediaAction(
        action: String,
        seekSeconds: Double? = null,
        extraPayload: String? = null
    ) {
        val event = NativeMediaAction(
            action = action,
            seekSeconds = seekSeconds,
            extraPayload = extraPayload,
            enqueuedAtMs = SystemClock.elapsedRealtime()
        )
        val listener = mediaActionListener
        if (listener != null) {
            listener(event)
            return
        }
        synchronized(pendingLock) {
            pendingAction = event
        }
    }

    fun dispatchConnectDeepLink(canonicalUri: String) {
        pendingDeepLinkUri = canonicalUri
        if (_deepLinkEvents.tryEmit(canonicalUri)) {
            pendingDeepLinkUri = null
        }
    }

    fun consumePendingDeepLink(): String? {
        val uri = pendingDeepLinkUri ?: return null
        pendingDeepLinkUri = null
        return uri
    }

    private fun drainPendingMediaAction(listener: (NativeMediaAction) -> Unit) {
        val pending = synchronized(pendingLock) {
            val current = pendingAction ?: return
            pendingAction = null
            val valid = AndroidMediaPolicy.shouldDispatchPendingMediaAction(
                action = current.action,
                enqueuedAtMs = current.enqueuedAtMs,
                nowMs = SystemClock.elapsedRealtime()
            )
            if (!valid) return
            current
        }
        listener(pending)
    }
}
