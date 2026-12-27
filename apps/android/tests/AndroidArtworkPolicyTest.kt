package com.seaow.music

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidArtworkPolicyTest {
    private val token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    private val hash = "0123456789abcdef01234567"
    private val localPath = "/cover/$token/$hash"

    @Test fun thumbnailCdnsAllowHttpsAndTheirRealSubdomains() {
        for (url in listOf(
            "https://googleusercontent.com/cover=w544-h544-l90-rj",
            "https://lh3.googleusercontent.com/cover=w544-h544-l90-rj",
            "https://i.ytimg.com/vi/video/hqdefault.jpg?rs=signature",
            "https://ytimg.com/cover", "https://yt3.ggpht.com/cover", "https://ggpht.com/cover",
            "HTTPS://LH3.GOOGLEUSERCONTENT.COM:443/cover",
            "https://lh3.googleusercontent.com/cover%20art?x=%2f"
        )) assertTrue(url, AndroidArtworkPolicy.isAllowedUrl(url))
    }

    @Test fun remoteHostsRequireExactCdnSuffixNoCredentialsAndNoFragment() {
        for (url in listOf(
            "http://lh3.googleusercontent.com/cover", "https://evil.test/cover",
            "https://evilgoogleusercontent.com/cover", "https://googleusercontent.com.evil.test/cover",
            "https://evilytimg.com/cover", "https://ggpht.com.evil.test/cover",
            "https://lh3.googleusercontent.com./cover", "https://user@lh3.googleusercontent.com/cover",
            "https://lh3.googleusercontent.com@evil.test/cover", "https://lh3.googleusercontent.com:80/cover",
            "https://lh3.googleusercontent.com:444/cover", "https://lh3.googleusercontent.com:0/cover",
            "https://lh3.googleusercontent.com:65536/cover", "https://lh3.googleusercontent.com:/cover",
            "https://lh3.googleusercontent.com:0443/cover", "https://lh3.googleusercontent.com/cover#fragment",
            "https://lh3.googleusercontent.com/cover#", "https://%6ch3.googleusercontent.com/cover"
        )) assertFalse(url, AndroidArtworkPolicy.isAllowedUrl(url))
    }

    @Test fun localProxyRequiresExactIpv4PortAndCurrentTokenHashFormat() {
        for (port in listOf(1, 5183, 32123, 65535)) {
            val url = "http://127.0.0.1:$port$localPath"
            assertTrue(url, AndroidArtworkPolicy.isAllowedUrl(url))
            assertEquals("127.0.0.1", AndroidArtworkPolicy.validatedUri(url)?.host)
        }
    }

    @Test fun localProxyRejectsMissingInvalidAndAmbiguousPortsOrHosts() {
        for (authority in listOf(
            "127.0.0.1", "127.0.0.1:0", "127.0.0.1:65536", "127.0.0.1:-1", "127.0.0.1:",
            "127.0.0.1:05183", "127.0.0.2:5183", "127.1:5183", "2130706433:5183",
            "0177.0.0.1:5183", "127.0.0.1.:5183", "localhost:5183", "[::1]:5183",
            "127.0.0.1.evil.test:5183", "user@127.0.0.1:5183", "127.0.0.1:80@192.168.1.1"
        )) {
            val url = "http://$authority$localPath"
            assertFalse(url, AndroidArtworkPolicy.isAllowedUrl(url))
        }
    }

    @Test fun localProxyRejectsOtherRoutesEncodingQueriesFragmentsAndMalformedIdentifiers() {
        for (path in listOf(
            "/stream/$token/$hash", "/admin?x=/cover/", "$localPath?x=1", "$localPath?", "$localPath#x", "$localPath#",
            "/cover/$token/../$hash", "/cover/$token/$hash/extra", "/cover/$token/$hash/",
            "/cover/$token", "/cover//", "/cover/${token.dropLast(1)}/$hash", "/cover/${token}a/$hash",
            "/cover/${token.replace('a', 'G')}/$hash", "/cover/$token/${hash.dropLast(1)}",
            "/cover/$token/${hash}0", "/cover/$token/${hash.uppercase()}", "/cover/$token/${hash.replace('a', 'g')}",
            "/cover/$token/%30${hash.drop(1)}", "/%63over/$token/$hash", "/cover%2f$token/$hash"
        )) {
            val url = "http://127.0.0.1:5183$path"
            assertFalse(url, AndroidArtworkPolicy.isAllowedUrl(url))
        }
        assertFalse(AndroidArtworkPolicy.isAllowedUrl("http://127.0.0.1:80@192.168.1.1/admin?x=/cover/"))
    }

    @Test fun nonWebMalformedAndEncodedAuthoritiesNeverReachTheNativeFetcher() {
        for (url in listOf(
            "", "javascript:alert(1)", "file:///private/cover", "content://private/cover", "data:image/png,test",
            "//lh3.googleusercontent.com/cover", "https:///cover", "https://lh3.googleusercontent.com\\@evil.test/cover",
            "https://lh3.googleusercontent.com\n.evil.test/cover", "https://lh3.googleusercontent.com/with space",
            "http://%31%32%37.0.0.1:5183$localPath", "http://127.0.0.1%3a5183$localPath",
            "http://127.0.0.1:5183%40evil.test$localPath", "http://127.0.0.1:5183/cover/$token/%2e%2e"
        )) assertFalse(url, AndroidArtworkPolicy.isAllowedUrl(url))
    }

    @Test fun artworkDownsamplingCapsLargeImagesSafely() {
        assertEquals(1, AndroidArtworkPolicy.computeInSampleSize(512, 512))
        assertEquals(2, AndroidArtworkPolicy.computeInSampleSize(1024, 1024))
        assertEquals(4, AndroidArtworkPolicy.computeInSampleSize(2048, 2048))
        assertEquals(8, AndroidArtworkPolicy.computeInSampleSize(4096, 4096))
        assertEquals(1, AndroidArtworkPolicy.computeInSampleSize(0, -1))
    }

    @Test fun coilMemoryAndDiskCachesAndCanonicalFifeDimensionsAreTightlyBounded() {
        assertEquals(256, AndroidArtworkPolicy.LIST_ARTWORK_DIMENSION)
        assertEquals(544, AndroidArtworkPolicy.HERO_ARTWORK_DIMENSION)
        assertEquals(544, AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION)
        assertEquals(12L * 1024 * 1024, AndroidArtworkPolicy.COIL_MEMORY_CACHE_MAX_BYTES)
        assertEquals(48L * 1024 * 1024, AndroidArtworkPolicy.COIL_DISK_CACHE_MAX_BYTES)
    }

    @Test fun upgradeCoverUrlHiResUpgradesGoogleUserContentAndGgphtThumbnailsToCanonicalFife544() {
        assertEquals(
            "https://lh3.googleusercontent.com/a-/ALV-UjX123=w544-h544-l90-rj",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://lh3.googleusercontent.com/a-/ALV-UjX123=w120-h120-l90-rj"
            )
        )
        assertEquals(
            "https://lh3.googleusercontent.com/cover=w256-h256-l90-rj",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://lh3.googleusercontent.com/cover=w544-h544-p-l90-rj",
                targetPx = AndroidArtworkPolicy.LIST_ARTWORK_DIMENSION
            )
        )
        assertEquals(
            "https://yt3.ggpht.com/ytc/AIdro_k=w544-h544-l90-rj",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://yt3.ggpht.com/ytc/AIdro_k=s176-c-k-c0x00ffffff-no-rj-mo"
            )
        )
        assertEquals(
            "https://lh3.googleusercontent.com/rawAssetIdWithoutParams=w544-h544-l90-rj",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://lh3.googleusercontent.com/rawAssetIdWithoutParams"
            )
        )
        assertEquals(
            "https://lh3.googleusercontent.com/cover%20art=w544-h544-l90-rj?x=%2f",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://lh3.googleusercontent.com/cover%20art=w60-h60?x=%2f",
                targetPx = 544
            )
        )
        assertTrue(
            AndroidArtworkPolicy.isAllowedUrl(
                AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                    "https://lh3.googleusercontent.com/a-/ALV-UjX123=w120-h120-l90-rj"
                )!!
            )
        )
    }

    @Test fun upgradeCoverUrlHiResUpgradesYtimgLowResAndPreservesLocalAndSpecialSchemes() {
        assertEquals(
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://i.ytimg.com/vi/dQw4w9WgXcQ/default.jpg?sqp=-oaymw"
            )
        )
        assertEquals(
            "https://i.ytimg.com/vi_webp/dQw4w9WgXcQ/hqdefault.webp",
            AndroidArtworkPolicy.upgradeCoverUrlHiRes(
                "https://i.ytimg.com/vi_webp/dQw4w9WgXcQ/mqdefault.webp"
            )
        )
        val maxRes = "https://i.ytimg.com/vi/dQw4w9WgXcQ/maxresdefault.jpg"
        assertEquals(maxRes, AndroidArtworkPolicy.upgradeCoverUrlHiRes(maxRes))

        val localProxyUrl = "http://127.0.0.1:5183$localPath"
        assertEquals(localProxyUrl, AndroidArtworkPolicy.upgradeCoverUrlHiRes(localProxyUrl))
        assertEquals("data:image/png;base64,AAAA", AndroidArtworkPolicy.upgradeCoverUrlHiRes("data:image/png;base64,AAAA"))
        assertEquals(null, AndroidArtworkPolicy.upgradeCoverUrlHiRes(null))
        assertEquals(null, AndroidArtworkPolicy.upgradeCoverUrlHiRes("   "))
    }
}
