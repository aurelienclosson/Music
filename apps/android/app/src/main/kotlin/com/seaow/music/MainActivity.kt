package com.seaow.music

import android.annotation.SuppressLint
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.WindowManager
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.json.JSONObject
import java.lang.ref.WeakReference
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Main Android Activity for Seaow Music.
 *
 * Serves as the thin `TauriActivity` lifecycle and window-mode orchestrator, delegating:
 * - `@JavascriptInterface` bridge calls (`window.__SEAOW_ANDROID__`) to [AndroidWebViewBridge]
 * - Media & update dispatch + `PendingMediaAction` buffering to [AndroidMediaDispatch]
 * - Audio output routing, Bluetooth disconnect, and post-call volume recovery to [AndroidBluetoothRouter]
 * - Google / YouTube Music OAuth WebView & cookie clearing to [AndroidAuthFlow]
 *
 * Invariants:
 * - Keeps WebView audio and JS timers alive in background ONLY while playback is active.
 * - Enforces strict UI-thread origin checks (`trustedMainWebView()`) on every bridge method and callback.
 */
class MainActivity : TauriActivity() {

    private var carModeEnabled = false
    private var focusModeEnabled = false
    private var carModeAutoOffBluetooth = true
    private var clipModeEnabled = false
    private var videoFullscreenEnabled = false

    @Volatile internal var playbackActive = false
    @Volatile internal var lastPlaybackActiveAtMs: Long = 0L
    @Volatile internal var mediaServiceExpectedRunning = false
    @Volatile private var pendingDeepLinkUri: String? = null

    internal val mainHandler = Handler(Looper.getMainLooper())
    internal lateinit var bluetoothRouter: AndroidBluetoothRouter
    internal lateinit var authFlow: AndroidAuthFlow

    companion object {
        const val EXTRA_WAKE_MEDIA_ACTION = "com.seaow.music.extra.WAKE_MEDIA_ACTION"
        const val EXTRA_WAKE_MEDIA_PAYLOAD = "com.seaow.music.extra.WAKE_MEDIA_PAYLOAD"

        internal var currentActivity: WeakReference<MainActivity>? = null
        internal var mainWebViewRef: WeakReference<WebView>? = null

        fun isActivityAlive(): Boolean {
            val act = currentActivity?.get() ?: return false
            return !act.isFinishing && !act.isDestroyed
        }

        // Called only on the UI thread, immediately before delivering native data or acting on JS bridge calls.
        internal fun trustedMainWebView(): WebView? = mainWebViewRef?.get()?.takeIf {
            AndroidSecurityPolicy.isTrustedAppUrl(it.url ?: "", BuildConfig.DEBUG)
        }

        fun dispatchAndroidUpdate(jsonPayload: String) {
            AndroidMediaDispatch.dispatchAndroidUpdate(jsonPayload)
        }

        fun dispatchMediaAction(
            action: String,
            seekSeconds: Double? = null,
            extraPayload: String? = null,
            hasActiveSession: Boolean = false
        ) {
            AndroidMediaDispatch.dispatchMediaAction(
                action = action,
                seekSeconds = seekSeconds,
                extraPayload = extraPayload,
                hasActiveSession = hasActiveSession
            )
        }
    }

    internal fun isTrustedBridgeSync(): Boolean {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            return trustedMainWebView() != null
        }
        val trusted = AtomicBoolean(false)
        val latch = CountDownLatch(1)
        mainHandler.post {
            trusted.set(trustedMainWebView() != null)
            latch.countDown()
        }
        return runCatching { latch.await(250, TimeUnit.MILLISECONDS) && trusted.get() }.getOrDefault(false)
    }

    internal fun runIfTrusted(block: () -> Unit) {
        runOnUiThread {
            if (trustedMainWebView() == null) return@runOnUiThread
            block()
        }
    }

    internal fun setFocusMode(enabled: Boolean) {
        focusModeEnabled = enabled
        applyWindowMode()
    }

    internal fun setCarMode(enabled: Boolean) {
        carModeEnabled = enabled
        applyWindowMode()
    }

    internal fun setCarModeAutoOffBluetooth(enabled: Boolean) {
        carModeAutoOffBluetooth = enabled
        try {
            getSharedPreferences("seaow_car_prefs", MODE_PRIVATE)
                .edit()
                .putBoolean("auto_off_bt", enabled)
                .apply()
        } catch (_: Throwable) {
        }
    }

    internal fun setClipMode(enabled: Boolean) {
        clipModeEnabled = enabled
        applyWindowMode()
    }

    internal fun setVideoFullscreen(enabled: Boolean) {
        videoFullscreenEnabled = enabled
        applyWindowMode()
    }

    internal fun consumePendingDeepLinkValue(): String {
        val uri = pendingDeepLinkUri ?: return ""
        pendingDeepLinkUri = null
        return uri
    }

    internal fun onBluetoothCarDisconnected() {
        runOnUiThread {
            if (carModeEnabled && carModeAutoOffBluetooth) {
                carModeEnabled = false
                applyWindowMode()
            }
            val webView = trustedMainWebView() ?: return@runOnUiThread
            webView.evaluateJavascript(
                "window.__SEAOW_ON_ANDROID_BT_DISCONNECT__ && window.__SEAOW_ON_ANDROID_BT_DISCONNECT__();",
                null
            )
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        currentActivity = WeakReference(this)
        try {
            carModeAutoOffBluetooth = getSharedPreferences("seaow_car_prefs", MODE_PRIVATE)
                .getBoolean("auto_off_bt", true)
            requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            val bg = Color.parseColor("#07070B")
            @Suppress("DEPRECATION")
            window.statusBarColor = bg
            @Suppress("DEPRECATION")
            window.navigationBarColor = bg
        } catch (_: Throwable) {
        }
        bluetoothRouter = AndroidBluetoothRouter(this).also { it.register() }
        authFlow = AndroidAuthFlow(this)
        handleWakeMediaIntent(intent)
        handleConnectDeepLinkIntent(intent)
        AndroidUpdateController.get(this)
    }

    private fun handleConnectDeepLinkIntent(incoming: Intent?) {
        if (incoming?.action != Intent.ACTION_VIEW) return
        val canonical = AndroidSecurityPolicy.canonicalConnectDeepLink(incoming.dataString) ?: return
        incoming.data = null
        pendingDeepLinkUri = canonical
        runOnUiThread {
            val webView = trustedMainWebView() ?: return@runOnUiThread
            val quoted = JSONObject.quote(canonical)
            webView.evaluateJavascript(
                "(function(){if(typeof window.__SEAOW_ON_ANDROID_DEEP_LINK__==='function'){window.__SEAOW_ON_ANDROID_DEEP_LINK__($quoted);return '1';}return '0';})();"
            ) { raw ->
                if (raw?.trim()?.removeSurrounding("\"") == "1" && pendingDeepLinkUri == canonical) {
                    pendingDeepLinkUri = null
                }
            }
        }
    }

    private fun handleWakeMediaIntent(wakeIntent: Intent?) {
        val action = wakeIntent?.getStringExtra(EXTRA_WAKE_MEDIA_ACTION)?.takeIf { it.isNotBlank() } ?: return
        val extra = wakeIntent.getStringExtra(EXTRA_WAKE_MEDIA_PAYLOAD)
        wakeIntent.removeExtra(EXTRA_WAKE_MEDIA_ACTION)
        wakeIntent.removeExtra(EXTRA_WAKE_MEDIA_PAYLOAD)
        dispatchMediaAction(action = action, extraPayload = extra, hasActiveSession = true)
    }

    override fun onDestroy() {
        AndroidUpdateController.get(this).onPause(this)
        if (::authFlow.isInitialized) {
            authFlow.dispose()
        }
        mainHandler.removeCallbacksAndMessages(null)
        if (::bluetoothRouter.isInitialized) {
            bluetoothRouter.unregister()
        }
        super.onDestroy()
    }

    private fun applyWindowMode() {
        try {
            val allowSensor = carModeEnabled || clipModeEnabled || videoFullscreenEnabled
            val keepScreenOn = allowSensor || focusModeEnabled
            if (keepScreenOn) {
                window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
            requestedOrientation = if (allowSensor) {
                ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR
            } else {
                ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            }

            val controller = WindowCompat.getInsetsController(window, window.decorView)
            if (videoFullscreenEnabled) {
                controller.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                controller.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                controller.show(WindowInsetsCompat.Type.systemBars())
            }
        } catch (_: Throwable) {
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        mainWebViewRef = WeakReference(webView)
        webView.settings.apply {
            mediaPlaybackRequiresUserGesture = false
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            setSupportZoom(false)
            builtInZoomControls = false
            displayZoomControls = false
            textZoom = 100
        }
        webView.addJavascriptInterface(AndroidWebViewBridge(this), "__SEAOW_ANDROID__")
        AndroidMediaDispatch.schedulePendingMediaDrain(this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleWakeMediaIntent(intent)
        handleConnectDeepLinkIntent(intent)
        mainHandler.post { AndroidMediaDispatch.drainPendingMediaAction(this) }
    }

    override fun onResume() {
        super.onResume()
        mainWebViewRef?.get()?.onResume()
        mainWebViewRef?.get()?.resumeTimers()
        AndroidUpdateController.get(this).onResume(this)
        mainHandler.post { AndroidMediaDispatch.drainPendingMediaAction(this) }
    }

    override fun onPause() {
        AndroidUpdateController.get(this).onPause(this)
        super.onPause()
        // Keep WebView timers and WebAudio DSP graph running ONLY when audio playback is active.
        if (playbackActive) {
            mainWebViewRef?.get()?.onResume()
            mainWebViewRef?.get()?.resumeTimers()
        }
    }

    override fun onStop() {
        super.onStop()
        if (playbackActive) {
            mainWebViewRef?.get()?.onResume()
            mainWebViewRef?.get()?.resumeTimers()
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        val webView = trustedMainWebView()
        if (webView == null) {
            moveTaskToBack(true)
            return
        }
        webView.evaluateJavascript(
            "(function() { try { return window.__SEAOW_ON_ANDROID_BACK__ ? window.__SEAOW_ON_ANDROID_BACK__() : 'minimize'; } catch (e) { return 'minimize'; } })()"
        ) { raw ->
            val res = (raw ?: "").trim().removeSurrounding("\"")
            if (res != "handled") {
                if (webView.canGoBack()) {
                    webView.goBack()
                } else {
                    moveTaskToBack(true)
                }
            }
        }
    }
}
