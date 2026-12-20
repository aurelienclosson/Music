package com.seaow.music

import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.annotation.OptIn
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.ViewModelProvider
import androidx.media3.common.util.UnstableApi
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.ui.SeaowAppViewModel
import com.seaow.music.ui.navigation.SeaowMobileShell

/**
 * Pure Native Jetpack Compose [MainActivity] for Seaow Music Android v2.0.0 (`com.seaow.music`).
 *
 * Replaces the legacy `TauriActivity` WebView shell with a 100% native Compose + Media3 + Rust
 * `FfiSeaowRuntime` architecture:
 * - Zero persistent `WebView` at startup (ephemeral Google OAuth dialog is allocated strictly on
 *   sign-in/account-switch via [AndroidAuthFlow] and destroyed immediately after cookie capture).
 * - Delegates Bluetooth/wired output discovery, Car Mode disconnect, and post-call HFP/SCO
 *   volume-0 recovery to [AndroidBluetoothRouter].
 * - Connects `seaow://connect/pair?code=...` deep links to [AndroidMediaDispatch] and wires
 *   [AndroidUpdateController] lifecycle hooks cleanly.
 */
@OptIn(UnstableApi::class)
class MainActivity : ComponentActivity() {

    private lateinit var viewModel: SeaowAppViewModel
    private lateinit var bluetoothRouter: AndroidBluetoothRouter
    private lateinit var authFlow: AndroidAuthFlow

    @Volatile private var lastPlaybackActiveAtMs: Long = 0L

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        viewModel = ViewModelProvider(this)[SeaowAppViewModel::class.java]
        authFlow = AndroidAuthFlow(this) { result ->
            viewModel.handleAuthFlowResult(result)
        }
        bluetoothRouter = AndroidBluetoothRouter(
            activity = this,
            isPlaybackActive = { viewModel.playerSnapshot.value.playing },
            lastPlaybackActiveAtMs = { lastPlaybackActiveAtMs },
            onAudioOutputsChanged = { outputs -> viewModel.updateDiscoveredAudioOutputs(outputs) },
            onBluetoothCarDisconnected = { viewModel.onBluetoothDisconnected() },
            onPostCallRouteRestored = { shouldResume ->
                if (shouldResume && !viewModel.playerSnapshot.value.playing) {
                    viewModel.playerController.play()
                }
            }
        ).also { it.register() }

        handleConnectDeepLinkIntent(intent)
        AndroidUpdateController.get(this)

        val pkgInfo = runCatching { packageManager.getPackageInfo(packageName, 0) }.getOrNull()
        val versionName = pkgInfo?.versionName ?: BuildConfig.VERSION_NAME
        val versionCode = if (pkgInfo != null) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) pkgInfo.longVersionCode
            else @Suppress("DEPRECATION") pkgInfo.versionCode.toLong()
        } else {
            BuildConfig.VERSION_CODE.toLong()
        }

        setContent {
            val themeMode by viewModel.themeMode.collectAsState()
            val snapshot by viewModel.playerSnapshot.collectAsState()
            val carMode by viewModel.carMode.collectAsState()

            LaunchedEffect(snapshot.playing, snapshot.buffering) {
                if (snapshot.playing || snapshot.buffering) {
                    lastPlaybackActiveAtMs = SystemClock.elapsedRealtime()
                    bluetoothRouter.snapshotActiveMusicVolume()
                }
            }

            LaunchedEffect(snapshot.focusMode, carMode) {
                applyWindowMode(focusMode = snapshot.focusMode, carMode = carMode)
            }

            SeaowTheme(mode = themeMode) {
                SeaowMobileShell(
                    viewModel = viewModel,
                    appVersionName = versionName,
                    appVersionCode = versionCode,
                    onRequestSignIn = { switchAccount ->
                        authFlow.openSignIn(switchAccount = switchAccount)
                    },
                    onSelectLocalAudioOutput = { outputId ->
                        viewModel.playerController.selectLocalAudioOutput(outputId)
                        bluetoothRouter.selectAudioOutput(outputId)
                    }
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleConnectDeepLinkIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        AndroidUpdateController.get(this).onResume(this)
        if (::bluetoothRouter.isInitialized) {
            bluetoothRouter.notifyAudioOutputsChanged()
        }
    }

    override fun onPause() {
        AndroidUpdateController.get(this).onPause(this)
        super.onPause()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (event?.repeatCount == 0 && ::viewModel.isInitialized) {
            val handled = viewModel.playerController.handleHardwareMediaButton(keyCode)
            if (handled != null) return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onDestroy() {
        AndroidUpdateController.get(this).onPause(this)
        if (::authFlow.isInitialized) authFlow.dispose()
        if (::bluetoothRouter.isInitialized) bluetoothRouter.unregister()
        super.onDestroy()
    }

    private fun handleConnectDeepLinkIntent(incoming: Intent?) {
        if (incoming?.action != Intent.ACTION_VIEW) return
        val canonical = AndroidSecurityPolicy.canonicalConnectDeepLink(incoming.dataString) ?: return
        incoming.data = null
        AndroidMediaDispatch.dispatchConnectDeepLink(canonical)
    }

    private fun applyWindowMode(focusMode: Boolean, carMode: Boolean) {
        runCatching {
            val keepScreenOn = focusMode || carMode
            if (keepScreenOn) {
                window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            requestedOrientation = if (carMode) {
                ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR
            } else {
                ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            }
        }
    }
}
