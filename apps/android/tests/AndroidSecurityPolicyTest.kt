package com.seaow.music

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidSecurityPolicyTest {
    @Test fun musicCookiesUseOnlyTheBrowserScopedMusicOrigin() {
        val requested = mutableListOf<String>()
        val cookies = AndroidSecurityPolicy.musicCookieHeader { url ->
            requested.add(url)
            if (url == "https://music.youtube.com/") "SAPISID=youtube; SID=music" else "GOOGLE_ONLY=secret"
        }
        org.junit.Assert.assertEquals(listOf("https://music.youtube.com/"), requested)
        org.junit.Assert.assertEquals("SAPISID=youtube; SID=music", cookies)
        assertFalse(cookies.contains("GOOGLE_ONLY"))
    }

    @Test fun missingMusicCookiesNeverFallBackToGoogleCookies() {
        val requested = mutableListOf<String>()
        val cookies = AndroidSecurityPolicy.musicCookieHeader { url ->
            requested.add(url)
            if (url == "https://music.youtube.com/") null else "SAPISID=google"
        }
        org.junit.Assert.assertEquals("", cookies)
        org.junit.Assert.assertEquals(listOf("https://music.youtube.com/"), requested)
    }

    @Test fun loginAllowsHttpsGoogleAndYoutubeFlows() {
        for (url in listOf(
            "https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fwww.youtube.com%2Fsignin",
            "https://accounts.google.fr/SetSID?ssdc=1",
            "https://consent.google.fr/m?continue=https%3A%2F%2Fmusic.youtube.com%2F",
            "https://accounts.google.co.uk/CheckCookie",
            "https://accounts.google.com.br/ServiceLogin",
            "https://www.youtube.com/signin?action_handle_signin=true",
            "https://music.youtube.com/", "https://myaccount.google.com/", "https://accounts.youtube.com/",
            "HTTPS://ACCOUNTS.GOOGLE.COM:443/AccountChooser", "https://policies.google.com/privacy",
            "https://ssl.gstatic.com/accounts/static/foo.js",
            "https://googleusercontent.com/avatar.png",
            "https://lh3.googleusercontent.com/a/ACg8ocK123=s96-c"
        )) assertTrue(url, AndroidSecurityPolicy.isTrustedAuthUrl(url))
    }

    @Test fun loginRejectsLookalikesCredentialsInUrlAndInsecureTransport() {
        for (url in listOf(
            "https://evilgoogle.com/", "https://evilyoutube.com/", "https://google.com.evil.test/",
            "https://youtube.com.evil.test/", "https://accounts.google.com@evil.test/",
            "https://evilgoogleusercontent.com/", "https://googleusercontent.com.evil.test/",
            "http://lh3.googleusercontent.com/avatar.png",
            "https://evil.test@accounts.google.com/", "http://accounts.google.com/",
            "https://accounts.google.com:444/", "https://accounts.google.com:0/",
            "https://accounts.google.com:65536/", "https://accounts.google.com./",
            "https://accounts.google.com\\@evil.test/", "https://accounts.google.com\n.evil.test/",
            "https://%61ccounts.google.com/", "https://accounts.googlé.com/", "//accounts.google.com/",
            "https://evilgoogle.fr/", "https://accounts.google.fr.evil.test/", "https://accounts.google.fr.uk/",
            "https://accounts.google.fr./", "https://accounts.google.12/"
        )) assertFalse(url, AndroidSecurityPolicy.isTrustedAuthUrl(url))
    }

    @Test fun customSchemesCannotCompleteLoginOrOpenThroughTheBrowserBridge() {
        for (url in listOf("javascript:alert(1)", "intent://accounts.google.com/", "market://details?id=test",
            "file:///data/user/0/com.seaow.music/files/identity.json", "content://private/item", "data:text/html,hello")) {
            assertFalse(url, AndroidSecurityPolicy.isTrustedAuthUrl(url))
            assertFalse(url, AndroidSecurityPolicy.isExternalWebUrl(url))
        }
    }

    @Test fun secretCallbacksOnlyTargetThePackagedApplicationOrigin() {
        for (url in listOf("http://tauri.localhost/", "https://tauri.localhost/playlist/abc?x=1#part",
            "http://tauri.localhost:80/", "https://tauri.localhost:443/")) {
            assertTrue(url, AndroidSecurityPolicy.isTrustedAppUrl(url))
        }
        for (url in listOf("https://tauri.localhost.evil.test/", "https://eviltauri.localhost/",
            "https://evil.test/", "https://accounts.google.com/", "http://tauri.localhost:5183/",
            "http://user@tauri.localhost/", "http://localhost:5183/", "http://127.0.0.1:5183/",
            "about:blank", "")) assertFalse(url, AndroidSecurityPolicy.isTrustedAppUrl(url))
    }

    @Test fun developmentOriginIsExplicitAndNeverEnabledForRelease() {
        assertTrue(AndroidSecurityPolicy.isTrustedAppUrl("http://localhost:5183/", true))
        assertTrue(AndroidSecurityPolicy.isTrustedAppUrl("http://127.0.0.1:5183/library", true))
        for (url in listOf("http://localhost:5184/", "http://localhost/", "https://localhost:5183/",
            "http://127.0.0.2:5183/", "http://localhost.evil.test:5183/")) {
            assertFalse(url, AndroidSecurityPolicy.isTrustedAppUrl(url, true))
        }
    }

    @Test fun externalWebLinksRequireHttpsOnly() {
        assertTrue(AndroidSecurityPolicy.isExternalWebUrl("https://www.samsung.com/fr/support/?x=1"))
        assertTrue(AndroidSecurityPolicy.isExternalWebUrl("https://www.youtube.com/watch?v=123"))
        assertFalse(AndroidSecurityPolicy.isExternalWebUrl("http://example.test/"))
        assertFalse(AndroidSecurityPolicy.isExternalWebUrl("https://user:secret@example.test/"))
        assertFalse(AndroidSecurityPolicy.isExternalWebUrl("https:///missing-host"))
    }

    @Test fun androidUpdateDownloadsPinStrictlyToSeaowHostAndPath() {
        assertTrue(AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(
            "https://cdn.seaow.com/updates/android/SeaowMusic_latest_arm64.apk",
            requireApk = true
        ))
        assertTrue(AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(
            "https://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk",
            requireApk = true
        ))
        assertTrue(AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(
            "https://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk?sha=abcd",
            requireApk = true
        ))
        for (bad in listOf(
            "http://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk",
            "https://evil.example/updates/android/SeaowMusic_latest_arm64.apk",
            "https://music.seaow.com.evil.example/updates/android/SeaowMusic_latest_arm64.apk",
            "https://music.seaow.com/updates/release/SeaowMusic-Setup.exe",
            "https://music.seaow.com/updates/android/../secret.apk",
            "https://music.seaow.com/updates/android/%2e%2e/secret.apk",
            "https://user@music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk",
            "https://music.seaow.com:8443/updates/android/SeaowMusic_latest_arm64.apk",
            "https://music.seaow.com/updates/android/SeaowMusic_latest_arm64.apk#frag"
        )) {
            assertFalse(bad, AndroidSecurityPolicy.isPinnedAndroidUpdateUrl(bad, requireApk = true))
        }
    }
}
