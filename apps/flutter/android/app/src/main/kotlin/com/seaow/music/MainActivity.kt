package com.seaow.music

import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Bundle
import android.view.KeyEvent
import androidx.annotation.OptIn
import androidx.core.view.WindowCompat
import androidx.media3.common.util.UnstableApi
import io.flutter.embedding.android.FlutterFragmentActivity
import io.flutter.embedding.engine.FlutterEngine

/**
 * Unified Flutter Material Design 3 [MainActivity] for Seaow Music Android v2.4.0 (`com.seaow.music`).
 *
 * Bridges Flutter's UI to the hardened native Android services:
 * - [FlutterPlatformBridge] (`MethodChannel` + 4 `EventChannel`s) for Media3 foreground playback,
 *   ephemeral Google OAuth WebView dialog, Bluetooth/wired audio routing, and self-hosted APK OTA.
 * - [SeaowVideoClipViewFactory] (`PlatformView` `"seaow/video_clip_view"`) for muted video clips.
 * - `seaow://connect/pair?...` deep-link forwarding on both cold launch and `onNewIntent`.
 */
@OptIn(UnstableApi::class)
class MainActivity : FlutterFragmentActivity() {

    private var platformBridge: FlutterPlatformBridge? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        runCatching {
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        }
        AndroidUpdateController.get(this)
        handleConnectDeepLinkIntent(intent)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        platformBridge?.dispose()
        val bridge = FlutterPlatformBridge(
            activity = this,
            messenger = flutterEngine.dartExecutor.binaryMessenger
        )
        platformBridge = bridge

        flutterEngine.platformViewsController.registry.registerViewFactory(
            SeaowVideoClipViewFactory.VIEW_TYPE,
            SeaowVideoClipViewFactory(lifecycleOwner = this)
        )

        handleConnectDeepLinkIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleConnectDeepLinkIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        AndroidUpdateController.get(this).onResume(this)
        platformBridge?.onResume()
    }

    override fun onPause() {
        AndroidUpdateController.get(this).onPause(this)
        super.onPause()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event?.repeatCount == 0) {
            val handled = SeaowMediaService.controller().handleHardwareMediaButton(keyCode)
            if (handled != null) return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onDestroy() {
        AndroidUpdateController.get(this).onPause(this)
        platformBridge?.dispose()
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
