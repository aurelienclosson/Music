package com.seaow.music.bridge

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.File
import java.nio.file.Files

/**
 * JVM & UniFFI JNA unit tests verifying 100% of all 39 `ffi*` functions on [SeaowCoreBridge]
 * (`uniffi.seaowcore` contract v29) across Audio DSP, InnerTube Catalog JSON parsers, `.seao` v2
 * 64 KiB ChaCha20-Poly1305 AEAD cryptography, `Seaow/Music` paths, Connect, and Last.fm signing.
 *
 * When executed under Gradle (`testDirectDebugUnitTest`), `SeaowCoreFfi` loads `seaowcore` +
 * generated `uniffi.seaowcore.SeaowcoreKt` (`isNativeUniffiLoaded == true`) so all 39 methods run
 * end-to-end through JNA into Rust; under standalone `kotlinc` (`run_native_tests.{ps1,sh}`), the
 * exact same assertions verify `SeaowCoreJvmFallback`.
 */
class SeaowCoreBridgeTest {

    @Test
    fun nativeUniffiBindingLoadsWhenGeneratedFacadeAndCdylibArePresent() {
        val hasGeneratedFacade = runCatching { Class.forName("uniffi.seaowcore.SeaowcoreKt") }.isSuccess
        val hasJna = runCatching { Class.forName("com.sun.jna.Native") }.isSuccess
        val jnaPath = System.getProperty("jna.library.path").orEmpty()
        if (hasGeneratedFacade && hasJna && jnaPath.isNotBlank()) {
            assertTrue(
                "SeaowCoreBridge must activate UniffiJnaBindings (contract v29) when seaowcore + SeaowcoreKt are present",
                SeaowCoreBridge.isNativeUniffiLoaded
            )
        }
        assertTrue(SeaowCoreBridge.ffiCoreVersion().isNotBlank())
    }

    @Test
    fun eqBandsPresetsLoudnessAndEqualPowerCrossfadeMatchSeaowCore() {
        assertEquals(
            listOf(31u, 62u, 125u, 250u, 500u, 1000u, 2000u, 4000u, 8000u, 16000u),
            SeaowCoreBridge.ffiEqBandFrequencies()
        )
        assertEquals(12.0, SeaowCoreBridge.ffiEqMaxGainDb(), 0.0001)
        val presets = SeaowCoreBridge.ffiEqPresets()
        assertEquals(4, presets.size)
        assertEquals(presets[1].gainsDb, SeaowCoreBridge.ffiEqPresetGains(FfiEqPresetId.BASS))

        val clamped = SeaowCoreBridge.ffiClampEqBands(listOf(18.5, -20.0, Double.NaN, 3.25))
        assertEquals(10, clamped.size)
        assertEquals(12.0, clamped[0].gainDb, 0.0001)
        assertEquals(1200, clamped[0].millibels)
        assertEquals(-12.0, clamped[1].gainDb, 0.0001)
        assertEquals(-1200, clamped[1].millibels)
        assertEquals(0.0, clamped[2].gainDb, 0.0001)
        assertEquals(325, clamped[3].millibels)

        val sanitized = SeaowCoreBridge.ffiSanitizeAudioSettings(
            FfiAudioSettings(
                bandsDb = List(10) { 42.0 },
                crossfade = true,
                crossfadeSeconds = 99u,
                quality = FfiStreamQuality.NORMAL,
                normalize = true
            )
        )
        assertEquals(List(10) { 12.0 }, sanitized.bandsDb)
        assertEquals(12u, sanitized.crossfadeSeconds)

        val boostBands = MutableList(10) { 0.0 }.apply {
            this[0] = 4.0
            this[9] = -3.5
        }
        val chain = SeaowCoreBridge.ffiAudioFilterChain(
            FfiAudioSettings(
                bandsDb = boostBands,
                crossfade = true,
                crossfadeSeconds = 5u,
                quality = FfiStreamQuality.HIGH,
                normalize = true
            )
        )
        assertEquals(
            "lavfi=[equalizer=f=31:t=o:w=1:g=4.0,equalizer=f=16000:t=o:w=1:g=-3.5,alimiter=limit=0.95:level=0,loudnorm=I=-14:TP=-1.5:LRA=11:linear=true]",
            chain
        )

        assertEquals(80_000uL, SeaowCoreBridge.ffiStreamBitrateCeiling(FfiStreamQuality.LOW))
        assertEquals(160_000uL, SeaowCoreBridge.ffiStreamBitrateCeiling(FfiStreamQuality.NORMAL))
        assertNull(SeaowCoreBridge.ffiStreamBitrateCeiling(FfiStreamQuality.HIGH))

        val loudness = SeaowCoreBridge.ffiCalculateLoudnessGain(
            integratedLufs = -18.0,
            truePeakDb = -1.0,
            bandsDb = boostBands,
            normalize = true
        )
        assertEquals(-14.0, loudness.targetLufs, 0.0001)
        assertEquals(-1.5, loudness.truePeakCeilingDb, 0.0001)
        assertTrue(loudness.limiterActive)

        val midPoint = SeaowCoreBridge.ffiEqualPowerCrossfade(elapsedSeconds = 3.0, durationSeconds = 6u)
        assertEquals(midPoint.fadeOutGain, midPoint.fadeInGain, 1e-9)

        val curve = SeaowCoreBridge.ffiEqualPowerCrossfadeCurve(durationSeconds = 6u, steps = 7u)
        assertEquals(7, curve.size)
        for (pt in curve) {
            val power = pt.fadeOutGain * pt.fadeOutGain + pt.fadeInGain * pt.fadeInGain
            assertEquals(1.0, power, 1e-9)
        }
    }

    @Test
    fun catalogJsonParsersExtractInnerTubeHomeExploreAlbumPlaylistArtistSearchSuggestionsAndLyrics() {
        val browseFixture = """
            {
              "contents": {
                "twoColumnBrowseResultsRenderer": {
                  "tabs": [{
                    "tabRenderer": {
                      "content": {
                        "sectionListRenderer": {
                          "contents": [
                            {
                              "musicResponsiveHeaderRenderer": {
                                "title": { "runs": [{ "text": "Discovery" }] },
                                "subtitle": { "runs": [{ "text": "Album • 2001" }] },
                                "straplineTextOne": {
                                  "runs": [{
                                    "text": "Daft Punk",
                                    "navigationEndpoint": {
                                      "browseEndpoint": {
                                        "browseId": "UC_daft",
                                        "browseEndpointContextSupportedConfigs": {
                                          "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" }
                                        }
                                      }
                                    }
                                  }]
                                },
                                "secondSubtitle": { "runs": [{ "text": "14 songs" }] }
                              }
                            },
                            {
                              "musicShelfRenderer": {
                                "contents": [{
                                  "musicResponsiveListItemRenderer": {
                                    "flexColumns": [
                                      {
                                        "musicResponsiveListItemFlexColumnRenderer": {
                                          "text": {
                                            "runs": [{
                                              "text": "One More Time",
                                              "navigationEndpoint": { "watchEndpoint": { "videoId": "FGBhQbmPwH8" } }
                                            }]
                                          }
                                        }
                                      },
                                      {
                                        "musicResponsiveListItemFlexColumnRenderer": {
                                          "text": { "runs": [{ "text": "5:20" }] }
                                        }
                                      }
                                    ]
                                  }
                                }]
                              }
                            },
                            {
                              "musicCarouselShelfRenderer": {
                                "header": {
                                  "musicCarouselShelfBasicHeaderRenderer": {
                                    "title": { "runs": [{ "text": "Quick picks" }] }
                                  }
                                },
                                "contents": [{
                                  "musicTwoRowItemRenderer": {
                                    "title": { "runs": [{ "text": "Homework" }] },
                                    "subtitle": { "runs": [{ "text": "1997" }] },
                                    "navigationEndpoint": {
                                      "browseEndpoint": {
                                        "browseId": "MPREb_homework",
                                        "browseEndpointContextSupportedConfigs": {
                                          "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" }
                                        }
                                      }
                                    }
                                  }
                                }]
                              }
                            }
                          ]
                        }
                      }
                    }
                  }]
                }
              }
            }
        """.trimIndent()

        val homeShelves = SeaowCoreBridge.ffiParseHomeJson(browseFixture)
        assertEquals(2, homeShelves.size)
        assertEquals("FGBhQbmPwH8", homeShelves[0].items[0].id)
        assertEquals(FfiItemKind.TRACK, homeShelves[0].items[0].kind)
        assertEquals("Quick picks", homeShelves[1].title)
        assertEquals(FfiItemKind.ALBUM, homeShelves[1].items[0].kind)

        val album = SeaowCoreBridge.ffiParseAlbumJson(browseFixture)
        assertEquals("Discovery", album.header?.title)
        assertEquals("Daft Punk", album.header?.artist)
        assertEquals(1, album.tracks.size)
        assertEquals(320u, album.tracks[0].durationSeconds)

        assertEquals(1, SeaowCoreBridge.ffiParsePlaylistJson(browseFixture).tracks.size)
        assertEquals(1, SeaowCoreBridge.ffiParseArtistJson(browseFixture).shelves.size)
        assertEquals("Quick picks", SeaowCoreBridge.ffiParseExploreJson(browseFixture).shelves[0].title)

        val searchJson = """
            {
              "contents": {
                "musicResponsiveListItemRenderer": {
                  "flexColumns": [
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": {
                          "runs": [{
                            "text": "Digital Love",
                            "navigationEndpoint": { "watchEndpoint": { "videoId": "4whD6uAryMs" } }
                          }]
                        }
                      }
                    },
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": { "runs": [{ "text": "4:58" }] }
                      }
                    }
                  ]
                }
              }
            }
        """.trimIndent()
        val search = SeaowCoreBridge.ffiParseSearchJson(searchJson)
        assertEquals(1, search.items.size)
        assertEquals("4whD6uAryMs", search.items[0].id)
        assertFalse(search.items[0].hasVideoClip)

        val omvSearchJson = """
            {
              "contents": {
                "musicResponsiveListItemRenderer": {
                  "flexColumns": [
                    {
                      "musicResponsiveListItemFlexColumnRenderer": {
                        "text": {
                          "runs": [{
                            "text": "One More Time (Official Video)",
                            "navigationEndpoint": {
                              "watchEndpoint": {
                                "videoId": "FGBhQbmPwH8",
                                "watchEndpointMusicSupportedConfigs": {
                                  "watchEndpointMusicConfig": { "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" }
                                }
                              }
                            }
                          }]
                        }
                      }
                    }
                  ]
                }
              }
            }
        """.trimIndent()
        val omvSearch = SeaowCoreBridge.ffiParseSearchJson(omvSearchJson)
        assertEquals(1, omvSearch.items.size)
        assertTrue(omvSearch.items[0].hasVideoClip)

        val suggestionsJson = """
            {
              "contents": [
                { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "daft punk" }] } } },
                { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "daft punk discovery" }] } } }
              ]
            }
        """.trimIndent()
        assertEquals(listOf("daft punk", "daft punk discovery"), SeaowCoreBridge.ffiParseSuggestionsJson(suggestionsJson))

        val lyricsJson = """
            {
              "timedLyricsData": [
                { "lyricLine": "One more time", "cueRange": { "startTimeMilliseconds": "12500" } },
                { "lyricLine": "Celebrate", "cueRange": { "startTimeMilliseconds": "16200" } }
              ],
              "sourceMessage": "Source: LyricFind"
            }
        """.trimIndent()
        val lyrics = SeaowCoreBridge.ffiParseLyricsJson(lyricsJson)
        assertTrue(lyrics.synced)
        assertEquals("Source: LyricFind", lyrics.source)
        assertEquals(12_500uL, lyrics.lines[0].startMs)

        try {
            SeaowCoreBridge.ffiParsePlaylistJson("{broken_json")
            fail("Expected FfiException.InvalidJson")
        } catch (expected: FfiException.InvalidJson) {
            assertTrue(expected.reason.isNotBlank())
        }
    }

    @Test
    fun seaoV2AeadEncryptsAuthenticatesAndDecryptsCrossChunkRanges() {
        val tempDir = Files.createTempDirectory("seaow-bridge-seao-test").toFile()
        try {
            val masterKey = SeaowCoreBridge.ffiDeriveAccountMasterKey(
                accountId = "acct_seaow_01",
                deviceSecret = ByteArray(24) { (it + 7).toByte() }
            )
            assertEquals(32, masterKey.size)
            val derived = SeaowCoreBridge.ffiDeriveSeaoKey(masterKey, ByteArray(32) { 0x11.toByte() })
            assertEquals(32, derived.fileKey.size)
            assertEquals(32, derived.headerKey.size)
            assertEquals(4, derived.noncePrefix.size)

            val wrongKey = ByteArray(32) { 0x66.toByte() }
            val plain = ByteArray(153_600) { idx -> ((idx * 73 + 19) % 251).toByte() }
            val containerFile = File(tempDir, "track_01.seao")

            val info = SeaowCoreBridge.ffiEncryptSeaoV2(
                path = containerFile.absolutePath,
                accountKey = masterKey,
                plaintext = plain,
                mimeType = "audio/webm; codecs=opus"
            )
            assertEquals(153_600uL, info.payloadLen)
            assertEquals(65_536u, info.chunkSize)
            assertEquals("audio/webm", info.mimeType)
            assertEquals((80 + 153_600 + 3 * 16).toULong(), info.containerLen)

            for ((start, end) in listOf(0 to 0, 7 to 63, 1023 to 4096, 65_535 to 131_072, 150_000 to 153_599)) {
                val slice = SeaowCoreBridge.ffiDecryptSeaoV2Range(
                    path = containerFile.absolutePath,
                    accountKey = masterKey,
                    start = start.toULong(),
                    end = end.toULong()
                )
                assertArrayEquals(plain.copyOfRange(start, end + 1), slice.bytes)
                assertEquals("audio/webm", slice.mimeType)
            }

            try {
                SeaowCoreBridge.ffiInspectSeaoV2(containerFile.absolutePath, wrongKey)
                fail("Expected FfiException.Crypto for wrong account key")
            } catch (expected: FfiException.Crypto) {
                assertEquals("account_mismatch", expected.reason)
            }

            val tamperedFile = File(tempDir, "tampered.seao")
            val tamperedBytes = containerFile.readBytes()
            tamperedBytes[80 + 400] = (tamperedBytes[80 + 400].toInt() xor 0x01).toByte()
            tamperedFile.writeBytes(tamperedBytes)
            try {
                SeaowCoreBridge.ffiDecryptSeaoV2Range(tamperedFile.absolutePath, masterKey, 0uL, 1024uL)
                fail("Expected chunk_authentication_failed on tampered ciphertext")
            } catch (expected: FfiException.Crypto) {
                assertEquals("chunk_authentication_failed", expected.reason)
            }
        } finally {
            tempDir.deleteRecursively()
        }
    }

    @Test
    fun httpByteRangesMediaAllowlistsPathsConnectSnapshotsCommandsAndLastfmSigningEnforceInvariants() {
        val full = SeaowCoreBridge.ffiParseHttpByteRange(null, 1000uL)
        assertFalse(full.isPartial)
        assertEquals(0uL, full.start)
        assertEquals(999uL, full.end)

        val partial = SeaowCoreBridge.ffiParseHttpByteRange("bytes=65536-131071", 200_000uL)
        assertTrue(partial.isPartial)
        assertEquals(65_536uL, partial.start)
        assertEquals(131_071uL, partial.end)
        assertEquals(65_536uL, partial.length)

        assertTrue(SeaowCoreBridge.ffiIsAllowedMediaUrl("https://rr2---sn-abc.googlevideo.com/videoplayback", FfiMediaUrlKind.STREAM))
        assertFalse(SeaowCoreBridge.ffiIsAllowedMediaUrl("http://rr2---sn-abc.googlevideo.com/videoplayback", FfiMediaUrlKind.STREAM))
        assertFalse(SeaowCoreBridge.ffiIsAllowedMediaUrl("https://127.0.0.1/admin", FfiMediaUrlKind.ANY_MEDIA))

        val coverNorm = SeaowCoreBridge.ffiNormalizeCoverUrl("https://lh3.googleusercontent.com/art123=w120-h120-l90-rj")
        assertEquals("https://lh3.googleusercontent.com/art123=w544-h544-l90-rj", coverNorm.fetchUrl)
        assertEquals(24, coverNorm.hash.length)

        val paths = SeaowCoreBridge.ffiResolveAndroidStoragePaths(
            filesDir = "/data/user/0/com.seaow.music/files",
            cacheDir = "/data/user/0/com.seaow.music/cache",
            externalFilesDir = "/storage/emulated/0/Android/data/com.seaow.music/files"
        )
        assertTrue(paths.offlineDir.replace('\\', '/').endsWith("/Seaow/Music/offline"))
        assertTrue(paths.uiBundlesDir.replace('\\', '/').endsWith("/Seaow/Music/ui-bundles"))
        assertEquals("Music PTB", SeaowCoreBridge.ffiResolveChannelFolder("com.seaow.music.ptb"))
        assertTrue(
            SeaowCoreBridge.ffiResolveSeaowSubpath("/data/files", "com.seaow.music", "offline")
                .replace('\\', '/')
                .endsWith("/Seaow/Music/offline")
        )

        try {
            SeaowCoreBridge.ffiResolveSeaowSubpath("/data/files", "com.seaow.music", "../secret")
            fail("Expected traversal subpath rejection")
        } catch (_: FfiException.InvalidArgument) {
            // expected
        }

        assertEquals("A7B9K2", SeaowCoreBridge.ffiExtractConnectPairCode("seaow://connect/pair?code=a7b9k2"))

        val snap = FfiConnectPlaybackSnapshot(
            trackId = "tr_01",
            title = "Veridis Quo",
            artist = "Daft Punk",
            album = "Discovery",
            cover = "https://lh3.googleusercontent.com/cover=w544",
            playing = true,
            positionSeconds = 18.5,
            durationSeconds = 345.0,
            volumePercent = 80u,
            shuffleMode = "off",
            repeatMode = "all",
            outputName = "Sony WH-1000XM5",
            queue = listOf(FfiConnectTrack(id = "tr_01", title = "Veridis Quo", artist = "Daft Punk", durationSeconds = 345u, hue = 348u)),
            queueIndex = 0u,
            priorityCount = 0u,
            updatedAtMs = 1_700_000_000_000uL
        )
        val snapJson = SeaowCoreBridge.ffiSerializeConnectSnapshotJson(snap)
        val roundTripSnap = SeaowCoreBridge.ffiParseConnectSnapshotJson(snapJson)
        assertEquals("tr_01", roundTripSnap.trackId)
        assertEquals("Sony WH-1000XM5", roundTripSnap.outputName)
        assertEquals(1, roundTripSnap.queue.size)

        val cmdJson = SeaowCoreBridge.ffiSerializeConnectCommandJson(
            FfiConnectCommandEnvelope(targetDeviceId = "pc_win", command = "seek", seekSeconds = 42.5)
        )
        val parsedCmd = SeaowCoreBridge.ffiParseConnectCommandJson(cmdJson)
        assertEquals("pc_win", parsedCmd.targetDeviceId)
        assertEquals("seek", parsedCmd.command)
        assertEquals(42.5, parsedCmd.seekSeconds ?: 0.0, 0.001)

        val lfmParams = mapOf(
            "method" to "track.scrobble",
            "artist" to "Daft Punk",
            "track" to "Veridis Quo",
            "timestamp" to "1700000000"
        )
        SeaowCoreBridge.ffiLastfmValidateParams(lfmParams)
        val directSig = SeaowCoreBridge.ffiLastfmSignParams(lfmParams, "test_shared_secret")
        assertEquals(32, directSig.length)
        val signedForm = SeaowCoreBridge.ffiLastfmBuildSignedForm(lfmParams, "test_shared_secret")
        assertEquals("json", signedForm["format"])
        assertEquals(directSig, signedForm["api_sig"])

        try {
            SeaowCoreBridge.ffiLastfmValidateParams(mapOf("method" to "user.deleteAccount"))
            fail("Expected Last.fm allowlist rejection")
        } catch (_: FfiException.InvalidArgument) {
            // expected
        }
    }
}
