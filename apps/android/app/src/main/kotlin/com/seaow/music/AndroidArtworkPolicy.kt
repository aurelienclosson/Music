package com.seaow.music

import java.net.URI
import java.util.Locale

/** Restrict native artwork requests to thumbnail CDNs and the tokenized local cover proxy. */
internal object AndroidArtworkPolicy {
    const val MAX_ARTWORK_BYTES = 4 * 1024 * 1024
    const val MAX_ARTWORK_DIMENSION = 512

    private val cdnDomains = listOf("googleusercontent.com", "ytimg.com", "ggpht.com")
    // stream_proxy.rs creates a 64-character lowercase hex CSPRNG token; offline.rs uses 12 SHA-256 bytes (24 hex chars).
    private val localCoverPath = Regex("/cover/[0-9a-f]{64}/[0-9a-f]{24}")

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
