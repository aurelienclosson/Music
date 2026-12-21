package com.seaow.music

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import androidx.annotation.OptIn
import androidx.core.view.WindowCompat
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

/**
 * Unified Flutter Material Design 3 [MainActivity] for Seaow Music Android (`com.seaow.music`).
 *
 * Uses standard [FlutterActivity] (no FragmentManager/FragmentFactory reflection), binds a
 * Media3 [MediaController] to [SeaowMediaService] so Android/One UI lockscreen & media controls
 * stay active during screen-off playback, and guards all native startup hooks so OEM quirks
 * never abort cold launch.
 */
@OptIn(UnstableApi::class)
class MainActivity : FlutterActivity() {

    companion object {
        private const val TAG = "SeaowMainActivity"
        private const val REQ_POST_NOTIFICATIONS = 2403
    }

    private var platformBridge: FlutterPlatformBridge? = null
    private var mediaControllerFuture: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        runCatching { volumeControlStream = AudioManager.STREAM_MUSIC }
        runCatching { WindowCompat.setDecorFitsSystemWindows(window, false) }
            .onFailure { Log.w(TAG, "Edge-to-edge setup skipped: ${it.message}") }
        runCatching {
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        }
        runCatching { requestNotificationPermissionIfNeeded() }
        runCatching { bindMediaSessionController() }
        runCatching { AndroidUpdateController.get(this) }
            .onFailure { Log.w(TAG, "Update controller warmup skipped: ${it.message}") }
        runCatching { handleConnectDeepLinkIntent(intent) }
    }

    private fun requestNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
            return
        }
        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), REQ_POST_NOTIFICATIONS)
    }

    private fun bindMediaSessionController() {
        if (mediaControllerFuture != null) return
        val token = SessionToken(this, ComponentName(this, SeaowMediaService::class.java))
        mediaControllerFuture = MediaController.Builder(this, token).buildAsync()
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
        runCatching {
            mediaControllerFuture?.let { MediaController.releaseFuture(it) }
            mediaControllerFuture = null
        }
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
