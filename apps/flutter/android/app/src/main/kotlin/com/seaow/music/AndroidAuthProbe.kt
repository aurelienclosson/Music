package com.seaow.music

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.webkit.CookieManager
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL

/**
 * Cookie collection, URI identity extraction, locale preference caching, and off-UI-thread
 * YouTube Music `account_menu` fallback probing for the native Android Google Sign-In flow.
 */
internal object AndroidAuthProbe {
    private const val ACCOUNT_MENU_URL =
        "https://music.youtube.com/youtubei/v1/account/account_menu?prettyPrint=false"
    private const val DEFAULT_FALLBACK_UA =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0"
    private const val MAX_PROBE_RESPONSE_BYTES = 512 * 1024

    data class ExtractedIdentity(
        val authUser: String? = null,
        val pageId: String? = null
    )

    fun collectYoutubeCookies(cm: CookieManager): String {
        return AndroidSecurityPolicy.musicCookieHeader { cm.getCookie(it) }
    }

    fun hasGoogleAuthCookies(cm: CookieManager, extraUrl: String? = null): Boolean {
        val origins = mutableListOf("https://www.google.com/", "https://accounts.google.com/")
        if (!extraUrl.isNullOrBlank() && AndroidSecurityPolicy.isTrustedAuthUrl(extraUrl)) {
            runCatching {
                val uri = Uri.parse(extraUrl)
                val host = uri.host
                if (!host.isNullOrBlank()) origins.add("https://$host/")
            }
        }
        return origins.any { AndroidAuthPolicy.hasAuthToken(cm.getCookie(it) ?: "") }
    }

    fun getCachedAppLocale(context: Context): String? {
        return runCatching {
            context.getSharedPreferences("seaow_ui_prefs", Context.MODE_PRIVATE)
                .getString("app_locale", null)
        }.getOrNull()
    }

    fun cacheAppLocale(context: Context, localeTag: String) {
        runCatching {
            context.getSharedPreferences("seaow_ui_prefs", Context.MODE_PRIVATE)
                .edit()
                .putString("app_locale", localeTag)
                .apply()
        }
    }

    fun extractIdentityFromUri(
        uri: Uri,
        currentAuthUser: String?,
        currentPageId: String?,
        depth: Int = 0
    ): ExtractedIdentity {
        var authUser = currentAuthUser
        var pageId = currentPageId
        if (depth > 2) return ExtractedIdentity(authUser, pageId)
        try {
            val path = uri.path ?: ""
            if (!AndroidSecurityPolicy.isTrustedAuthUrl(uri.toString())) {
                return ExtractedIdentity(authUser, pageId)
            }

            uri.getQueryParameter("authuser")?.takeIf { it.isNotBlank() }?.let {
                authUser = it
            }
            uri.getQueryParameter("pageId")?.takeIf { it.isNotBlank() }?.let {
                pageId = it
            }
            for (prefix in listOf("/u/", "/b/")) {
                if (path.startsWith(prefix)) {
                    val seg = path.removePrefix(prefix).substringBefore('/')
                    if (seg.isNotEmpty() && seg.all { it.isDigit() }) {
                        authUser = seg
                        break
                    }
                }
            }
            for (nestedKey in listOf("continue", "next")) {
                val nested = uri.getQueryParameter(nestedKey)
                if (!nested.isNullOrBlank()) {
                    val inner = extractIdentityFromUri(Uri.parse(nested), authUser, pageId, depth + 1)
                    authUser = inner.authUser
                    pageId = inner.pageId
                }
            }
        } catch (_: Throwable) {
        }
        return ExtractedIdentity(authUser, pageId)
    }

    fun probeAccountMenuNativeAsync(
        mainHandler: Handler,
        cookies: String,
        authUser: String?,
        pageId: String?,
        userAgent: String?,
        onResult: (authenticated: Boolean, idx: String?, pid: String?) -> Unit
    ) {
        Thread({
            var authenticated = false
            var foundIdx: String? = null
            var foundPid: String? = null
            var conn: HttpURLConnection? = null
            try {
                val sapisid = AndroidAuthPolicy.extractPrimarySapisid(cookies)
                if (!sapisid.isNullOrEmpty()) {
                    val ts = System.currentTimeMillis() / 1000L
                    val hash = AndroidAuthPolicy.computeSapisidHash(ts, sapisid, "https://music.youtube.com")
                    val url = URL(ACCOUNT_MENU_URL)
                    conn = (url.openConnection() as HttpURLConnection).apply {
                        requestMethod = "POST"
                        connectTimeout = 5000
                        readTimeout = 8000
                        doOutput = true
                        instanceFollowRedirects = false
                        setRequestProperty("Content-Type", "application/json")
                        setRequestProperty("Origin", "https://music.youtube.com")
                        setRequestProperty("Referer", "https://music.youtube.com/")
                        setRequestProperty("X-Origin", "https://music.youtube.com")
                        setRequestProperty("Cookie", cookies)
                        setRequestProperty("Authorization", "SAPISIDHASH ${ts}_$hash")
                        setRequestProperty("X-Goog-AuthUser", authUser?.takeIf { it.isNotBlank() } ?: "0")
                        if (!pageId.isNullOrBlank()) {
                            setRequestProperty("X-Goog-PageId", pageId)
                        }
                        setRequestProperty(
                            "User-Agent",
                            userAgent?.takeIf { it.isNotBlank() } ?: DEFAULT_FALLBACK_UA
                        )
                    }
                    val bodyBytes =
                        """{"context":{"client":{"clientName":"WEB_REMIX","clientVersion":"1.20261005.01.00","hl":"en","gl":"US"}}}"""
                            .toByteArray(Charsets.UTF_8)
                    conn.outputStream.use { it.write(bodyBytes) }
                    if (conn.responseCode in 200..299) {
                        val rawBody = conn.inputStream.use { stream ->
                            val buf = ByteArray(16 * 1024)
                            val out = ByteArrayOutputStream()
                            var total = 0
                            while (total < MAX_PROBE_RESPONSE_BYTES) {
                                val n = stream.read(buf)
                                if (n <= 0) break
                                val take = minOf(n, MAX_PROBE_RESPONSE_BYTES - total)
                                out.write(buf, 0, take)
                                total += take
                            }
                            out.toString("UTF-8")
                        }
                        val root = JSONObject(rawBody)
                        val header = findJsonObjectByKey(root, "activeAccountHeaderRenderer")
                        val accountName = header
                            ?.optJSONObject("accountName")
                            ?.optJSONArray("runs")
                            ?.optJSONObject(0)
                            ?.optString("text", "")
                            ?.trim()
                            ?: ""
                        if (accountName.isNotEmpty()) {
                            authenticated = true
                            val tokens = extractSelectedAccountTokens(root)
                            foundIdx = tokens.first
                            foundPid = tokens.second
                        }
                    }
                }
            } catch (_: Throwable) {
            } finally {
                try {
                    conn?.disconnect()
                } catch (_: Throwable) {
                }
            }
            mainHandler.post { onResult(authenticated, foundIdx, foundPid) }
        }, "seaow-auth-probe").start()
    }

    private fun findJsonObjectByKey(node: Any?, key: String): JSONObject? {
        when (node) {
            is JSONObject -> {
                val direct = node.optJSONObject(key)
                if (direct != null) return direct
                val keys = node.keys()
                while (keys.hasNext()) {
                    val found = findJsonObjectByKey(node.opt(keys.next()), key)
                    if (found != null) return found
                }
            }
            is JSONArray -> {
                for (i in 0 until node.length()) {
                    val found = findJsonObjectByKey(node.opt(i), key)
                    if (found != null) return found
                }
            }
        }
        return null
    }

    private fun extractSelectedAccountTokens(node: Any?): Pair<String?, String?> {
        when (node) {
            is JSONObject -> {
                val item = node.optJSONObject("accountItemRenderer")
                if (item != null && item.optBoolean("isSelected", false)) {
                    val ep = item.optJSONObject("serviceEndpoint")
                        ?.optJSONObject("selectActiveIdentityEndpoint")
                    val tokens = ep?.optJSONArray("supportedTokens")
                    if (tokens != null) {
                        var idx: String? = null
                        var pid: String? = null
                        for (i in 0 until tokens.length()) {
                            val tok = tokens.optJSONObject(i) ?: continue
                            if (tok.has("sessionIndex")) {
                                val rawIdx = tok.optString("sessionIndex", "").trim()
                                if (rawIdx.isNotEmpty() && rawIdx.all { it.isDigit() }) idx = rawIdx
                            }
                            if (tok.has("pageId")) {
                                val rawPid = tok.optString("pageId", "").trim()
                                if (rawPid.isNotEmpty()) pid = rawPid
                            }
                        }
                        if (idx != null || pid != null) return idx to pid
                    }
                }
                val keys = node.keys()
                while (keys.hasNext()) {
                    val res = extractSelectedAccountTokens(node.opt(keys.next()))
                    if (res.first != null || res.second != null) return res
                }
            }
            is JSONArray -> {
                for (i in 0 until node.length()) {
                    val res = extractSelectedAccountTokens(node.opt(i))
                    if (res.first != null || res.second != null) return res
                }
            }
        }
        return null to null
    }
}
