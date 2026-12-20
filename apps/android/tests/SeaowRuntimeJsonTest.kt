package com.seaow.music.bridge

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Pure-JVM unit tests verifying [SeaowRuntimeJson] canonical serde JSON codecs matching
 * `core/src/{catalog,offline,taste,connect}/` schemas.
 */
class SeaowRuntimeJsonTest {

    @Test
    fun parsesCanonicalPageEntriesPlaylistChoicesAndOfflineSnapshot() {
        val pageJson = """
            {
              "header": {
                "title": "Discovery",
                "subtitle": "Album • 2001",
                "artist": "Daft Punk",
                "artistId": "UC_daft",
                "audioPlaylistId": "OLAK5uy_123",
                "inLibrary": true
              },
              "tracks": [
                {
                  "kind": "track",
                  "id": "v_one",
                  "title": "One More Time",
                  "artist": "Daft Punk",
                  "artistId": "UC_daft",
                  "album": "Discovery",
                  "albumId": "MPREb_disc",
                  "duration": 320,
                  "cover": "https://lh3.googleusercontent.com/cover1"
                }
              ],
              "continuation": "tok_next_1"
            }
        """.trimIndent()

        val page = SeaowRuntimeJson.parsePageJson(pageJson)
        assertEquals("Discovery", page.header?.title)
        assertEquals("OLAK5uy_123", page.header?.audioPlaylistId)
        assertEquals(true, page.header?.inLibrary)
        assertEquals(1, page.tracks.size)
        assertEquals("v_one", page.tracks[0].id)
        assertEquals(320u, page.tracks[0].durationSeconds)
        assertEquals("tok_next_1", page.continuation)

        assertFalse(page.tracks[0].hasVideoClip)

        val clipTrack = page.tracks[0].copy(hasVideoClip = true)
        val serialized = SeaowRuntimeJson.serializeEntryJson(clipTrack)
        assertTrue(serialized.contains("\"hasVideoClip\":true"))
        val reparsed = SeaowRuntimeJson.parseEntriesJson("[$serialized]")
        assertEquals(1, reparsed.size)
        assertEquals("One More Time", reparsed[0].title)
        assertEquals("MPREb_disc", reparsed[0].albumId)
        assertTrue(reparsed[0].hasVideoClip)

        val choices = SeaowRuntimeJson.parsePlaylistChoicesJson(
            """[{"id":"PL_1","title":"Night Drive","contains":true},{"id":"PL_2","title":"Focus","contains":false}]"""
        )
        assertEquals(2, choices.size)
        assertTrue(choices[0].contains)
        assertFalse(choices[1].contains)

        val offlineJson = """
            {
              "generation": 2,
              "revision": 9,
              "tracks": [
                {
                  "entry": { "kind": "track", "id": "v_one", "title": "One More Time", "artist": "Daft Punk", "duration": 320 },
                  "sizeBytes": 5242880,
                  "downloadedAt": 1730000000,
                  "hasLyrics": true,
                  "coverHash": "abcdef123456"
                }
              ],
              "collections": [
                {
                  "id": "MPREb_disc",
                  "kind": "album",
                  "title": "Discovery",
                  "subtitle": "2001",
                  "artist": "Daft Punk",
                  "description": "",
                  "trackIds": ["v_one"],
                  "downloadedCount": 1,
                  "totalCount": 1,
                  "downloadedAt": 1730000000,
                  "sourceComplete": true
                }
              ],
              "queue": [],
              "progress": { "v_two": 64 },
              "totalBytes": 5242880
            }
        """.trimIndent()
        val offline = SeaowRuntimeJson.parseOfflineSnapshotJson(offlineJson)
        assertEquals(2L, offline.generation)
        assertEquals(5242880L, offline.totalBytes)
        assertTrue("v_one" in offline.downloadedTrackIds)
        assertTrue("MPREb_disc" in offline.downloadedCollectionIds)
        assertEquals(64, offline.progress["v_two"])
    }

    @Test
    fun serializesTasteSignalsAndParsesConnectAndTogetherWireEvents() {
        val candidate = RuntimeTasteCandidate(
            id = "tr_99",
            title = "Aerodynamic",
            artist = "Daft Punk",
            album = "Discovery",
            durationSecs = 212,
            coverUrl = "https://lh3.googleusercontent.com/aero",
            hasVideoClip = true
        )
        val signalJson = SeaowRuntimeJson.serializeTasteSignalJson(
            kind = RuntimeTasteSignalKind.FAST_SKIP,
            track = candidate,
            hourOfDay = 22,
            listenedSecs = 5
        )
        assertTrue(signalJson.contains("\"kind\":\"fastSkip\""))
        assertFalse(signalJson.contains("carOrBluetooth"))
        assertFalse(signalJson.contains("carMode"))
        assertTrue(signalJson.contains("\"listenedSecs\":5"))

        val listJson = SeaowRuntimeJson.serializeTasteCandidatesJson(listOf(candidate))
        val parsedList = SeaowRuntimeJson.parseTasteCandidatesJson(listJson)
        assertEquals(1, parsedList.size)
        assertEquals("tr_99", parsedList[0].id)
        assertEquals(212, parsedList[0].durationSecs)
        assertTrue(parsedList[0].hasVideoClip)

        val lfmStatus = SeaowRuntimeJson.parseLastFmStatusJson(
            """{"connected":true,"username":"AurelMusic","configured":true,"pendingScrobbles":2}"""
        )
        assertTrue(lfmStatus.connected)
        assertEquals("AurelMusic", lfmStatus.username)
        assertTrue(lfmStatus.configured)
        assertEquals(2, lfmStatus.pendingScrobbles)

        val connectEvent = SeaowRuntimeJson.parseConnectWsEventJson(
            """{"event":"frame","frame":{"type":"devices_updated","activeDeviceId":"pc_1","devices":[{"deviceId":"pc_1","deviceName":"Desktop","platform":"windows","online":true,"playback":{"outputName":"DAC","playing":true}}]}}"""
        )
        assertTrue(connectEvent is RuntimeConnectWsEvent.DevicesUpdated)
        val updated = connectEvent as RuntimeConnectWsEvent.DevicesUpdated
        assertEquals("pc_1", updated.activeDeviceId)
        assertEquals("DAC", updated.devices.first().outputName)

        val togetherEvent = SeaowRuntimeJson.parseTogetherWsEventJson(
            """{"event":"message","message":{"from":"host_1","seq":3,"t":"transport","playing":true,"position":42.5}}"""
        )
        assertNotNull(togetherEvent)
        val msg = togetherEvent as RuntimeTogetherWsEvent.Message
        assertEquals("transport", msg.type)
        assertEquals(true, msg.playing)
        assertEquals(42.5, msg.position ?: 0.0, 0.001)

        val togetherTrackPayload = SeaowRuntimeJson.serializeTogetherTrackJson(
            track = FfiTrack(id = "FGBhQbmPwH8", title = "One More Time", artist = "Daft Punk", durationSeconds = 320u, hasVideoClip = true),
            playing = true,
            position = 10.5
        )
        val trackEvent = SeaowRuntimeJson.parseTogetherWsEventJson(
            """{"event":"message","message":{"from":"host_1","seq":4,"t":"track","track":{"id":"FGBhQbmPwH8","title":"One More Time","artist":"Daft Punk","duration":320,"hasVideoClip":true},"playing":true,"position":10.5}}"""
        ) as RuntimeTogetherWsEvent.Message
        assertTrue(togetherTrackPayload.contains("\"t\":\"track\""))
        assertEquals("track", trackEvent.type)
        assertEquals("FGBhQbmPwH8", trackEvent.trackId)
        assertEquals(true, trackEvent.currentTrack?.hasVideoClip)
    }
}
