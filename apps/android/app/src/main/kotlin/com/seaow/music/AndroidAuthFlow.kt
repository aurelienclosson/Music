package com.seaow.music

import android.graphics.Bitmap
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.View
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import org.json.JSONObject
import java.util.Locale

/**
 * Orchestrates the native Android Google / YouTube Music OAuth WebView flow and cookie lifecycle.
 *
 * Invariants:
 * - Chains async `clearCookies()` cleanly before opening a queued sign-in attempt (1500 ms failsafe).
 * - Flushes `CookieManager` before closing the auth WebView and before reporting cookies to JS.
 * - Uses `app=desktop` Google/YouTube URLs from `AndroidAuthPolicy` and reveals `/channel_switcher`
 *   and consent pages by hiding the transition veil whenever user interaction is required.
 * - Verifies identity via `window.ytcfg` + off-UI-thread `account_menu` probe before emitting
 *   `__SEAOW_ON_ANDROID_COOKIES__`, or emits `__SEAOW_ON_ANDROID_AUTH_FAILED__` / `_CANCELLED__`.
 */
internal class AndroidAuthFlow(private val activity: MainActivity) {
    private var authGeneration: Long = 0L
    private var cookieClearInFlight = false
    private var pendingAuthStartUrl: String? = null
    private var pendingAuthGeneration: Long = 0L
    private var activeAuthDialogCleanup: (() -> Unit)? = null

    fun refreshYoutubeCookies(requestId: String) {
        val target = MainActivity.trustedMainWebView() ?: return
        val cookies = AndroidAuthProbe.collectYoutubeCookies(CookieManager.getInstance())
        val safeCookies = if (AndroidAuthPolicy.hasAuthToken(cookies)) cookies else ""
        target.evaluateJavascript(
            "window.__SEAOW_ON_ANDROID_COOKIE_REFRESH__ && window.__SEAOW_ON_ANDROID_COOKIE_REFRESH__(${JSONObject.quote(requestId)}, ${JSONObject.quote(safeCookies)}, ${AndroidSecurityPolicy.MUSIC_COOKIE_SCOPE_VERSION});",
            null
        )
    }

    fun openAuth(url: String) {
        val gen = ++authGeneration
        activeAuthDialogCleanup?.invoke()
        if (cookieClearInFlight) {
            pendingAuthStartUrl = url
            pendingAuthGeneration = gen
        } else {
            pendingAuthStartUrl = null
            showGoogleSignInDialog(url, gen)
        }
    }

    fun clearCookies() {
        val gen = ++authGeneration
        pendingAuthStartUrl = null
        activeAuthDialogCleanup?.invoke()
        cookieClearInFlight = true
        activity.mainHandler.postDelayed({
            if (cookieClearInFlight && authGeneration >= gen) {
                cookieClearInFlight = false
                launchPendingAuthIfCurrent()
            }
        }, 1500L)
        try {
            val cm = CookieManager.getInstance()
            cm.removeAllCookies {
                try {
                    cm.flush()
                } catch (_: Throwable) {
                }
                activity.mainHandler.post {
                    cookieClearInFlight = false
                    launchPendingAuthIfCurrent()
                }
            }
        } catch (_: Throwable) {
            cookieClearInFlight = false
        }
    }

    fun dispose() {
        activeAuthDialogCleanup?.invoke()
        activeAuthDialogCleanup = null
    }

    private fun launchPendingAuthIfCurrent() {
        val queuedUrl = pendingAuthStartUrl
        val queuedGen = pendingAuthGeneration
        if (queuedUrl != null && queuedGen == authGeneration) {
            pendingAuthStartUrl = null
            showGoogleSignInDialog(queuedUrl, queuedGen)
        }
    }

    private fun showGoogleSignInDialog(rawStartUrl: String, expectedGeneration: Long) {
        activity.runOnUiThread {
            if (expectedGeneration != authGeneration || MainActivity.trustedMainWebView() == null) {
                return@runOnUiThread
            }
            activeAuthDialogCleanup?.invoke()

            val handler = Handler(Looper.getMainLooper())
            val cookieManager = CookieManager.getInstance()
            val isSwitchFlow = rawStartUrl.contains("AccountChooser", ignoreCase = true)
            val effectiveStartUrl =
                if (isSwitchFlow) AndroidAuthPolicy.GOOGLE_SWITCH_URL else AndroidAuthPolicy.GOOGLE_LOGIN_URL
            val ui = AndroidAuthDialogView(
                activity = activity,
                isSwitchFlow = isSwitchFlow,
                initialCopy = AndroidAuthPolicy.authDialogCopy(AndroidAuthProbe.getCachedAppLocale(activity)),
                handler = handler
            )

            var leftInitialChooser = !isSwitchFlow
            var sawSignInHandshake = !isSwitchFlow
            var ssoBounceCount = 0
            var musicBounceCount = 0
            var identityRetryCount = 0
            var lastProbeCompletedAtMs = 0L
            var isPageLoading = true
            var probeInFlight = false
            var detectedAuthUser: String? = null
            var detectedPageId: String? = null
            var completed = false

            fun isStaleAttempt(): Boolean = completed || expectedGeneration != authGeneration

            MainActivity.trustedMainWebView()?.evaluateJavascript(
                "(function(){try{return (document.documentElement&&document.documentElement.lang)||'';}catch(_){return '';}})()"
            ) { rawLang ->
                if (isStaleAttempt()) return@evaluateJavascript
                val lang = (rawLang ?: "").trim().removeSurrounding("\"")
                if (lang.isNotEmpty()) {
                    AndroidAuthProbe.cacheAppLocale(activity, lang)
                    ui.applyLocalizedCopy(lang)
                }
            }

            cookieManager.setAcceptCookie(true)
            cookieManager.setAcceptThirdPartyCookies(ui.authWebView, true)

            var silentCleanupRef: (() -> Unit)? = null
            val silentCleanup = {
                if (!completed) {
                    completed = true
                    probeInFlight = false
                    handler.removeCallbacksAndMessages(null)
                    if (activeAuthDialogCleanup === silentCleanupRef) {
                        activeAuthDialogCleanup = null
                    }
                    ui.safeDestroy()
                }
            }
            silentCleanupRef = silentCleanup
            activeAuthDialogCleanup = silentCleanup

            fun finishLifecycle(jsCall: String?) {
                completed = true
                probeInFlight = false
                handler.removeCallbacksAndMessages(null)
                if (activeAuthDialogCleanup === silentCleanup) {
                    activeAuthDialogCleanup = null
                }
                handler.post {
                    if (jsCall != null) {
                        MainActivity.trustedMainWebView()?.evaluateJavascript(jsCall, null)
                    }
                    ui.safeDestroy()
                }
            }

            fun cancelAuthDialog() {
                if (isStaleAttempt()) return
                finishLifecycle(
                    "window.__SEAOW_ON_ANDROID_AUTH_CANCELLED__ && window.__SEAOW_ON_ANDROID_AUTH_CANCELLED__();"
                )
            }

            fun failAuthDialog(reason: String) {
                if (isStaleAttempt()) return
                val quotedReason = JSONObject.quote(reason)
                finishLifecycle(
                    "if (window.__SEAOW_ON_ANDROID_AUTH_FAILED__) { window.__SEAOW_ON_ANDROID_AUTH_FAILED__($quotedReason); } else if (window.__SEAOW_ON_ANDROID_AUTH_CANCELLED__) { window.__SEAOW_ON_ANDROID_AUTH_CANCELLED__(); }"
                )
            }

            fun finishWithCookies(cookiesToUse: String) {
                if (isStaleAttempt()) return
                completed = true
                probeInFlight = false
                handler.removeCallbacksAndMessages(null)
                if (activeAuthDialogCleanup === silentCleanup) {
                    activeAuthDialogCleanup = null
                }
                cookieManager.flush()

                val finalUser = JSONObject.quote(detectedAuthUser ?: "0")
                val finalPage = JSONObject.quote(detectedPageId ?: "")
                val escapedCookies = JSONObject.quote(cookiesToUse)

                handler.post {
                    cookieManager.flush()
                    MainActivity.trustedMainWebView()?.evaluateJavascript(
                        "window.__SEAOW_ON_ANDROID_COOKIES__ && window.__SEAOW_ON_ANDROID_COOKIES__($escapedCookies, $finalUser, $finalPage, ${AndroidSecurityPolicy.MUSIC_COOKIE_SCOPE_VERSION});",
                        null
                    )
                    ui.safeDestroy()
                }
            }

            fun inspectUrlForIdentity(rawUrl: String) {
                if (!AndroidSecurityPolicy.isTrustedAuthUrl(rawUrl)) return
                try {
                    val uri = Uri.parse(rawUrl)
                    val host = (uri.host ?: "").lowercase(Locale.ROOT)
                    val path = uri.path ?: ""
                    if (isSwitchFlow && !path.contains("AccountChooser", ignoreCase = true)) {
                        leftInitialChooser = true
                    }
                    if (
                        path.startsWith("/signin") ||
                        path.contains("SetSID", ignoreCase = true) ||
                        path.contains("CheckCookie", ignoreCase = true) ||
                        path.contains("InteractiveLogin", ignoreCase = true) ||
                        path.contains("/challenge/", ignoreCase = true) ||
                        host == "accounts.youtube.com" ||
                        host == "music.youtube.com"
                    ) {
                        sawSignInHandshake = true
                    }
                    val extracted = AndroidAuthProbe.extractIdentityFromUri(uri, detectedAuthUser, detectedPageId, 0)
                    detectedAuthUser = extracted.authUser
                    detectedPageId = extracted.pageId
                } catch (_: Throwable) {
                }
            }

            lateinit var pollRunnable: Runnable

            fun scheduleNextPoll(delayMs: Long) {
                handler.removeCallbacks(pollRunnable)
                if (!isStaleAttempt() && ui.dialog.isShowing && !probeInFlight) {
                    handler.postDelayed(pollRunnable, delayMs)
                }
            }

            fun probeMusicIdentityAndFinish(forceImmediate: Boolean = false) {
                if (isStaleAttempt() || probeInFlight) return
                val elapsedSinceLast = SystemClock.elapsedRealtime() - lastProbeCompletedAtMs
                if (!forceImmediate && lastProbeCompletedAtMs > 0L && elapsedSinceLast < AndroidAuthPolicy.PROBE_COOLDOWN_MS) {
                    return
                }
                probeInFlight = true
                handler.removeCallbacks(pollRunnable)
                ui.showFinalizingVeil(::isStaleAttempt)
                cookieManager.flush()
                val userAgent = runCatching { ui.authWebView.settings.userAgentString }.getOrNull()
                handler.postDelayed({
                    if (isStaleAttempt()) {
                        probeInFlight = false
                        return@postDelayed
                    }
                    cookieManager.flush()
                    val probeScript = """
                        (() => {
                          try {
                            const cfg = window.ytcfg;
                            const get = (k) => cfg && (typeof cfg.get === 'function' ? cfg.get(k) : (cfg.data_ && cfg.data_[k]));
                            return JSON.stringify({
                              loggedIn: !!get('LOGGED_IN'),
                              idx: get('SESSION_INDEX') != null ? String(get('SESSION_INDEX')) : null,
                              pid: get('DELEGATED_SESSION_ID') ? String(get('DELEGATED_SESSION_ID')) : ''
                            });
                          } catch (_) { return '{}'; }
                        })();
                    """.trimIndent()
                    ui.authWebView.evaluateJavascript(probeScript) { rawJson ->
                        if (isStaleAttempt()) {
                            probeInFlight = false
                            return@evaluateJavascript
                        }
                        var loggedIn = false
                        runCatching {
                            val unquoted = if (rawJson != null && rawJson.startsWith("\"") && rawJson.endsWith("\"")) {
                                JSONObject("{\"v\":$rawJson}").optString("v", "{}")
                            } else {
                                rawJson ?: "{}"
                            }
                            val obj = JSONObject(unquoted)
                            loggedIn = obj.optBoolean("loggedIn", false)
                            val idx = obj.optString("idx", "").trim()
                            if (idx.isNotEmpty() && idx.all { it.isDigit() }) detectedAuthUser = idx
                            val pid = obj.optString("pid", "").trim()
                            if (pid.isNotEmpty()) detectedPageId = pid
                        }
                        cookieManager.flush()
                        val freshCookies = AndroidAuthProbe.collectYoutubeCookies(cookieManager)
                        if (AndroidAuthPolicy.isIdentityReady(loggedIn, freshCookies)) {
                            finishWithCookies(freshCookies)
                            return@evaluateJavascript
                        }
                        if (!AndroidAuthPolicy.hasAuthToken(freshCookies)) {
                            probeInFlight = false
                            lastProbeCompletedAtMs = SystemClock.elapsedRealtime()
                            ui.hideFinalizingVeil()
                            scheduleNextPoll(AndroidAuthPolicy.PROBE_COOLDOWN_MS)
                            return@evaluateJavascript
                        }
                        AndroidAuthProbe.probeAccountMenuNativeAsync(
                            activity.mainHandler,
                            freshCookies,
                            detectedAuthUser,
                            detectedPageId,
                            userAgent
                        ) { authenticated, menuIdx, menuPid ->
                            if (isStaleAttempt()) {
                                probeInFlight = false
                                return@probeAccountMenuNativeAsync
                            }
                            if (!menuIdx.isNullOrEmpty() && menuIdx.all { it.isDigit() }) {
                                detectedAuthUser = menuIdx
                            }
                            if (!menuPid.isNullOrEmpty()) {
                                detectedPageId = menuPid
                            }
                            if (authenticated && AndroidAuthPolicy.hasAuthToken(freshCookies)) {
                                finishWithCookies(freshCookies)
                                return@probeAccountMenuNativeAsync
                            }
                            probeInFlight = false
                            lastProbeCompletedAtMs = SystemClock.elapsedRealtime()
                            identityRetryCount++
                            if (identityRetryCount >= AndroidAuthPolicy.MAX_IDENTITY_RETRIES) {
                                ui.hideFinalizingVeil()
                                failAuthDialog("unverified")
                                return@probeAccountMenuNativeAsync
                            }
                            if (ssoBounceCount < 2) {
                                ssoBounceCount++
                                sawSignInHandshake = true
                                handler.post {
                                    if (!isStaleAttempt()) {
                                        ui.authWebView.loadUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL)
                                    }
                                }
                            } else {
                                ui.hideFinalizingVeil()
                            }
                            scheduleNextPoll(AndroidAuthPolicy.PROBE_COOLDOWN_MS)
                        }
                    }
                }, 300)
            }

            fun updateManualContinueVisibility(url: String) {
                val ytCookies = AndroidAuthProbe.collectYoutubeCookies(cookieManager)
                val ready = leftInitialChooser && (!isSwitchFlow || sawSignInHandshake) &&
                    (AndroidAuthPolicy.hasAuthToken(ytCookies) || AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, url))
                ui.doneBtn.visibility = if (ready && !isPageLoading) View.VISIBLE else View.INVISIBLE
            }

            fun evaluateSettledPage(rawUrl: String?) {
                if (isStaleAttempt() || isPageLoading || probeInFlight) return
                val url = rawUrl ?: ui.authWebView.url ?: ""
                if (!AndroidSecurityPolicy.isTrustedAuthUrl(url)) return
                if (url.isNotEmpty()) inspectUrlForIdentity(url)
                updateManualContinueVisibility(url)

                val host = runCatching { Uri.parse(url).host?.lowercase(Locale.ROOT) ?: "" }.getOrDefault("")
                if (AndroidAuthPolicy.shouldHideFinalizingVeil(host) || AndroidAuthPolicy.isChannelSwitcherUrl(url)) {
                    ui.hideFinalizingVeil()
                }
                if (!leftInitialChooser || (isSwitchFlow && !sawSignInHandshake)) return

                val ytCookies = AndroidAuthProbe.collectYoutubeCookies(cookieManager)
                if (AndroidAuthPolicy.isMusicHomeUrl(url)) {
                    if (AndroidAuthPolicy.hasAuthToken(ytCookies)) {
                        probeMusicIdentityAndFinish()
                        return
                    }
                    if (ssoBounceCount < 2 && AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, url)) {
                        ssoBounceCount++
                        sawSignInHandshake = true
                        ui.showFinalizingVeil(::isStaleAttempt)
                        handler.post { if (!isStaleAttempt()) ui.authWebView.loadUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL) }
                    }
                    return
                }

                if (AndroidAuthPolicy.isYoutubeDestinationUrl(url)) {
                    if (AndroidAuthPolicy.hasAuthToken(ytCookies) && musicBounceCount < 2) {
                        musicBounceCount++
                        ui.showFinalizingVeil(::isStaleAttempt)
                        handler.post { if (!isStaleAttempt()) ui.authWebView.loadUrl(AndroidAuthPolicy.MUSIC_HOME_URL) }
                        return
                    }
                    if (ssoBounceCount < 2 && AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, url)) {
                        ssoBounceCount++
                        sawSignInHandshake = true
                        ui.showFinalizingVeil(::isStaleAttempt)
                        handler.post { if (!isStaleAttempt()) ui.authWebView.loadUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL) }
                    }
                    return
                }

                if (AndroidAuthPolicy.isGoogleAccountLandingUrl(url)) {
                    if (AndroidAuthPolicy.hasAuthToken(ytCookies) && musicBounceCount < 2) {
                        musicBounceCount++
                        ui.showFinalizingVeil(::isStaleAttempt)
                        handler.post { if (!isStaleAttempt()) ui.authWebView.loadUrl(AndroidAuthPolicy.MUSIC_HOME_URL) }
                    } else if (AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, url) && ssoBounceCount < 2) {
                        ssoBounceCount++
                        sawSignInHandshake = true
                        ui.showFinalizingVeil(::isStaleAttempt)
                        handler.post { if (!isStaleAttempt()) ui.authWebView.loadUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL) }
                    }
                }
            }

            pollRunnable = object : Runnable {
                override fun run() {
                    if (isStaleAttempt() || !ui.dialog.isShowing) return
                    if (!isPageLoading && !probeInFlight) {
                        evaluateSettledPage(ui.authWebView.url)
                    }
                    val delay = if (lastProbeCompletedAtMs > 0L) AndroidAuthPolicy.PROBE_COOLDOWN_MS else 450L
                    scheduleNextPoll(delay)
                }
            }

            ui.closeBtn.setOnClickListener { cancelAuthDialog() }

            ui.doneBtn.setOnClickListener {
                if (isStaleAttempt() || probeInFlight) return@setOnClickListener
                val currentUrl = ui.authWebView.url ?: ""
                if (!AndroidSecurityPolicy.isTrustedAuthUrl(currentUrl)) return@setOnClickListener
                cookieManager.flush()
                val ytCookies = AndroidAuthProbe.collectYoutubeCookies(cookieManager)
                if (AndroidAuthPolicy.isMusicHomeUrl(currentUrl) && AndroidAuthPolicy.hasAuthToken(ytCookies)) {
                    probeMusicIdentityAndFinish(forceImmediate = true)
                } else if (AndroidAuthPolicy.hasAuthToken(ytCookies)) {
                    ui.showFinalizingVeil(::isStaleAttempt)
                    ui.authWebView.loadUrl(AndroidAuthPolicy.MUSIC_HOME_URL)
                } else if (AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, currentUrl)) {
                    ui.showFinalizingVeil(::isStaleAttempt)
                    ui.authWebView.loadUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL)
                }
            }

            ui.authWebView.webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    ui.progressBar.progress = newProgress.coerceIn(5, 100)
                    ui.progressBar.visibility = if (newProgress >= 100) View.INVISIBLE else View.VISIBLE
                }
            }

            ui.authWebView.webViewClient = object : WebViewClient() {
                override fun onPageStarted(view: WebView?, url: String?, favicon: Bitmap?) {
                    super.onPageStarted(view, url, favicon)
                    val target = url ?: ""
                    if (!AndroidSecurityPolicy.isTrustedAuthUrl(target)) {
                        view?.stopLoading()
                        return
                    }
                    isPageLoading = true
                    inspectUrlForIdentity(target)
                    val host = runCatching { Uri.parse(target).host?.lowercase(Locale.ROOT) ?: "" }.getOrDefault("")
                    val path = runCatching { Uri.parse(target).path ?: "" }.getOrDefault("")
                    if (AndroidAuthPolicy.shouldHideFinalizingVeil(host) || AndroidAuthPolicy.isChannelSwitcherUrl(target)) {
                        ui.hideFinalizingVeil()
                    } else if (
                        leftInitialChooser &&
                        (!isSwitchFlow || sawSignInHandshake) &&
                        ((host == "www.youtube.com" && path.startsWith("/signin")) ||
                            AndroidAuthPolicy.isMusicHomeUrl(target)) &&
                        (AndroidAuthProbe.hasGoogleAuthCookies(cookieManager, target) ||
                            AndroidAuthPolicy.hasAuthToken(AndroidAuthProbe.collectYoutubeCookies(cookieManager)))
                    ) {
                        // Show clean transition veil during YouTube SSO/Music handoff once user leaves Google's form.
                        ui.showFinalizingVeil(::isStaleAttempt)
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    super.onPageFinished(view, url)
                    isPageLoading = false
                    cookieManager.flush()
                    val target = url ?: ""
                    val host = runCatching { Uri.parse(target).host?.lowercase(Locale.ROOT) ?: "" }.getOrDefault("")
                    if (AndroidAuthPolicy.shouldHideFinalizingVeil(host) || AndroidAuthPolicy.isChannelSwitcherUrl(target)) {
                        ui.hideFinalizingVeil()
                    }
                    // Small settle delay so meta-refresh / JS redirects complete before any bounce decision.
                    handler.postDelayed({
                        if (!isStaleAttempt() && !isPageLoading && !probeInFlight && ui.authWebView.url == target) {
                            evaluateSettledPage(target)
                        }
                    }, 350)
                }

                override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                    val uri = request?.url ?: return true
                    val scheme = (uri.scheme ?: "").lowercase(Locale.ROOT)
                    val targetUrl = uri.toString()

                    if (!request.isForMainFrame) {
                        return scheme !in setOf("https", "about", "data", "blob")
                    }
                    if (!AndroidSecurityPolicy.isTrustedAuthUrl(targetUrl)) return true
                    inspectUrlForIdentity(targetUrl)
                    // Never hijack Google/YouTube redirects mid-flight; let cookies settle naturally.
                    return false
                }
            }

            ui.show(
                canNavigateBack = { ui.authWebView.canGoBack() && !ui.veilVisible && !probeInFlight },
                onCancel = { cancelAuthDialog() }
            )
            ui.authWebView.loadUrl(effectiveStartUrl)
            scheduleNextPoll(450)
        }
    }
}
