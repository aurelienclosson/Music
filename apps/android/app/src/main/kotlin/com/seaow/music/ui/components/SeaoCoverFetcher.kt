package com.seaow.music.ui.components

import android.content.Context
import coil3.ImageLoader
import coil3.decode.DataSource
import coil3.decode.ImageSource
import coil3.disk.DiskCache
import coil3.fetch.FetchResult
import coil3.fetch.Fetcher
import coil3.fetch.SourceFetchResult
import coil3.memory.MemoryCache
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.Options
import coil3.request.crossfade
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.bridge.SeaowRuntimeGateway
import okhttp3.OkHttpClient
import okhttp3.Request
import okio.Buffer
import okio.FileSystem
import okio.Path.Companion.toOkioPath
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * Coil 3 request key representing a Seaow cover URL that resolves offline `.seao` v2 encrypted
 * covers strictly in RAM before falling back to allowlisted HTTPS artwork.
 */
data class SeaoCoverRequest(
    val url: String,
    val targetPx: Int = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION
)

/**
 * Custom Coil 3 [Fetcher] enforcing Seaow offline encryption, 1080p Retina HD artwork upgrading,
 * and SSRF artwork invariants:
 * 1. Attempts RAM-only decryption of `covers/<hash>.seao` via [SeaowRuntimeGateway.readOfflineCover]
 *    using the original [SeaoCoverRequest.url] so downloaded tracks always hit offline cache.
 * 2. Upgrades Google/YouTube CDN thumbnails to `1080×1080` HD via
 *    [AndroidArtworkPolicy.upgradeCoverUrlHiRes] and falls back transparently to raw `url` on error.
 */
class SeaoCoverFetcher(
    private val request: SeaoCoverRequest,
    private val options: Options,
    private val runtimeProvider: () -> SeaowRuntimeGateway?,
    private val httpClient: OkHttpClient
) : Fetcher {

    override suspend fun fetch(): FetchResult {
        val rawUrl = request.url.trim()
        if (rawUrl.isEmpty()) {
            throw IOException("Empty cover URL")
        }

        // 1. Offline RAM-only `.seao` cover decryption first (zero network, zero disk cleartext)
        val offlineCover = runCatching {
            runtimeProvider()?.readOfflineCover(rawUrl)
        }.getOrNull()
        if (offlineCover != null && offlineCover.bytes.isNotEmpty()) {
            val buffer = Buffer().write(offlineCover.bytes)
            return SourceFetchResult(
                source = ImageSource(source = buffer, fileSystem = FileSystem.SYSTEM),
                mimeType = offlineCover.mimeType.ifBlank { "image/jpeg" },
                dataSource = DataSource.DISK
            )
        }

        // 2. Try 1080p HD upgraded URL first (when targetPx > 0), with transparent fallback to rawUrl
        val upgradedUrl = if (request.targetPx > 0) {
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(rawUrl, request.targetPx) ?: rawUrl
        } else {
            rawUrl
        }

        if (upgradedUrl != rawUrl && AndroidArtworkPolicy.isAllowedUrl(upgradedUrl)) {
            val upgradedResult = runCatching { fetchNetworkBytes(upgradedUrl) }.getOrNull()
            if (upgradedResult != null) {
                return upgradedResult
            }
        }

        return fetchNetworkBytes(rawUrl)
    }

    private fun fetchNetworkBytes(targetUrl: String): SourceFetchResult {
        if (!AndroidArtworkPolicy.isAllowedUrl(targetUrl)) {
            throw IOException("Blocked untrusted cover origin")
        }
        val httpReq = Request.Builder()
            .url(targetUrl)
            .header("User-Agent", "SeaowMusic/2.2 (Android)")
            .build()
        httpClient.newCall(httpReq).execute().use { response ->
            if (!response.isSuccessful) {
                throw IOException("Artwork HTTP ${response.code}")
            }
            val body = response.body ?: throw IOException("Empty artwork body")
            val bytes = body.bytes()
            if (bytes.isEmpty() || bytes.size > MAX_COVER_BYTES) {
                throw IOException("Invalid artwork payload size")
            }
            val mime = response.header("Content-Type")
                ?.substringBefore(';')
                ?.trim()
                ?.takeIf { it.startsWith("image/") }
                ?: "image/jpeg"
            val buffer = Buffer().write(bytes)
            return SourceFetchResult(
                source = ImageSource(source = buffer, fileSystem = FileSystem.SYSTEM),
                mimeType = mime,
                dataSource = DataSource.NETWORK
            )
        }
    }

    class Factory(
        private val runtimeProvider: () -> SeaowRuntimeGateway?,
        private val httpClient: OkHttpClient
    ) : Fetcher.Factory<SeaoCoverRequest> {
        override fun create(
            data: SeaoCoverRequest,
            options: Options,
            imageLoader: ImageLoader
        ): Fetcher = SeaoCoverFetcher(data, options, runtimeProvider, httpClient)
    }

    companion object {
        private const val MAX_COVER_BYTES = 8 * 1024 * 1024
    }
}

/**
 * Process-scoped Coil 3 [ImageLoader] singleton wired to [SeaoCoverFetcher] and OkHttp.
 */
object SeaowImageLoader {
    @Volatile
    private var instance: ImageLoader? = null

    @Volatile
    private var runtimeProviderRef: () -> SeaowRuntimeGateway? = { null }

    fun bindRuntimeProvider(provider: () -> SeaowRuntimeGateway?) {
        runtimeProviderRef = provider
    }

    fun get(context: Context): ImageLoader = instance ?: synchronized(this) {
        instance ?: buildImageLoader(context.applicationContext).also { instance = it }
    }

    private fun buildImageLoader(appContext: Context): ImageLoader {
        val okHttp = OkHttpClient.Builder()
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(15, TimeUnit.SECONDS)
            .followRedirects(true)
            .followSslRedirects(false)
            .build()

        return ImageLoader.Builder(appContext)
            .components {
                add(SeaoCoverFetcher.Factory(runtimeProvider = { runtimeProviderRef() }, httpClient = okHttp))
                add(OkHttpNetworkFetcherFactory(callFactory = { okHttp }))
            }
            .memoryCache {
                MemoryCache.Builder()
                    .maxSizeBytes(AndroidArtworkPolicy.COIL_MEMORY_CACHE_MAX_BYTES)
                    .build()
            }
            .diskCache {
                DiskCache.Builder()
                    .directory(File(appContext.cacheDir, "seaow_coil_covers").toOkioPath())
                    .maxSizeBytes(AndroidArtworkPolicy.COIL_DISK_CACHE_MAX_BYTES)
                    .build()
            }
            .crossfade(180)
            .build()
    }
}
