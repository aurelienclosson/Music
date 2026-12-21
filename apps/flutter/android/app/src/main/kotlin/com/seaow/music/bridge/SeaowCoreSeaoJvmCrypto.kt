package com.seaow.music.bridge

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.RandomAccessFile
import java.net.URI
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Locale
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Pure-Kotlin `.seao` v2 offline container cryptography (`HKDF-SHA256` + `ChaCha20-Poly1305` in
 * 64 KiB AEAD chunks), HTTP `Range` parsing, cover URL normalization, and SSRF media URL allowlists
 * matching `core/src/ffi/offline.rs` & `core/src/offline/seao.rs` byte-for-byte.
 */
internal object SeaowCoreSeaoJvmCrypto {
    private val SEAO_MAGIC = byteArrayOf(
        'S'.code.toByte(),
        'E'.code.toByte(),
        'A'.code.toByte(),
        'O'.code.toByte(),
        0x02,
        0x00,
        0x00,
        0x00
    )
    private val SEAO_HKDF_INFO = "seaow-music-offline-seao-v2".toByteArray(Charsets.UTF_8)
    private val ACCOUNT_MASTER_KEY_INFO = "seaow-music-account-master-key-v2".toByteArray(Charsets.UTF_8)
    private const val SEAO_MIN_CHUNK = 1024
    private const val SEAO_MAX_CHUNK = 1_048_576
    private val csprng = SecureRandom()

    private data class ParsedHeader(
        val salt: ByteArray,
        val payloadLen: Long,
        val chunkSize: Int,
        val mimeCode: Int
    )

    fun deriveAccountMasterKey(accountId: String, deviceSecret: ByteArray): ByteArray {
        val trimmed = accountId.trim()
        if (trimmed.isEmpty()) throw FfiException.InvalidArgument("account_id must not be empty")
        if (deviceSecret.size < 16) {
            throw FfiException.InvalidArgument("device_secret must be at least 16 bytes")
        }
        return hkdfSha256(
            ikm = deviceSecret,
            salt = trimmed.toByteArray(Charsets.UTF_8),
            info = ACCOUNT_MASTER_KEY_INFO,
            length = 32
        )
    }

    fun deriveSeaoKey(accountKey: ByteArray, salt: ByteArray): FfiSeaoDerivedKeys {
        require32Bytes(accountKey, "account_key")
        require32Bytes(salt, "salt")
        val okm = hkdfSha256(ikm = accountKey, salt = salt, info = SEAO_HKDF_INFO, length = 68)
        return FfiSeaoDerivedKeys(
            fileKey = okm.copyOfRange(0, 32),
            headerKey = okm.copyOfRange(32, 64),
            noncePrefix = okm.copyOfRange(64, 68)
        )
    }

    fun encryptSeaoV2(
        path: String,
        accountKey: ByteArray,
        plaintext: ByteArray,
        mimeType: String
    ): FfiSeaoContainerInfo {
        val target = requireContainerFile(path)
        require32Bytes(accountKey, "account_key")
        target.parentFile?.mkdirs()

        val salt = ByteArray(32).also { csprng.nextBytes(it) }
        val chunkSize = SeaowCoreBridge.SEAO_CHUNK_BYTES
        val mimeCode = mimeToCode(mimeType)
        val canonicalMime = codeToMime(mimeCode)
        val keys = deriveSeaoKey(accountKey, salt)
        val header = encodeHeader(keys, salt, plaintext.size.toLong(), chunkSize, mimeCode)

        val suffix = salt.take(12).joinToString("") { b -> String.format(Locale.ROOT, "%02x", b) }
        val tmpFile = File(target.parentFile ?: File("."), "${target.name}.$suffix.tmp")
        val totalChunks = chunkCount(plaintext.size.toLong(), chunkSize)

        try {
            tmpFile.outputStream().buffered().use { out ->
                out.write(header)
                for (chunkIdx in 0 until totalChunks) {
                    val start = (chunkIdx * chunkSize).toInt()
                    val end = minOf(plaintext.size, start + chunkSize)
                    val slice = plaintext.copyOfRange(start, end)
                    val isFinal = (chunkIdx + 1L) == totalChunks
                    val nonce = chunkNonce(keys.noncePrefix, chunkIdx)
                    val aad = chunkAad(salt, chunkSize, mimeCode, chunkIdx, isFinal)
                    out.write(chacha20Poly1305Encrypt(keys.fileKey, nonce, slice, aad))
                }
            }
            Files.move(tmpFile.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
            return FfiSeaoContainerInfo(
                payloadLen = plaintext.size.toULong(),
                chunkSize = chunkSize.toUInt(),
                mimeType = canonicalMime,
                containerLen = target.length().toULong()
            )
        } catch (err: FfiException) {
            tmpFile.delete()
            throw err
        } catch (err: Throwable) {
            tmpFile.delete()
            throw FfiException.Io(err.message ?: "io_write_failed")
        }
    }

    fun inspectSeaoV2(path: String, accountKey: ByteArray): FfiSeaoContainerInfo {
        val target = requireContainerFile(path)
        require32Bytes(accountKey, "account_key")
        if (!target.isFile) throw FfiException.Io("file_not_found")
        RandomAccessFile(target, "r").use { raf ->
            val header = readAndVerifyFileHeader(raf, accountKey)
            val expectedLen = expectedContainerLen(header.payloadLen, header.chunkSize)
                ?: throw FfiException.Crypto("invalid_payload_length")
            return FfiSeaoContainerInfo(
                payloadLen = header.payloadLen.toULong(),
                chunkSize = header.chunkSize.toUInt(),
                mimeType = codeToMime(header.mimeCode),
                containerLen = expectedLen.toULong()
            )
        }
    }

    fun decryptSeaoV2Range(
        path: String,
        accountKey: ByteArray,
        start: ULong,
        end: ULong
    ): FfiSeaoRangeSlice {
        val target = requireContainerFile(path)
        require32Bytes(accountKey, "account_key")
        if (!target.isFile) throw FfiException.Io("file_not_found")

        RandomAccessFile(target, "r").use { raf ->
            val header = readAndVerifyFileHeader(raf, accountKey)
            if (header.payloadLen <= 0L || start > end || start >= header.payloadLen.toULong()) {
                throw FfiException.RangeNotSatisfiable("range_not_satisfiable")
            }
            val startLong = start.toLong()
            val clampedEndLong = minOf(
                if (end > Long.MAX_VALUE.toULong()) Long.MAX_VALUE else end.toLong(),
                header.payloadLen - 1L
            )
            val cs = header.chunkSize.toLong()
            val firstChunk = startLong / cs
            val lastChunk = clampedEndLong / cs
            val totalChunks = chunkCount(header.payloadLen, header.chunkSize)
            val stride = cs + SeaowCoreBridge.SEAO_TAG_BYTES
            val keys = deriveSeaoKey(accountKey, header.salt)

            raf.seek(SeaowCoreBridge.SEAO_HEADER_BYTES + firstChunk * stride)
            val out = ByteArrayOutputStream((clampedEndLong - startLong + 1L).toInt())

            for (chunkIdx in firstChunk..lastChunk) {
                val plainLen = if (chunkIdx + 1L == totalChunks) {
                    val rem = header.payloadLen % cs
                    (if (rem == 0L) cs else rem).toInt()
                } else {
                    header.chunkSize
                }
                val ctBuf = ByteArray(plainLen + SeaowCoreBridge.SEAO_TAG_BYTES)
                raf.readFully(ctBuf)
                val isFinal = (chunkIdx + 1L) == totalChunks
                val nonce = chunkNonce(keys.noncePrefix, chunkIdx)
                val aad = chunkAad(header.salt, header.chunkSize, header.mimeCode, chunkIdx, isFinal)
                val plainChunk = chacha20Poly1305Decrypt(keys.fileKey, nonce, ctBuf, aad)
                    ?: throw FfiException.Crypto("chunk_authentication_failed")

                val chunkStartByte = chunkIdx * cs
                val sliceStart = if (chunkIdx == firstChunk) (startLong - chunkStartByte).toInt() else 0
                val sliceEnd = if (chunkIdx == lastChunk) {
                    minOf(plainChunk.size, (clampedEndLong - chunkStartByte).toInt() + 1)
                } else {
                    plainChunk.size
                }
                out.write(plainChunk, sliceStart, sliceEnd - sliceStart)
            }

            return FfiSeaoRangeSlice(
                bytes = out.toByteArray(),
                start = start,
                end = clampedEndLong.toULong(),
                payloadLen = header.payloadLen.toULong(),
                mimeType = codeToMime(header.mimeCode)
            )
        }
    }

    fun parseHttpByteRange(rangeHeader: String?, totalLen: ULong): FfiHttpByteRange {
        val raw = rangeHeader?.trim().orEmpty()
        if (raw.isEmpty()) {
            val end = if (totalLen == 0uL) 0uL else totalLen - 1uL
            return FfiHttpByteRange(0uL, end, totalLen, totalLen, isPartial = false)
        }
        if (totalLen == 0uL || !raw.startsWith("bytes=")) {
            throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
        }
        val firstSpec = raw.removePrefix("bytes=").trim().substringBefore(',').trim()
        val dashIdx = firstSpec.indexOf('-')
        if (dashIdx < 0) throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
        val startStr = firstSpec.substring(0, dashIdx).trim()
        val endStr = firstSpec.substring(dashIdx + 1).trim()

        if (startStr.isEmpty()) {
            val suffix = endStr.toULongOrNull()
                ?: throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
            if (suffix == 0uL) throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
            val start = if (suffix >= totalLen) 0uL else totalLen - suffix
            val end = totalLen - 1uL
            return FfiHttpByteRange(start, end, end - start + 1uL, totalLen, isPartial = true)
        }

        val start = startStr.toULongOrNull()
            ?: throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
        if (start >= totalLen) throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
        val end = if (endStr.isEmpty()) {
            totalLen - 1uL
        } else {
            val parsedEnd = endStr.toULongOrNull()
                ?: throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
            minOf(parsedEnd, totalLen - 1uL)
        }
        if (start > end) throw FfiException.RangeNotSatisfiable("invalid_or_unsatisfiable_byte_range")
        return FfiHttpByteRange(start, end, end - start + 1uL, totalLen, isPartial = true)
    }

    fun isAllowedMediaUrl(url: String, kind: FfiMediaUrlKind): Boolean {
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        if (!uri.scheme.equals("https", ignoreCase = true) || uri.rawUserInfo != null) return false
        val host = uri.host?.lowercase(Locale.ROOT) ?: return false
        val isStream = hostMatches(host, "googlevideo.com") || hostMatches(host, "youtube.com")
        val isCover = hostMatches(host, "googleusercontent.com") ||
            hostMatches(host, "ggpht.com") ||
            hostMatches(host, "ytimg.com") ||
            host == "music.youtube.com"
        return when (kind) {
            FfiMediaUrlKind.STREAM -> isStream
            FfiMediaUrlKind.COVER -> isCover
            FfiMediaUrlKind.ANY_MEDIA -> isStream || isCover
        }
    }

    fun normalizeCoverUrl(url: String): FfiNormalizedCover {
        val trimmed = url.trim()
        if (trimmed.startsWith("http://127.0.0.1:") && trimmed.contains("/cover/")) {
            val afterCover = trimmed.substringAfter("/cover/", "")
            val hashPart = afterCover.substringAfter('/', "").substringBefore('?').substringBefore('#')
            if (hashPart.isNotEmpty() && hashPart.length <= 128 &&
                hashPart.all { it.isLetterOrDigit() || it == '_' || it == '-' }
            ) {
                return FfiNormalizedCover(trimmed, hashPart)
            }
        }
        val isGoogleThumb = (trimmed.contains("googleusercontent.com") || trimmed.contains("ggpht.com")) &&
            trimmed.contains('=')
        val baseForHash = if (isGoogleThumb) trimmed.substringBeforeLast('=') else trimmed
        val sha256 = MessageDigest.getInstance("SHA-256").digest(baseForHash.toByteArray(Charsets.UTF_8))
        val hash = sha256.take(12).joinToString("") { b -> String.format(Locale.ROOT, "%02x", b) }
        val fetchUrl = when {
            trimmed.startsWith("data:") || trimmed.startsWith("http://127.0.0.1:") -> trimmed
            isGoogleThumb -> "$baseForHash=w544-h544-l90-rj"
            else -> trimmed
        }
        return FfiNormalizedCover(fetchUrl = fetchUrl, hash = hash)
    }

    private fun require32Bytes(bytes: ByteArray, name: String) {
        if (bytes.size != 32) {
            throw FfiException.InvalidArgument("$name must be exactly 32 bytes (got ${bytes.size})")
        }
    }

    private fun requireContainerFile(path: String): File {
        val trimmed = path.trim()
        if (trimmed.isEmpty()) throw FfiException.InvalidArgument("container path must not be empty")
        return File(trimmed)
    }

    private fun hostMatches(host: String, domain: String): Boolean =
        host == domain || host.endsWith(".$domain")

    private fun mimeToCode(mime: String): Int =
        when (mime.substringBefore(';').trim().lowercase(Locale.ROOT)) {
            "audio/webm", "video/webm" -> 1
            "audio/mp4", "audio/x-m4a", "video/mp4" -> 2
            "audio/mpeg", "audio/mp3" -> 3
            "audio/ogg", "audio/opus" -> 4
            "image/jpeg", "image/jpg" -> 10
            "image/png" -> 11
            "image/webp" -> 12
            else -> 0
        }

    private fun codeToMime(code: Int): String = when (code) {
        1 -> "audio/webm"
        2 -> "audio/mp4"
        3 -> "audio/mpeg"
        4 -> "audio/ogg"
        10 -> "image/jpeg"
        11 -> "image/png"
        12 -> "image/webp"
        else -> "application/octet-stream"
    }

    private fun chunkCount(payloadLen: Long, chunkSize: Int): Long =
        if (payloadLen <= 0L || chunkSize <= 0) 0L else (payloadLen + chunkSize - 1L) / chunkSize

    private fun expectedContainerLen(payloadLen: Long, chunkSize: Int): Long? {
        if (chunkSize !in SEAO_MIN_CHUNK..SEAO_MAX_CHUNK || payloadLen < 0L) return null
        val chunks = chunkCount(payloadLen, chunkSize)
        return SeaowCoreBridge.SEAO_HEADER_BYTES + payloadLen + chunks * SeaowCoreBridge.SEAO_TAG_BYTES
    }

    private fun chunkNonce(noncePrefix: ByteArray, counterLeUnsigned: Long): ByteArray {
        val buf = ByteBuffer.allocate(12).order(ByteOrder.LITTLE_ENDIAN)
        buf.put(noncePrefix, 0, 4)
        buf.putLong(counterLeUnsigned)
        return buf.array()
    }

    private fun chunkAad(salt: ByteArray, chunkSize: Int, mimeCode: Int, chunkIndex: Long, isFinal: Boolean): ByteArray {
        val buf = ByteBuffer.allocate(57).order(ByteOrder.LITTLE_ENDIAN)
        buf.put(SEAO_MAGIC)
        buf.put(salt, 0, 32)
        buf.putInt(chunkSize)
        buf.putInt(mimeCode)
        buf.putLong(chunkIndex)
        buf.put(if (isFinal) 1.toByte() else 0.toByte())
        return buf.array()
    }

    private fun encodeHeader(keys: FfiSeaoDerivedKeys, salt: ByteArray, payloadLen: Long, chunkSize: Int, mimeCode: Int): ByteArray {
        val buf = ByteBuffer.allocate(80).order(ByteOrder.LITTLE_ENDIAN)
        buf.put(SEAO_MAGIC)
        buf.put(salt, 0, 32)
        buf.putLong(payloadLen)
        buf.putInt(chunkSize)
        buf.putInt(mimeCode)
        buf.putLong(0L)
        val prefix64 = buf.array().copyOfRange(0, 64)
        val tag = chacha20Poly1305Encrypt(keys.headerKey, chunkNonce(keys.noncePrefix, -1L), ByteArray(0), prefix64)
        System.arraycopy(tag, 0, buf.array(), 64, 16)
        return buf.array()
    }

    private fun readAndVerifyFileHeader(raf: RandomAccessFile, accountKey: ByteArray): ParsedHeader {
        val actualLen = raf.length()
        if (actualLen < SeaowCoreBridge.SEAO_HEADER_BYTES) throw FfiException.Crypto("invalid_payload_length")
        val raw = ByteArray(SeaowCoreBridge.SEAO_HEADER_BYTES)
        raf.seek(0L)
        raf.readFully(raw)
        for (i in SEAO_MAGIC.indices) {
            if (raw[i] != SEAO_MAGIC[i]) throw FfiException.Crypto("invalid_magic")
        }
        for (i in 56 until 64) {
            if (raw[i] != 0.toByte()) throw FfiException.Crypto("invalid_header_reserved")
        }
        val salt = raw.copyOfRange(8, 40)
        val meta = ByteBuffer.wrap(raw, 40, 16).order(ByteOrder.LITTLE_ENDIAN)
        val payloadLen = meta.long
        val chunkSize = meta.int
        val mimeCode = meta.int
        if (chunkSize !in SEAO_MIN_CHUNK..SEAO_MAX_CHUNK || payloadLen < 0L) {
            throw FfiException.Crypto("invalid_chunk_size")
        }
        val keys = deriveSeaoKey(accountKey, salt)
        val valid = chacha20Poly1305Decrypt(
            keys.headerKey,
            chunkNonce(keys.noncePrefix, -1L),
            raw.copyOfRange(64, 80),
            raw.copyOfRange(0, 64)
        )
        if (valid == null) throw FfiException.Crypto("account_mismatch")
        val expected = expectedContainerLen(payloadLen, chunkSize)
            ?: throw FfiException.Crypto("invalid_payload_length")
        if (actualLen != expected) throw FfiException.Crypto("invalid_payload_length")
        return ParsedHeader(salt, payloadLen, chunkSize, mimeCode)
    }

    private fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray {
        val extract = Mac.getInstance("HmacSHA256")
        extract.init(SecretKeySpec(salt, "HmacSHA256"))
        val prk = extract.doFinal(ikm)
        val expand = Mac.getInstance("HmacSHA256")
        expand.init(SecretKeySpec(prk, "HmacSHA256"))
        val okm = ByteArray(length)
        var prev = ByteArray(0)
        var offset = 0
        var counter = 1
        while (offset < length) {
            expand.reset()
            expand.update(prev)
            expand.update(info)
            expand.update(counter.toByte())
            prev = expand.doFinal()
            val n = minOf(prev.size, length - offset)
            System.arraycopy(prev, 0, okm, offset, n)
            offset += n
            counter++
        }
        return okm
    }

    private fun chacha20Poly1305Encrypt(key: ByteArray, nonce12: ByteArray, plain: ByteArray, aad: ByteArray): ByteArray {
        val cipher = Cipher.getInstance("ChaCha20-Poly1305")
        cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "ChaCha20"), IvParameterSpec(nonce12))
        cipher.updateAAD(aad)
        return cipher.doFinal(plain)
    }

    private fun chacha20Poly1305Decrypt(key: ByteArray, nonce12: ByteArray, ct: ByteArray, aad: ByteArray): ByteArray? =
        runCatching {
            val cipher = Cipher.getInstance("ChaCha20-Poly1305")
            cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "ChaCha20"), IvParameterSpec(nonce12))
            cipher.updateAAD(aad)
            cipher.doFinal(ct)
        }.getOrNull()
}
