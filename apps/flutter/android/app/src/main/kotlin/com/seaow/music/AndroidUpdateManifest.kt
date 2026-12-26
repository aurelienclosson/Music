package com.seaow.music

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/**
 * Immutable UI state and signed manifest fetcher for self-hosted Android APK updates
 * (`https://cdn.seaow.com/updates/android/latest.json` with `music.seaow.com` fallback).
 *
 * Enforces Seaow update invariants:
 * - Pinned strictly to [AndroidSecurityPolicy.isPinnedAndroidUpdateUrl].
 * - Respects [AndroidDistributionPolicy] (`direct` vs `store`) so store-managed builds never
 *   trigger APK sideloading.
 */
data class UpdateManifestInfo(
    val versionName: String,
    val versionCode: Long,
    val apkUrl: String,
    val sha256: String,
    val releaseNotes: String = ""
)

data class UpdateUiState(
    val stage: String = "idle",
    val percent: Int = 0,
    val gotBytes: Long = 0L,
    val totalBytes: Long = 0L,
    val reason: String? = null,
    val canCancel: Boolean = false,
    val checking: Boolean = false,
    val upToDate: Boolean = false,
    val availableUpdate: UpdateManifestInfo? = null,
    val distributionFlavor: String = AndroidDistributionPolicy.FLAVOR_DIRECT,
    val isStoreManaged: Boolean = false,
    val storeDisplayName: String = ""
) {
    val isBusy: Boolean
        get() = checking || stage in setOf("preparing", "downloading", "installing")
}

internal object AndroidUpdateManifest {
    internal fun normalizeChannel(raw: String?): String = AndroidUpdatePolicy.normalizeChannel(raw)

    internal fun manifestUrlsForChannel(channel: String): List<String> {
        val suffix = when (normalizeChannel(channel)) {
            "beta" -> "beta/latest.json"
            "nightly" -> "nightly/latest.json"
            else -> "latest.json"
        }
        return listOf(
            "https://cdn.seaow.com/updates/android/$suffix",
            "https://music.seaow.com/updates/android/$suffix"
        )
    }

    internal fun evaluateCandidate(
        currentVersionName: String,
        currentVersionCode: Long,
        installedChannel: String,
        targetChannel: String,
        installedApkSha256: String?,
        manifest: UpdateManifestInfo
    ): AndroidUpdatePolicy.ChannelCandidateDecision = AndroidUpdatePolicy.evaluateChannelCandidate(
        installedChannel = installedChannel,
        targetChannel = targetChannel,
        currentVersionCode = currentVersionCode,
        candidateVersionCode = manifest.versionCode,
        isNewerSameChannel = isNewerRelease(currentVersionName, currentVersionCode, manifest),
        installedApkSha256 = installedApkSha256,
        candidateSha256 = manifest.sha256
    )

    fun fetchLatestManifest(channel: String = "release"): Result<UpdateManifestInfo> {
        var lastErr: Throwable = IllegalStateException("manifest_unavailable")
        for (candidateUrl in manifestUrlsForChannel(channel)) {
            if (!AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(candidateUrl, requireApk = false)) {
                continue
            }
            val res = runCatching { fetchSingleManifest(candidateUrl) }
            if (res.isSuccess) return res
            lastErr = res.exceptionOrNull() ?: lastErr
        }
        return Result.failure(lastErr)
    }

    fun isNewerRelease(
        currentVersionName: String,
        currentVersionCode: Long,
        manifest: UpdateManifestInfo
    ): Boolean {
        if (manifest.versionCode > 0L && currentVersionCode > 0L) {
            if (manifest.versionCode != currentVersionCode) {
                return manifest.versionCode > currentVersionCode
            }
        }
        return compareSemver(manifest.versionName, currentVersionName) > 0
    }

    internal fun compareSemver(left: String, right: String): Int {
        val a = left.trim().removePrefix("v").split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val b = right.trim().removePrefix("v").split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val maxLen = maxOf(a.size, b.size)
        for (i in 0 until maxLen) {
            val av = a.getOrElse(i) { 0 }
            val bv = b.getOrElse(i) { 0 }
            if (av != bv) return av.compareTo(bv)
        }
        return 0
    }

    private fun fetchSingleManifest(rawUrl: String): UpdateManifestInfo {
        val sep = if (rawUrl.contains('?')) '&' else '?'
        val bustUrl = "$rawUrl${sep}t=${System.currentTimeMillis()}"
        if (!AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(bustUrl, requireApk = false)) {
            throw IllegalStateException("invalid_manifest_url")
        }
        val conn = (URL(bustUrl).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = false
            useCaches = false
            connectTimeout = 10_000
            readTimeout = 15_000
            setRequestProperty("User-Agent", "SeaowMusic-Android-Updater/2.0")
            setRequestProperty("Accept", "application/json")
            setRequestProperty("Cache-Control", "no-cache, no-store")
        }
        try {
            if (conn.responseCode != 200) {
                throw IllegalStateException("http_${conn.responseCode}")
            }
            val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val json = JSONObject(body)
            val version = json.optString("version", json.optString("versionName", "")).trim()
            val versionCode = json.optLong("versionCode", json.optLong("version_code", 0L))
            val url = json.optString("url", json.optString("apkUrl", json.optString("apk_url", ""))).trim()
            val sha = json.optString("sha256", "").trim().lowercase()
            val notes = json.optString("notes", json.optString("releaseNotes", "")).trim()
            if (version.isEmpty() || !AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(url, requireApk = true)) {
                throw IllegalStateException("invalid_manifest_url")
            }
            if (!sha.matches(Regex("[0-9a-f]{64}"))) {
                throw IllegalStateException("invalid_manifest_checksum")
            }
            return UpdateManifestInfo(
                versionName = version,
                versionCode = versionCode,
                apkUrl = url,
                sha256 = sha,
                releaseNotes = notes
            )
        } finally {
            conn.disconnect()
        }
    }
}
