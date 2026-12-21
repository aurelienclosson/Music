package com.seaow.music.media

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceException
import androidx.media3.datasource.DataSpec
import com.seaow.music.bridge.FfiException
import com.seaow.music.bridge.SeaowCoreBindings
import com.seaow.music.bridge.SeaowCoreBridge
import java.io.File
import java.io.IOException

/**
 * AndroidX Media3 [DataSource] decrypting `.seao` v2 offline audio containers strictly in RAM across
 * 64 KiB `ChaCha20-Poly1305` chunks via [SeaowCoreBridge] / [SeaoChunkedStreamWindow].
 *
 * Security & privacy invariants:
 * - Zero cleartext audio bytes ever touch disk or external cache directories.
 * - Authenticated 80-byte `.seao` v2 headers and per-chunk Poly1305 tags are verified before
 *   returning a single sample to Media3's extractor pipeline.
 * - Key material and decrypted chunk buffers are wiped deterministically in [close].
 */
@UnstableApi
class SeaowSeaoDataSource(
    private val accountKeyProvider: () -> ByteArray?,
    private val offlineRootProvider: () -> File,
    private val coreBridge: SeaowCoreBindings = SeaowCoreBridge
) : BaseDataSource(/* isNetwork = */ false) {

    companion object {
        const val SCHEME_SEAO = "seao"
        const val HOST_OFFLINE = "offline"

        fun buildTrackUri(trackOrContainerId: String): Uri =
            Uri.Builder()
                .scheme(SCHEME_SEAO)
                .authority(HOST_OFFLINE)
                .appendPath(trackOrContainerId)
                .build()

        fun isSeaoUri(uri: Uri?): Boolean {
            if (uri == null) return false
            if (uri.scheme.equals(SCHEME_SEAO, ignoreCase = true)) return true
            return uri.scheme.equals("file", ignoreCase = true) &&
                (uri.path?.endsWith(".seao", ignoreCase = true) == true)
        }
    }

    class Factory(
        private val accountKeyProvider: () -> ByteArray?,
        private val offlineRootProvider: () -> File,
        private val coreBridge: SeaowCoreBindings = SeaowCoreBridge
    ) : DataSource.Factory {
        override fun createDataSource(): DataSource =
            SeaowSeaoDataSource(accountKeyProvider, offlineRootProvider, coreBridge)
    }

    private var activeUri: Uri? = null
    private var window: SeaoChunkedStreamWindow? = null
    private var opened = false

    @Throws(DataSourceException::class)
    override fun open(dataSpec: DataSpec): Long {
        val uri = dataSpec.uri
        val accountKey = accountKeyProvider()
            ?: throw DataSourceException(
                IOException("Missing active account key for .seao v2 playback"),
                PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE
            )
        val containerFile = resolveContainerFile(uri)
        transferInitializing(dataSpec)

        val streamWindow = SeaoChunkedStreamWindow(
            seaoFilePath = containerFile.absolutePath,
            accountKey = accountKey,
            coreBridge = coreBridge
        )
        try {
            val reqLen = if (dataSpec.length == C.LENGTH_UNSET.toLong()) -1L else dataSpec.length
            val remaining = streamWindow.open(startPosition = dataSpec.position, requestedLength = reqLen)
            window = streamWindow
            activeUri = uri
            opened = true
            transferStarted(dataSpec)
            return remaining
        } catch (err: FfiException.RangeNotSatisfiable) {
            streamWindow.close()
            throw DataSourceException(err, PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE)
        } catch (err: FfiException) {
            streamWindow.close()
            throw DataSourceException(err, PlaybackException.ERROR_CODE_IO_UNSPECIFIED)
        }
    }

    @Throws(DataSourceException::class)
    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        val activeWindow = window ?: return C.RESULT_END_OF_INPUT
        return try {
            val readCount = activeWindow.read(buffer, offset, length)
            if (readCount == -1) {
                C.RESULT_END_OF_INPUT
            } else {
                bytesTransferred(readCount)
                readCount
            }
        } catch (err: FfiException) {
            throw DataSourceException(err, PlaybackException.ERROR_CODE_IO_UNSPECIFIED)
        }
    }

    override fun getUri(): Uri? = activeUri

    override fun close() {
        activeUri = null
        try {
            window?.close()
        } finally {
            window = null
            if (opened) {
                opened = false
                transferEnded()
            }
        }
    }

    @Throws(DataSourceException::class)
    private fun resolveContainerFile(uri: Uri): File {
        if (uri.scheme.equals("file", ignoreCase = true)) {
            val path = uri.path ?: throw DataSourceException(
                IOException("Empty file path"),
                PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND
            )
            return File(path)
        }
        val rawId = uri.lastPathSegment?.trim().orEmpty()
        val safeId = rawId.removeSuffix(".seao")
        val isSafe = safeId.isNotEmpty() &&
            safeId.length <= 128 &&
            safeId.all { it.isLetterOrDigit() || it == '_' || it == '-' }
        if (!isSafe) {
            throw DataSourceException(
                IOException("Unsafe .seao track identifier"),
                PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS
            )
        }
        return File(offlineRootProvider(), "$safeId.seao")
    }
}
