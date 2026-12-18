package com.seaow.music

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import android.view.KeyEvent

/**
 * Explicit MediaButton BroadcastReceiver for Bluetooth/headset media keys after pause or screen-off.
 * Strictly validates ACTION_MEDIA_BUTTON + KeyEvent ACTION_DOWN media keycodes and refuses FGS wake
 * when SeaowMediaService has no active media session.
 */
class SeaowMediaButtonReceiver : BroadcastReceiver() {
    companion object {
        private const val TAG = "SeaowMediaBtnReceiver"
    }

    override fun onReceive(context: Context?, intent: Intent?) {
        if (context == null || intent == null) return
        if (intent.action != Intent.ACTION_MEDIA_BUTTON) return

        val keyEvent = extractKeyEvent(intent) ?: return
        if (keyEvent.action != KeyEvent.ACTION_DOWN || keyEvent.repeatCount > 0) return
        if (AndroidMediaPolicy.resolveMediaButtonAction(keyEvent.keyCode, isPlaying = false) == null) return

        if (!AndroidMediaPolicy.shouldAcceptServiceMediaWake(SeaowMediaService.hasResumableMediaSession(context))) {
            Log.d(TAG, "Ignoring ACTION_MEDIA_BUTTON(${keyEvent.keyCode}) with no active or resumable media session")
            return
        }

        val serviceIntent = Intent(context, SeaowMediaService::class.java).apply {
            action = SeaowMediaService.ACTION_MEDIA_BUTTON
            putExtra(Intent.EXTRA_KEY_EVENT, keyEvent)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                putExtra(SeaowMediaService.EXTRA_STARTED_FOREGROUND, true)
            }
        }

        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(serviceIntent)
            } else {
                context.startService(serviceIntent)
            }
        } catch (err: Throwable) {
            Log.w(TAG, "Failed to forward ACTION_MEDIA_BUTTON to SeaowMediaService: ${err.message}", err)
        }
    }

    private fun extractKeyEvent(intent: Intent): KeyEvent? {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT)
            }
        } catch (_: Throwable) {
            null
        }
    }
}
