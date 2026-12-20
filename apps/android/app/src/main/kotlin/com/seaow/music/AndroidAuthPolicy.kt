package com.seaow.music

import java.net.URI
import java.security.MessageDigest
import java.util.Locale

/** Pure-Kotlin native Google/YouTube Music auth URL, cookie, veil, readiness, and localization policy. */
internal object AndroidAuthPolicy {
    const val MUSIC_HOME_URL = "https://music.youtube.com/"
    const val YOUTUBE_SSO_URL =
        "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F"
    const val GOOGLE_LOGIN_URL =
        "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F"
    const val GOOGLE_SWITCH_URL =
        "https://accounts.google.com/AccountChooser?ltmpl=music&service=youtube&uilel=3&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F"

    const val MAX_IDENTITY_RETRIES = 3
    const val PROBE_COOLDOWN_MS = 1200L

    private val AUTH_TOKEN_REGEX =
        Regex("(?:^|;\\s*)(?:SAPISID|__Secure-[13]PAPISID)=[^;\\s]+")

    private val YOUTUBE_HOSTS = setOf(
        "music.youtube.com",
        "www.youtube.com",
        "m.youtube.com",
        "youtube.com"
    )

    data class AuthDialogCopy(
        val close: String,
        val switchTitle: String,
        val loginTitle: String,
        val continueButton: String,
        val finalizingMessage: String,
        val finalizingSubtitle: String
    )

    fun authDialogCopy(
        localeTag: String? = null,
        fallbackLocale: Locale = Locale.getDefault()
    ): AuthDialogCopy {
        val raw = localeTag?.trim()?.takeIf { it.isNotEmpty() } ?: fallbackLocale.language
        val isFrench = raw.lowercase(Locale.ROOT).let { it == "fr" || it.startsWith("fr-") || it.startsWith("fr_") }
        return if (isFrench) {
            AuthDialogCopy(
                close = "✕  Fermer",
                switchTitle = "Changer de compte",
                loginTitle = "Connexion Google",
                continueButton = "Continuer →",
                finalizingMessage = "Finalisation de la connexion…",
                finalizingSubtitle = "Synchronisation de votre session YouTube Music"
            )
        } else {
            AuthDialogCopy(
                close = "✕  Close",
                switchTitle = "Switch account",
                loginTitle = "Google Sign-In",
                continueButton = "Continue →",
                finalizingMessage = "Finalizing sign-in…",
                finalizingSubtitle = "Syncing your YouTube Music session"
            )
        }
    }

    fun hasAuthToken(cookieHeader: String?): Boolean {
        if (cookieHeader.isNullOrBlank()) return false
        return AUTH_TOKEN_REGEX.containsMatchIn(cookieHeader)
    }

    fun extractPrimarySapisid(cookieHeader: String?): String? {
        if (cookieHeader.isNullOrBlank()) return null
        var secure3p: String? = null
        var secure1p: String? = null
        for (part in cookieHeader.split(';')) {
            val trimmed = part.trim()
            val eq = trimmed.indexOf('=')
            if (eq <= 0) continue
            val name = trimmed.substring(0, eq).trim()
            val value = trimmed.substring(eq + 1).trim()
            if (value.isEmpty() || value.any { it.isWhitespace() }) continue
            when (name) {
                "SAPISID" -> return value
                "__Secure-3PAPISID" -> if (secure3p == null) secure3p = value
                "__Secure-1PAPISID" -> if (secure1p == null) secure1p = value
            }
        }
        return secure3p ?: secure1p
    }

    fun computeSapisidHash(
        timestampSec: Long,
        sapisid: String,
        origin: String = "https://music.youtube.com"
    ): String {
        val digest = MessageDigest.getInstance("SHA-1")
            .digest("$timestampSec $sapisid $origin".toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun isIdentityReady(loggedIn: Boolean, cookieHeader: String?): Boolean {
        return loggedIn && hasAuthToken(cookieHeader)
    }

    private fun parseTrustedUri(rawUrl: String): URI? {
        if (!AndroidSecurityPolicy.isTrustedAuthUrl(rawUrl)) return null
        return runCatching { URI(rawUrl) }.getOrNull()
    }

    private fun isExcludedYoutubeAuthPath(path: String): Boolean {
        return path.startsWith("/signin") ||
            path.startsWith("/account") ||
            path.startsWith("/channel_switcher")
    }

    fun isChannelSwitcherUrl(rawUrl: String): Boolean {
        val uri = parseTrustedUri(rawUrl) ?: return false
        val host = (uri.host ?: "").lowercase(Locale.ROOT)
        val path = uri.path ?: ""
        return host in YOUTUBE_HOSTS && path.startsWith("/channel_switcher")
    }

    fun isMusicHomeUrl(rawUrl: String): Boolean {
        val uri = parseTrustedUri(rawUrl) ?: return false
        val host = (uri.host ?: "").lowercase(Locale.ROOT)
        val path = uri.path ?: ""
        return host == "music.youtube.com" && !isExcludedYoutubeAuthPath(path)
    }

    fun isYoutubeDestinationUrl(rawUrl: String): Boolean {
        val uri = parseTrustedUri(rawUrl) ?: return false
        val host = (uri.host ?: "").lowercase(Locale.ROOT)
        val path = uri.path ?: ""
        return host in YOUTUBE_HOSTS && !isExcludedYoutubeAuthPath(path)
    }

    fun isGoogleAccountLandingUrl(rawUrl: String): Boolean {
        val uri = parseTrustedUri(rawUrl) ?: return false
        val host = (uri.host ?: "").lowercase(Locale.ROOT)
        val path = uri.path ?: ""
        val isAccountsHost = host == "accounts.google.com" ||
            (host.startsWith("accounts.") && AndroidSecurityPolicy.isGoogleCountryDomain(host))
        val isGoogleHomeHost = host == "www.google.com" ||
            (host.startsWith("www.") && AndroidSecurityPolicy.isGoogleCountryDomain(host))
        return when {
            host == "myaccount.google.com" -> true
            isGoogleHomeHost && (path.isEmpty() || path == "/") -> true
            isAccountsHost && (
                path.startsWith("/ManageAccount") ||
                    path.contains("/ManageAccount") ||
                    path.startsWith("/SignOutOptions") ||
                    path == "/"
                ) -> true
            else -> false
        }
    }

    fun shouldHideFinalizingVeil(host: String?): Boolean {
        val normalized = host?.trim()?.lowercase(Locale.ROOT) ?: return false
        if (normalized.isEmpty()) return false
        if (normalized == "accounts.youtube.com" ||
            normalized == "consent.youtube.com" ||
            normalized == "myaccount.google.com"
        ) {
            return true
        }
        val isAccountsGoogle = normalized == "accounts.google.com" ||
            (normalized.startsWith("accounts.") && AndroidSecurityPolicy.isGoogleCountryDomain(normalized))
        val isConsentGoogle = normalized == "consent.google.com" ||
            (normalized.startsWith("consent.") && AndroidSecurityPolicy.isGoogleCountryDomain(normalized))
        return isAccountsGoogle || isConsentGoogle
    }
}
