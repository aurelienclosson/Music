package com.seaow.music

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class AndroidAuthPolicyTest {
    @Test fun signInAndSwitchUrlsUseDesktopContinueTarget() {
        assertTrue(AndroidAuthPolicy.GOOGLE_LOGIN_URL.contains("app%3Ddesktop"))
        assertTrue(AndroidAuthPolicy.GOOGLE_SWITCH_URL.contains("app%3Ddesktop"))
        assertTrue(AndroidAuthPolicy.YOUTUBE_SSO_URL.contains("passive=true"))
        assertTrue(AndroidAuthPolicy.YOUTUBE_SSO_URL.contains("app%3Ddesktop"))
        assertTrue(AndroidSecurityPolicy.isTrustedAuthUrl(AndroidAuthPolicy.GOOGLE_LOGIN_URL))
        assertTrue(AndroidSecurityPolicy.isTrustedAuthUrl(AndroidAuthPolicy.GOOGLE_SWITCH_URL))
        assertTrue(AndroidSecurityPolicy.isTrustedAuthUrl(AndroidAuthPolicy.YOUTUBE_SSO_URL))
    }

    @Test fun musicHomeAndYoutubeDestinationExcludeSigninAccountAndChannelSwitcher() {
        assertTrue(AndroidAuthPolicy.isMusicHomeUrl("https://music.youtube.com/"))
        assertTrue(AndroidAuthPolicy.isMusicHomeUrl("https://music.youtube.com/library?authuser=1"))
        assertTrue(AndroidAuthPolicy.isYoutubeDestinationUrl("https://www.youtube.com/"))
        assertTrue(AndroidAuthPolicy.isYoutubeDestinationUrl("https://m.youtube.com/watch?v=123"))

        for (excluded in listOf(
            "https://music.youtube.com/signin",
            "https://music.youtube.com/account",
            "https://music.youtube.com/channel_switcher?next=%2F",
            "https://www.youtube.com/signin?action_handle_signin=true",
            "https://www.youtube.com/account",
            "https://www.youtube.com/channel_switcher?next=https%3A%2F%2Fmusic.youtube.com%2F",
            "https://m.youtube.com/channel_switcher",
            "https://evil.test/music.youtube.com/"
        )) {
            assertFalse(excluded, AndroidAuthPolicy.isMusicHomeUrl(excluded))
            assertFalse(excluded, AndroidAuthPolicy.isYoutubeDestinationUrl(excluded))
        }
        assertTrue(AndroidAuthPolicy.isChannelSwitcherUrl("https://www.youtube.com/channel_switcher?next=https%3A%2F%2Fmusic.youtube.com%2F"))
        assertTrue(AndroidAuthPolicy.isChannelSwitcherUrl("https://music.youtube.com/channel_switcher"))
    }

    @Test fun hasAuthTokenEnforcesCookieNameBoundariesAndNonEmptyValues() {
        assertTrue(AndroidAuthPolicy.hasAuthToken("SAPISID=abc/123"))
        assertTrue(AndroidAuthPolicy.hasAuthToken("SID=1; SAPISID=abc/123; HSID=2"))
        assertTrue(AndroidAuthPolicy.hasAuthToken("SID=1; __Secure-3PAPISID=sec_3p; HSID=2"))
        assertTrue(AndroidAuthPolicy.hasAuthToken("SID=1; __Secure-1PAPISID=sec_1p"))

        for (bad in listOf(
            null,
            "",
            "   ",
            "NOT_SAPISID=x",
            "MY_SAPISID=x",
            "FOO__Secure-3PAPISID=x",
            "SAPISID=",
            "SAPISID=; SID=1",
            "SAPISID= ; SID=1",
            "__Secure-3PAPISID=",
            "__Secure-1PAPISID= ; SID=1",
            "__Secure-2PAPISID=x",
            "SID=1; HSID=2"
        )) {
            assertFalse(bad ?: "<null>", AndroidAuthPolicy.hasAuthToken(bad))
        }
    }

    @Test fun identityReadinessRequiresBothLoggedInAndValidAuthToken() {
        assertTrue(AndroidAuthPolicy.isIdentityReady(true, "SID=1; SAPISID=abc/123"))
        assertFalse(AndroidAuthPolicy.isIdentityReady(false, "SID=1; SAPISID=abc/123"))
        assertFalse(AndroidAuthPolicy.isIdentityReady(true, "NOT_SAPISID=abc/123"))
        assertFalse(AndroidAuthPolicy.isIdentityReady(true, "SAPISID=; SID=1"))
        assertFalse(AndroidAuthPolicy.isIdentityReady(false, null))
    }

    @Test fun finalizingVeilHidesOnAccountsConsentAndMyAccountHosts() {
        for (host in listOf(
            "accounts.google.com",
            "accounts.google.fr",
            "accounts.google.co.uk",
            "accounts.youtube.com",
            "consent.youtube.com",
            "consent.google.com",
            "consent.google.de",
            "myaccount.google.com",
            "ACCOUNTS.GOOGLE.COM"
        )) {
            assertTrue(host, AndroidAuthPolicy.shouldHideFinalizingVeil(host))
        }

        for (host in listOf(
            null,
            "",
            "music.youtube.com",
            "www.youtube.com",
            "accounts.google.evil.com",
            "consent.youtube.com.evil.test"
        )) {
            assertFalse(host ?: "<null>", AndroidAuthPolicy.shouldHideFinalizingVeil(host))
        }
    }

    @Test fun localizedAuthDialogCopySelectsFrenchOrEnglishWithSystemFallback() {
        val fr = AndroidAuthPolicy.authDialogCopy("fr")
        assertEquals("✕  Fermer", fr.close)
        assertEquals("Changer de compte", fr.switchTitle)
        assertEquals("Connexion Google", fr.loginTitle)
        assertEquals("Continuer →", fr.continueButton)
        assertTrue(fr.finalizingMessage.contains("Finalisation"))

        val frRegion = AndroidAuthPolicy.authDialogCopy("fr-CA")
        assertEquals(fr, frRegion)

        val en = AndroidAuthPolicy.authDialogCopy("en")
        assertEquals("✕  Close", en.close)
        assertEquals("Switch account", en.switchTitle)
        assertEquals("Google Sign-In", en.loginTitle)
        assertEquals("Continue →", en.continueButton)
        assertTrue(en.finalizingMessage.contains("Finalizing"))

        assertEquals(fr, AndroidAuthPolicy.authDialogCopy(null, Locale.FRENCH))
        assertEquals(en, AndroidAuthPolicy.authDialogCopy("", Locale.US))
    }

    @Test fun sapisidExtractionAndHashMatchYoutubeSpec() {
        assertEquals(
            "primary",
            AndroidAuthPolicy.extractPrimarySapisid("__Secure-3PAPISID=sec; SAPISID=primary")
        )
        assertEquals(
            "sec3",
            AndroidAuthPolicy.extractPrimarySapisid("SID=1; __Secure-3PAPISID=sec3; __Secure-1PAPISID=sec1")
        )
        assertNull(AndroidAuthPolicy.extractPrimarySapisid("NOT_SAPISID=x; SAPISID="))

        // Matches SHA-1("1 abc https://music.youtube.com")
        assertEquals(
            "fdd4a2889de4fd5c886eeae17a803a8c57f01113",
            AndroidAuthPolicy.computeSapisidHash(1, "abc", "https://music.youtube.com")
        )
    }

    @Test fun googleAccountLandingDetectsMyAccountAndManageAccountUrls() {
        assertTrue(AndroidAuthPolicy.isGoogleAccountLandingUrl("https://myaccount.google.com/"))
        assertTrue(AndroidAuthPolicy.isGoogleAccountLandingUrl("https://accounts.google.fr/ManageAccount"))
        assertTrue(AndroidAuthPolicy.isGoogleAccountLandingUrl("https://www.google.com/"))
        assertFalse(AndroidAuthPolicy.isGoogleAccountLandingUrl("https://accounts.google.com/ServiceLogin"))
        assertFalse(AndroidAuthPolicy.isGoogleAccountLandingUrl("https://evil.test/ManageAccount"))
    }
}
