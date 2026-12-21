package com.seaow.music

import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import androidx.annotation.OptIn
import androidx.core.view.WindowCompat
import androidx.media3.common.util.UnstableApi
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

/**
 * Unified Flutter Material Design 3 [MainActivity] for Seaow Music Android (`com.seaow.music`).
 *
 * Uses standard [FlutterActivity] (no FragmentManager/FragmentFactory reflection) and guards all
 * native startup hooks so device-specific OEM quirks never abort cold launch.
 */
@OptIn(UnstableApi::class)
class MainActivity : FlutterActivity() {

    companion object {
        private const val TAG = "SeaowMainActivity"
    }

    private var platformBridge: FlutterPlatformBridge? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        runCatching { WindowCompat.setDecorFitsSystemWindows(window, false) }
            .onFailure { Log.w(TAG, "Edge-to-edge setup skipped: ${it.message}") }
        runCatching {
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        }
        runCatching { AndroidUpdateController.get(this) }
            .onFailure { Log.w(TAG, "Update controller warmup skipped: ${it.message}") }
        runCatching { handleConnectDeepLinkIntent(intent) }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        runCatching { platformBridge?.dispose() }
        runCatching {
            val bridge = FlutterPlatformBridge(
                activity = this,
                messenger = flutterEngine.dartExecutor.binaryMessenger
            )
            platformBridge = bridge
        }.onFailure { err ->
            Log.e(TAG, "Failed to initialize FlutterPlatformBridge", err)
        }

        runCatching {
            flutterEngine.platformViewsController.registry.registerViewFactory(
                SeaowVideoClipViewFactory.VIEW_TYPE,
                SeaowVideoClipViewFactory(lifecycleOwner = this)
            )
        }.onFailure { err ->
            Log.e(TAG, "Failed to register SeaowVideoClipViewFactory", err)
        }

        runCatching { handleConnectDeepLinkIntent(intent) }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        runCatching { handleConnectDeepLinkIntent(intent) }
    }

    override fun onResume() {
        super.onResume()
        runCatching { AndroidUpdateController.get(this).onResume(this) }
        runCatching { platformBridge?.onResume() }
    }

    override fun onPause() {
        runCatching { AndroidUpdateController.get(this).onPause(this) }
        super.onPause()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event?.repeatCount == 0) {
            val handled = runCatching {
                SeaowMediaService.controller().handleHardwareMediaButton(keyCode)
            }.getOrNull()
            if (handled != null) return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onDestroy() {
        runCatching { AndroidUpdateController.get(this).onPause(this) }
        runCatching { platformBridge?.dispose() }
        platformBridge = null
        super.onDestroy()
    }

    private fun handleConnectDeepLinkIntent(incoming: Intent?) {
        if (incoming?.action != Intent.ACTION_VIEW) return
        val canonical = AndroidSecurityPolicy.canonicalConnectDeepLink(incoming.dataString) ?: return
        incoming.data = null
        AndroidMediaDispatch.dispatchConnectDeepLink(canonical)
    }
}
