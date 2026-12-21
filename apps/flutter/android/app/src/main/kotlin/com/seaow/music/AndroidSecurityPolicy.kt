package com.seaow.music

import java.net.URI
import java.util.Locale

/** URL checks shared by the native login flow, updater, and outgoing WebView callbacks. */
internal object AndroidSecurityPolicy {
    const val MUSIC_COOKIE_SCOPE_VERSION = 1
    private val PINNED_UPDATE_HOSTS = setOf("cdn.seaow.com", "music.seaow.com")
    private const val PINNED_ANDROID_PREFIX = "/updates/android/"

    // Query only the actual API origin. CookieManager, rather than a name-only merge,
    // applies cookie domain/path rules (including parent .youtube.com cookies).
    fun musicCookieHeader(readCookies: (String) -> String?): String =
        readCookies("https://music.youtube.com/") ?: ""

    private fun webUri(value: String): URI? = runCatching {
        val uri = URI(value)
        val scheme = uri.scheme?.lowercase(Locale.ROOT)
        if (scheme !in setOf("https", "http") || uri.host.isNullOrBlank() ||
            uri.rawUserInfo != null || uri.port !in -1..65535 || uri.port == 0) null else uri
    }.getOrNull()

    internal fun isGoogleCountryDomain(host: String): Boolean {
        val labels = host.split('.')
        if (labels.size < 2 || labels.any { it.isEmpty() }) return false
        val last = labels.last()
        if (last.length != 2 || !last.all { it in 'a'..'z' }) return false
        if (labels[labels.size - 2] == "google") return true
        return labels.size >= 3 &&
            labels[labels.size - 3] == "google" &&
            (labels[labels.size - 2] == "co" || labels[labels.size - 2] == "com")
    }

    fun isTrustedAuthUrl(value: String): Boolean {
        val uri = webUri(value) ?: return false
        if (!uri.scheme.equals("https", true) || uri.port !in setOf(-1, 443)) return false
        val host = uri.host.lowercase(Locale.ROOT)
        if (!host.all { it in 'a'..'z' || it in '0'..'9' || it == '.' || it == '-' }) return false
        return host == "google.com" || host.endsWith(".google.com") ||
            isGoogleCountryDomain(host) ||
            host == "youtube.com" || host.endsWith(".youtube.com") ||
            host == "gstatic.com" || host.endsWith(".gstatic.com") ||
            host == "googleapis.com" || host.endsWith(".googleapis.com") ||
            host == "googleusercontent.com" || host.endsWith(".googleusercontent.com")
    }

    fun isTrustedAppUrl(value: String, debug: Boolean = false): Boolean {
        val uri = webUri(value) ?: return false
        val host = uri.host.lowercase(Locale.ROOT)
        val scheme = uri.scheme.lowercase(Locale.ROOT)
        if (host == "tauri.localhost") {
            return uri.port == -1 || (scheme == "http" && uri.port == 80) ||
                (scheme == "https" && uri.port == 443)
        }
        return debug && scheme == "http" && host in setOf("localhost", "127.0.0.1") && uri.port == 5183
    }

    /** External links opened from the WebView must use HTTPS exclusively (no cleartext downgrade). */
    fun isExternalWebUrl(value: String): Boolean {
        val uri = webUri(value) ?: return false
        return uri.scheme.equals("https", true)
    }

    /** Pins Android APK downloads and redirects strictly to https://{cdn,music}.seaow.com/updates/android/. */
    fun isPinnedAndroidUpdateUrl(value: String, requireApk: Boolean): Boolean {
        val uri = webUri(value) ?: return false
        if (!uri.scheme.equals("https", true) || uri.port !in setOf(-1, 443) || uri.rawFragment != null) {
            return false
        }
        val host = uri.host.lowercase(Locale.ROOT)
        if (host !in PINNED_UPDATE_HOSTS) return false
        val path = uri.rawPath ?: return false
        if (!path.startsWith(PINNED_ANDROID_PREFIX) || path.contains("..") || path.contains('%')) {
            return false
        }
        return !requireApk || path.endsWith(".apk", ignoreCase = true)
    }

    /**
     * Validates and normalizes incoming `seaow://connect/pair?code=XXXXXX` deep links
     * (from native camera QR scans) to a strict canonical URI, rejecting anything malformed.
     */
    fun canonicalConnectDeepLink(rawUri: String?): String? {
        if (rawUri.isNullOrBlank() || rawUri.length > 160) return null
        val uri = runCatching { URI(rawUri.trim()) }.getOrNull() ?: return null
        if (!uri.scheme.equals("seaow", ignoreCase = true)) return null
        if (!uri.host.equals("connect", ignoreCase = true)) return null
        val path = uri.rawPath ?: return null
        if (path != "/pair" && !path.startsWith("/pair/")) return null
        val query = uri.rawQuery ?: return null
        for (part in query.split('&')) {
            val eq = part.indexOf('=')
            if (eq <= 0) continue
            val key = part.substring(0, eq)
            if (!key.equals("code", ignoreCase = true)) continue
            val value = part.substring(eq + 1).uppercase(Locale.ROOT)
            if (value.length == 6 && value.all { it in 'A'..'Z' || it in '0'..'9' }) {
                return "seaow://connect/pair?code=$value"
            }
        }
        return null
    }
}
