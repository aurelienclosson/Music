package com.seaow.music

import java.net.URI
import java.util.Locale

/** Restrict native artwork requests to thumbnail CDNs and the tokenized local cover proxy. */
internal object AndroidArtworkPolicy {
    const val MAX_ARTWORK_BYTES = 4 * 1024 * 1024
    const val MAX_ARTWORK_DIMENSION = 512
    const val LIST_ARTWORK_DIMENSION = 256
    const val HERO_ARTWORK_DIMENSION = 544
    const val HIRES_ARTWORK_DIMENSION = HERO_ARTWORK_DIMENSION
    const val COIL_MEMORY_CACHE_MAX_BYTES = 12L * 1024 * 1024
    const val COIL_DISK_CACHE_MAX_BYTES = 48L * 1024 * 1024

    private val cdnDomains = listOf("googleusercontent.com", "ytimg.com", "ggpht.com")
    // stream_proxy.rs creates a 64-character lowercase hex CSPRNG token; offline.rs uses 12 SHA-256 bytes (24 hex chars).
    private val localCoverPath = Regex("/cover/[0-9a-f]{64}/[0-9a-f]{24}")
    private val googleSizeSuffixRegex = Regex(
        "=(?:w\\d+(?:-h\\d+)?|s\\d+)(?:-[^/?#]*)?$",
        RegexOption.IGNORE_CASE
    )
    private val ytImgLowResRegex = Regex(
        "^/(vi|vi_webp)/([^/]+)/(default|mqdefault)\\.(jpg|webp)$",
        RegexOption.IGNORE_CASE
    )

    /**
     * Upgrades Google (`googleusercontent.com`, `ggpht.com`) and YouTube (`ytimg.com`) cover URLs
     * to crisp Retina HD (`=w1080-h1080-l92-rj` by default), matching `hiResCover` in `catalog.ts`
     * while preserving `data:`, `blob:`, `asset:`, local `127.0.0.1` proxy URLs, and percent-encoding.
     */
    fun upgradeCoverUrlHiRes(url: String?, targetPx: Int = HIRES_ARTWORK_DIMENSION): String? {
        if (url == null) return null
        val trimmed = url.trim()
        if (trimmed.isEmpty()) return null
        if (
            trimmed.startsWith("data:", ignoreCase = true) ||
            trimmed.startsWith("blob:", ignoreCase = true) ||
            trimmed.startsWith("asset:", ignoreCase = true) ||
            trimmed.startsWith("http://127.0.0.1:", ignoreCase = true)
        ) {
            return trimmed
        }
        val dim = if (targetPx > 0) targetPx else HIRES_ARTWORK_DIMENSION
        return runCatching {
            val uri = URI(trimmed)
            val scheme = uri.scheme?.lowercase(Locale.ROOT)
            if (scheme != "https" && scheme != "http") return@runCatching trimmed
            val host = uri.host?.lowercase(Locale.ROOT) ?: return@runCatching trimmed
            val rawPath = uri.rawPath ?: return@runCatching trimmed

            val isGoogleCdn = host == "googleusercontent.com" ||
                host.endsWith(".googleusercontent.com") ||
                host == "ggpht.com" ||
                host.endsWith(".ggpht.com")
            if (isGoogleCdn) {
                val suffix = "=w$dim-h$dim-l90-rj"
                val updatedPath = when {
                    googleSizeSuffixRegex.containsMatchIn(rawPath) ->
                        googleSizeSuffixRegex.replace(rawPath, suffix)
                    !rawPath.contains('=') && rawPath.isNotEmpty() && rawPath != "/" ->
                        "$rawPath$suffix"
                    else -> rawPath
                }
                if (updatedPath == rawPath) return@runCatching trimmed
                return@runCatching rebuildUriWithRawPath(uri, updatedPath, keepQuery = true)
            }

            val isYtImg = host == "ytimg.com" || host.endsWith(".ytimg.com")
            if (isYtImg) {
                val match = ytImgLowResRegex.matchEntire(rawPath)
                if (match != null) {
                    val folder = match.groupValues[1]
                    val videoId = match.groupValues[2]
                    val ext = match.groupValues[4]
                    val updatedPath = "/$folder/$videoId/hqdefault.$ext"
                    return@runCatching rebuildUriWithRawPath(uri, updatedPath, keepQuery = false)
                }
            }
            trimmed
        }.getOrDefault(trimmed)
    }

    private fun rebuildUriWithRawPath(uri: URI, newRawPath: String, keepQuery: Boolean): String {
        val sb = StringBuilder()
        uri.scheme?.let { sb.append(it).append("://") }
        uri.rawAuthority?.let { sb.append(it) }
        sb.append(newRawPath)
        if (keepQuery && uri.rawQuery != null) {
            sb.append('?').append(uri.rawQuery)
        }
        if (uri.rawFragment != null) {
            sb.append('#').append(uri.rawFragment)
        }
        return sb.toString()
    }

    fun isAllowedUrl(value: String): Boolean = validatedUri(value) != null

    fun validatedUri(value: String): URI? = runCatching {
        val uri = URI(value)
        val host = uri.host?.lowercase(Locale.ROOT) ?: return@runCatching null
        if (uri.rawUserInfo != null || uri.rawFragment != null) return@runCatching null
        when (uri.scheme?.lowercase(Locale.ROOT)) {
            "https" -> {
                if (uri.port !in setOf(-1, 443) || !cdnDomains.any { host == it || host.endsWith(".$it") }) {
                    return@runCatching null
                }
                val authority = uri.rawAuthority.lowercase(Locale.ROOT)
                if (authority != host && authority != "$host:443") return@runCatching null
            }
            "http" -> {
                if (host != "127.0.0.1" || uri.port !in 1..65535 || uri.rawQuery != null ||
                    uri.rawAuthority != "127.0.0.1:${uri.port}" || !localCoverPath.matches(uri.rawPath ?: "")) {
                    return@runCatching null
                }
            }
            else -> return@runCatching null
        }
        uri
    }.getOrNull()

    fun computeInSampleSize(rawWidth: Int, rawHeight: Int, maxDim: Int = MAX_ARTWORK_DIMENSION): Int {
        if (rawWidth <= 0 || rawHeight <= 0 || maxDim <= 0) return 1
        var sample = 1
        var halfW = rawWidth / 2
        var halfH = rawHeight / 2
        while (halfW / sample >= maxDim || halfH / sample >= maxDim) {
            sample *= 2
        }
        return sample.coerceAtLeast(1)
    }
}
