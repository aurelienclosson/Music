package com.seaow.music

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AndroidMediaPolicyTest {
    @Test fun parsesStructuredMediaPayloadWithoutBrittleSubstringMatching() {
        // Spaces around colon and quoted JSON inside title must never fool playing detection.
        val pausedWithSpoofedTitle = """
            {
              "title": "Song \"playing\":true remix",
              "artist": "Artist",
              "album": "Album",
              "cover": "https://lh3.googleusercontent.com/art=w544",
              "duration": 215.5,
              "position": 12.25,
              "playing": false
            }
        """.trimIndent()
        val parsed = AndroidMediaPolicy.parseMediaPayload(pausedWithSpoofedTitle)
        assertNotNull(parsed)
        assertEquals("Song \"playing\":true remix", parsed!!.title)
        assertEquals("Artist", parsed.artist)
        assertEquals("Album", parsed.album)
        assertEquals("https://lh3.googleusercontent.com/art=w544", parsed.cover)
        assertEquals(215.5, parsed.durationSec, 0.001)
        assertEquals(12.25, parsed.positionSec, 0.001)
        assertFalse(parsed.playing)

        val playingWithSpaces = """{"title": "Track", "playing" : true, "cover": null, "duration": -5, "position": 10}"""
        val active = AndroidMediaPolicy.parseMediaPayload(playingWithSpaces)
        assertNotNull(active)
        assertTrue(active!!.playing)
        assertNull(active.cover)
        assertEquals(0.0, active.durationSec, 0.001)
        assertEquals(10.0, active.positionSec, 0.001)

        assertNull(AndroidMediaPolicy.parseMediaPayload(null))
        assertNull(AndroidMediaPolicy.parseMediaPayload(""))
        assertNull(AndroidMediaPolicy.parseMediaPayload("[]"))
        assertNull(AndroidMediaPolicy.parseMediaPayload("{malformed"))
    }

    @Test fun foregroundPromotionAndUpdateDispatchRespectAndroidOPlusRules() {
        val activeTrack = AndroidMediaPolicy.MediaPayload("Song", "A", "B", null, 180.0, 0.0, true)
        val pausedTrack = activeTrack.copy(playing = false)
        val emptyPlaying = activeTrack.copy(title = "")

        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND,
            AndroidMediaPolicy.decideUpdateDispatch(activeTrack, sdkInt = 36)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.BACKGROUND_ONLY,
            AndroidMediaPolicy.decideUpdateDispatch(pausedTrack, sdkInt = 36)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.BACKGROUND_ONLY,
            AndroidMediaPolicy.decideUpdateDispatch(emptyPlaying, sdkInt = 36)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.SKIP,
            AndroidMediaPolicy.decideUpdateDispatch(null, sdkInt = 36)
        )

        assertTrue(AndroidMediaPolicy.shouldPromoteForeground(activeTrack, alreadyInForeground = false))
        assertFalse(AndroidMediaPolicy.shouldPromoteForeground(activeTrack, alreadyInForeground = true))
        assertFalse(AndroidMediaPolicy.shouldPromoteForeground(pausedTrack, alreadyInForeground = false))
        assertTrue(AndroidMediaPolicy.shouldPromoteForeground(pausedTrack, alreadyInForeground = false, startedForeground = true))
    }

    @Test fun setPlaybackActiveUsesForegroundSafeDispatchAndSkipsIdleDeactivation() {
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND,
            AndroidMediaPolicy.decideActiveDispatch(active = true, serviceExpectedRunning = false, sdkInt = 36)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.BACKGROUND_ONLY,
            AndroidMediaPolicy.decideActiveDispatch(active = true, serviceExpectedRunning = false, sdkInt = 24)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.SKIP,
            AndroidMediaPolicy.decideActiveDispatch(active = false, serviceExpectedRunning = false, sdkInt = 36)
        )
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.BACKGROUND_ONLY,
            AndroidMediaPolicy.decideActiveDispatch(active = false, serviceExpectedRunning = true, sdkInt = 36)
        )
    }

    @Test fun transientNonPlayingFramesHoldLocksInGraceInsteadOfReleasingImmediately() {
        assertEquals(3500L, AndroidMediaPolicy.IDLE_LOCK_GRACE_MS)
        assertEquals(
            AndroidMediaPolicy.LockTransition.ACQUIRE,
            AndroidMediaPolicy.decideLockTransition(playing = true, hasTitle = true)
        )
        assertEquals(
            AndroidMediaPolicy.LockTransition.HOLD_IN_GRACE,
            AndroidMediaPolicy.decideLockTransition(playing = false, hasTitle = true)
        )
        assertEquals(
            AndroidMediaPolicy.LockTransition.RELEASE_NOW,
            AndroidMediaPolicy.decideLockTransition(playing = false, hasTitle = false)
        )
        assertEquals(
            AndroidMediaPolicy.LockTransition.RELEASE_NOW,
            AndroidMediaPolicy.decideLockTransition(playing = true, hasTitle = false)
        )
    }

    @Test fun deeplyNestedJsonIsRejectedWithoutStackOverflowAndFailedFgsStopsCleanly() {
        val deepArray = "[".repeat(5000) + "]".repeat(5000)
        assertNull(AndroidMediaPolicy.parseMediaPayload(deepArray))
        val deepObject = "{\"a\":".repeat(5000) + "1" + "}".repeat(5000)
        assertNull(AndroidMediaPolicy.parseMediaPayload(deepObject))

        assertTrue(
            AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(
                startedForeground = true,
                inForeground = false
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(
                startedForeground = true,
                inForeground = true
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldStopAfterFailedForegroundPromotion(
                startedForeground = false,
                inForeground = false
            )
        )
    }

    @Test fun resolvesMediaButtonKeyCodesForPlayPauseToggleHeadsetAndTransport() {
        assertEquals(
            "play",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY, isPlaying = false)
        )
        assertEquals(
            "play",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY, isPlaying = true)
        )
        assertEquals(
            "pause",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PAUSE, isPlaying = true)
        )
        assertEquals(
            "pause",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PAUSE, isPlaying = false)
        )
        assertEquals(
            "play",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY_PAUSE, isPlaying = false)
        )
        assertEquals(
            "pause",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY_PAUSE, isPlaying = true)
        )
        assertEquals(
            "play",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_HEADSETHOOK, isPlaying = false)
        )
        assertEquals(
            "pause",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_HEADSETHOOK, isPlaying = true)
        )
        assertEquals(
            "next",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_NEXT, isPlaying = false)
        )
        assertEquals(
            "previous",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_PREVIOUS, isPlaying = true)
        )
        assertEquals(
            "stop",
            AndroidMediaPolicy.resolveMediaButtonAction(AndroidMediaPolicy.KEYCODE_MEDIA_STOP, isPlaying = true)
        )
        assertNull(AndroidMediaPolicy.resolveMediaButtonAction(0, isPlaying = false))
        assertNull(AndroidMediaPolicy.resolveMediaButtonAction(24, isPlaying = false))
        assertNull(AndroidMediaPolicy.resolveMediaButtonAction(-1, isPlaying = true))
    }

    @Test fun fgsWakeBeforeDispatchAndNotificationPlayPolicyEnforceIdleSafety() {
        assertEquals(200L, AndroidMediaPolicy.PAUSE_REASSERT_DELAY_MS)
        assertTrue(AndroidMediaPolicy.shouldAcceptServiceMediaWake(hasActiveTrack = true))
        assertFalse(AndroidMediaPolicy.shouldAcceptServiceMediaWake(hasActiveTrack = false))

        assertTrue(
            AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
                AndroidMediaPolicy.SERVICE_ACTION_PLAY,
                sdkInt = 36
            )
        )
        assertTrue(
            AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
                AndroidMediaPolicy.SERVICE_ACTION_PLAY,
                sdkInt = 26
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
                AndroidMediaPolicy.SERVICE_ACTION_PLAY,
                sdkInt = 24
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
                "com.seaow.music.action.PAUSE",
                sdkInt = 36
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldUseForegroundServiceForNotificationAction(
                "com.seaow.music.action.NEXT",
                sdkInt = 36
            )
        )

        assertTrue(AndroidMediaPolicy.isWakeMediaAction("play"))
        assertTrue(AndroidMediaPolicy.isWakeMediaAction("toggle"))
        assertTrue(AndroidMediaPolicy.isWakeMediaAction("next"))
        assertTrue(AndroidMediaPolicy.isWakeMediaAction("previous"))
        assertFalse(AndroidMediaPolicy.isWakeMediaAction("pause"))
        assertFalse(AndroidMediaPolicy.isWakeMediaAction("stop"))
        assertFalse(AndroidMediaPolicy.isWakeMediaAction(null))

        assertTrue(AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch("play", hasKnownActiveSession = true))
        assertTrue(AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch("next", hasKnownActiveSession = true))
        assertFalse(AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch("play", hasKnownActiveSession = false))
        assertFalse(AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch("pause", hasKnownActiveSession = true))
        assertFalse(AndroidMediaPolicy.shouldMarkPlaybackActiveOnDispatch("stop", hasKnownActiveSession = true))
    }

    @Test fun pendingMediaActionRespectsTenSecondExpiryTtl() {
        assertEquals(10_000L, AndroidMediaPolicy.PENDING_MEDIA_ACTION_TTL_MS)
        val enqueuedAt = 50_000L
        assertTrue(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt))
        assertTrue(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt + 5_000L))
        assertTrue(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt + 10_000L))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt + 10_001L))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt + 60_000L))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", enqueuedAt, enqueuedAt - 1L))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction("play", -1L, 0L))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction("", enqueuedAt, enqueuedAt))
        assertFalse(AndroidMediaPolicy.shouldDispatchPendingMediaAction(null, enqueuedAt, enqueuedAt))
    }

    @Test fun promotesFallbackBeforeIdleStopWhenStartedForegroundAndCleansUpInvalidMediaButtons() {
        // Issue 1: startForegroundService() race right as currentPayload is cleared must promote fallback before stopSelf().
        assertTrue(
            AndroidMediaPolicy.shouldPromoteFallbackBeforeIdleStop(
                startedForeground = true,
                inForeground = false
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldPromoteFallbackBeforeIdleStop(
                startedForeground = false,
                inForeground = false
            )
        )
        assertFalse(
            AndroidMediaPolicy.shouldPromoteFallbackBeforeIdleStop(
                startedForeground = true,
                inForeground = true
            )
        )

        // Issue 2: Invalid ACTION_MEDIA_BUTTON after fallback promotion must either tear down fallback FGS or republish active notification.
        assertEquals(
            AndroidMediaPolicy.InvalidMediaButtonAction.STOP_AND_REMOVE_FOREGROUND,
            AndroidMediaPolicy.decideInvalidMediaButtonCleanup(wasInForeground = false, hasActivePayload = true)
        )
        assertEquals(
            AndroidMediaPolicy.InvalidMediaButtonAction.STOP_AND_REMOVE_FOREGROUND,
            AndroidMediaPolicy.decideInvalidMediaButtonCleanup(wasInForeground = false, hasActivePayload = false)
        )
        assertEquals(
            AndroidMediaPolicy.InvalidMediaButtonAction.REPUBLISH_SESSION_NOTIFICATION,
            AndroidMediaPolicy.decideInvalidMediaButtonCleanup(wasInForeground = true, hasActivePayload = true)
        )
        assertEquals(
            AndroidMediaPolicy.InvalidMediaButtonAction.KEEP_AS_IS,
            AndroidMediaPolicy.decideInvalidMediaButtonCleanup(wasInForeground = true, hasActivePayload = false)
        )
    }

    @Test fun bufferingTrackTransitionsKeepForegroundAndLocksAcquired() {
        val bufferingJson = """{"title":"Next Song","artist":"Artist","playing":false,"buffering":true}"""
        val parsed = AndroidMediaPolicy.parseMediaPayload(bufferingJson)
        assertNotNull(parsed)
        assertTrue(parsed!!.buffering)
        assertFalse(parsed.playing)
        assertEquals(
            AndroidMediaPolicy.ServiceDispatchMode.FOREGROUND,
            AndroidMediaPolicy.decideUpdateDispatch(parsed, sdkInt = 36)
        )
        assertTrue(AndroidMediaPolicy.shouldPromoteForeground(parsed, alreadyInForeground = false))
        assertEquals(
            AndroidMediaPolicy.LockTransition.ACQUIRE,
            AndroidMediaPolicy.decideLockTransition(playing = false, hasTitle = true, buffering = true)
        )
    }

    @Test fun postCallVolumeRestoreAndPersistedSessionFreshnessAndMediaBrowserAllowlist() {
        assertTrue(AndroidMediaPolicy.shouldRestoreStreamVolumeAfterCall(wasInCall = true, preCallVolume = 10, currentVolume = 0))
        assertFalse(AndroidMediaPolicy.shouldRestoreStreamVolumeAfterCall(wasInCall = true, preCallVolume = 10, currentVolume = 6))
        assertFalse(AndroidMediaPolicy.shouldRestoreStreamVolumeAfterCall(wasInCall = false, preCallVolume = 10, currentVolume = 0))
        assertFalse(AndroidMediaPolicy.shouldRestoreStreamVolumeAfterCall(wasInCall = true, preCallVolume = 0, currentVolume = 0))

        assertTrue(AndroidMediaPolicy.wasRecentlyPlayingForCall(playbackActive = true, lastActiveAtMs = 0L, nowMs = 10_000L))
        assertTrue(AndroidMediaPolicy.wasRecentlyPlayingForCall(playbackActive = false, lastActiveAtMs = 9_500L, nowMs = 10_000L))
        assertFalse(AndroidMediaPolicy.wasRecentlyPlayingForCall(playbackActive = false, lastActiveAtMs = 5_000L, nowMs = 10_000L))
        assertFalse(AndroidMediaPolicy.wasRecentlyPlayingForCall(playbackActive = false, lastActiveAtMs = 0L, nowMs = 10_000L))

        val now = 1_000_000_000L
        assertTrue(AndroidMediaPolicy.isPersistedSessionFresh(now - 3_600_000L, now))
        assertFalse(AndroidMediaPolicy.isPersistedSessionFresh(now - AndroidMediaPolicy.PERSISTED_SESSION_TTL_MS - 1L, now))
        assertFalse(AndroidMediaPolicy.isPersistedSessionFresh(0L, now))

        assertTrue(AndroidMediaPolicy.isAllowedMediaBrowserClient("com.google.android.projection.gearhead", 10200, 10500))
        assertTrue(AndroidMediaPolicy.isAllowedMediaBrowserClient("com.android.bluetooth", 1002, 10500))
        assertTrue(AndroidMediaPolicy.isAllowedMediaBrowserClient("com.seaow.music", 10500, 10500))
        assertTrue(AndroidMediaPolicy.isAllowedMediaBrowserClient("unknown.system", 1000, 10500))
        assertFalse(AndroidMediaPolicy.isAllowedMediaBrowserClient("com.evil.spyware", 10999, 10500))
        assertFalse(AndroidMediaPolicy.isAllowedMediaBrowserClient("", 10999, 10500))

        val catalog = AndroidMediaPolicy.parseMediaCatalog(
            """{"liked":[{"mediaId":"track:abc","title":"Song A","subtitle":"Artist A"}],"playlists":[{"mediaId":"playlist:PL1","title":"Roadtrip","subtitle":"12 titres"}]}"""
        )
        assertEquals(1, catalog.liked.size)
        assertEquals("track:abc", catalog.liked[0].mediaId)
        assertEquals(1, catalog.playlists.size)
        assertEquals("playlist:PL1", catalog.playlists[0].mediaId)
    }
}
