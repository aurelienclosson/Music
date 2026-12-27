package com.seaow.music.media

import com.seaow.music.AndroidMediaPolicy
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.SeaowCoreBridge
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files

/**
 * JVM unit tests verifying [SeaowNativePlayerController], 100% hardware volume invariants,
 * `SORTIE AUDIO` Bluetooth-first ordering vs `AUTRES APPAREILS` Spotify-Connect transfer,
 * 10-band EQ synchronization, hardware media button integration, and 64 KiB `.seao` v2 streaming.
 */
class SeaowNativePlayerStateTest {

    private fun sampleQueue(): List<NativePlayerTrack> = listOf(
        NativePlayerTrack(id = "tr_1", title = "Veridis Quo", artist = "Daft Punk", durationSeconds = 345),
        NativePlayerTrack(id = "tr_2", title = "Midnight City", artist = "M83", durationSeconds = 243),
        NativePlayerTrack(id = "tr_3", title = "Nightcall", artist = "Kavinsky", durationSeconds = 258)
    )

    @Test
    fun playerEnforcesUnityVolumeAndOrdersBluetoothAheadOfSpeakerInSortieAudio() {
        val controller = SeaowNativePlayerController()
        assertEquals(1.0f, SeaowPlayerSnapshot.UNITY_PLAYER_VOLUME, 0.0f)
        assertEquals(1.0f, controller.snapshot.playerVolumeMultiplier, 0.0f)

        controller.updateLocalAudioOutputs(
            listOf(
                AudioOutputDevice("speaker", "Ce téléphone", AudioOutputKind.SPEAKER, active = false),
                AudioOutputDevice("wired_1", "USB-C DAC", AudioOutputKind.WIRED, active = false),
                AudioOutputDevice("bt_xm5", "Sony WH-1000XM5", AudioOutputKind.BLUETOOTH, active = true)
            )
        )

        val sorted = controller.snapshot.sortedAudioOutputs
        assertEquals(listOf("bt_xm5", "wired_1", "speaker"), sorted.map { it.id })
        assertEquals("Sony WH-1000XM5", controller.snapshot.activeOutputLabel)
        assertEquals("bluetooth", controller.snapshot.activeOutputKind)
    }

    @Test
    fun remoteConnectTransferPausesLocalPlaybackWithoutMutatingLocalQueue() {
        val controller = SeaowNativePlayerController()
        controller.setQueue(sampleQueue(), startIndex = 0, autoPlay = true)
        controller.seekToSeconds(72.0)
        assertTrue(controller.snapshot.playing)
        assertEquals("tr_1", controller.snapshot.currentTrack?.id)

        controller.updateRemoteConnectDevices(
            listOf(
                ConnectRemoteDevice(
                    deviceId = "pc_sanctuary",
                    deviceName = "PC Windows",
                    platform = "windows",
                    online = true,
                    outputName = "Studio Monitors"
                )
            )
        )

        val wireJson = controller.transferToRemoteDevice("pc_sanctuary")
        assertNotNull(wireJson)
        assertTrue(controller.snapshot.isRemoteConnectActive)
        assertFalse("Entering remote Connect mode must pause local audio engine immediately", controller.snapshot.playing)
        assertEquals("Local queue must stay intact", 3, controller.snapshot.queue.size)
        assertEquals("tr_1", controller.snapshot.currentTrack?.id)
        assertEquals("PC Windows", controller.snapshot.activeOutputLabel)

        val parsedEnvelope = SeaowCoreBridge.ffiParseConnectCommandJson(wireJson!!)
        assertEquals("pc_sanctuary", parsedEnvelope.targetDeviceId)
        assertEquals("transfer", parsedEnvelope.command)
        assertEquals(3, parsedEnvelope.tracks.size)

        // Selecting a local output exits remote Connect mode cleanly
        assertTrue(controller.selectLocalAudioOutput("speaker"))
        assertFalse(controller.snapshot.isRemoteConnectActive)
        assertNull(controller.snapshot.activeRemoteDeviceId)
    }

    @Test
    fun eqPresetsCustomGainsHardwareMediaButtonsAndWakeLockTransitionsSyncCleanly() {
        val controller = SeaowNativePlayerController()
        assertEquals(AndroidMediaPolicy.LockTransition.RELEASE_NOW, controller.evaluateWakeLockTransition())

        controller.setQueue(sampleQueue(), startIndex = 0, autoPlay = false)
        assertEquals(AndroidMediaPolicy.LockTransition.HOLD_IN_GRACE, controller.evaluateWakeLockTransition())

        assertEquals("play", controller.handleHardwareMediaButton(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY_PAUSE))
        assertTrue(controller.snapshot.playing)
        assertEquals(AndroidMediaPolicy.LockTransition.ACQUIRE, controller.evaluateWakeLockTransition())

        assertEquals("next", controller.handleHardwareMediaButton(AndroidMediaPolicy.KEYCODE_MEDIA_NEXT))
        assertEquals("tr_2", controller.snapshot.currentTrack?.id)

        assertEquals("pause", controller.handleHardwareMediaButton(AndroidMediaPolicy.KEYCODE_MEDIA_PLAY_PAUSE))
        assertFalse(controller.snapshot.playing)

        controller.applyEqPreset(FfiEqPresetId.BASS)
        assertEquals(FfiEqPresetId.BASS, controller.snapshot.activePresetId)
        assertEquals(6.0, controller.snapshot.eqBands[0].gainDb, 0.001)
        assertTrue("Positive EQ boost must engage anti-clipping limiter", controller.snapshot.loudnessGain.limiterActive)

        controller.setEqBandGain(4, 2.75)
        assertNull("Custom band tweak clears named preset match", controller.snapshot.activePresetId)
        assertEquals(275, controller.snapshot.eqBands[4].millibels)
    }

    @Test
    fun shuffleReordersImmediatelyKeepingActiveTrackAndRestoresExactUnshuffledOrder() {
        val controller = SeaowNativePlayerController()
        val tracks = (1..8).map { i ->
            NativePlayerTrack(id = "tr_$i", title = "Track $i", artist = "Artist $i", durationSeconds = 180)
        }
        controller.setQueue(tracks, startIndex = 2, autoPlay = true)
        assertEquals("tr_3", controller.snapshot.currentTrack?.id)

        // Toggle STANDARD shuffle: active track moves to index 0 uninterrupted, multiset preserved,
        // and original sequential next track (`tr_4`) is avoided at index 1.
        controller.setShuffleMode(NativeShuffleMode.STANDARD)
        assertEquals(NativeShuffleMode.STANDARD, controller.snapshot.shuffleMode)
        assertEquals(0, controller.snapshot.currentIndex)
        assertEquals("tr_3", controller.snapshot.currentTrack?.id)
        assertTrue(SeaowQueueShuffle.hasSameTrackMultiset(tracks, controller.snapshot.queue))
        assertTrue("Old sequential next track should not sit at index 1", controller.snapshot.queue[1].id != "tr_4")

        // Advance to end with Repeat ALL -> auto wrap reshuffles cleanly avoiding repeating last track first.
        controller.cycleRepeatMode() // OFF -> ALL
        assertEquals(NativeRepeatMode.ALL, controller.snapshot.repeatMode)
        controller.playTrackAt(tracks.lastIndex)
        val lastBeforeWrap = controller.snapshot.currentTrack?.id
        controller.next(autoTriggered = true)
        assertEquals(0, controller.snapshot.currentIndex)
        assertTrue(controller.snapshot.currentTrack?.id != lastBeforeWrap)

        // Turning shuffle OFF restores the exact original order while preserving current track.
        val activeBeforeUnshuffle = controller.snapshot.currentTrack!!.id
        controller.setShuffleMode(NativeShuffleMode.OFF)
        assertEquals(NativeShuffleMode.OFF, controller.snapshot.shuffleMode)
        assertEquals(tracks.map { it.id }, controller.snapshot.queue.map { it.id })
        assertEquals(activeBeforeUnshuffle, controller.snapshot.currentTrack?.id)
    }

    @Test
    fun seaoChunkedStreamWindowStreamsAndSeeksAcross64KiBAeadChunkBoundaries() {
        val tempDir = Files.createTempDirectory("seaow-window-test").toFile()
        try {
            val key = ByteArray(32) { (0x31 + it).toByte() }
            val payload = ByteArray(140_000) { idx -> ((idx * 41 + 11) % 253).toByte() }
            val seaoFile = File(tempDir, "offline_track.seao")
            SeaowCoreBridge.ffiEncryptSeaoV2(seaoFile.absolutePath, key, payload, "audio/mp4")

            // 1. Sequential streaming in unaligned 7,777-byte Media3 extractor buffers
            SeaoChunkedStreamWindow(seaoFile.absolutePath, key).use { window ->
                val total = window.open(startPosition = 0L)
                assertEquals(140_000L, total)
                assertEquals("audio/mp4", window.mimeType)

                val out = ByteArrayOutputStream(140_000)
                val scratch = ByteArray(7_777)
                while (true) {
                    val n = window.read(scratch, 0, scratch.size)
                    if (n == -1) break
                    out.write(scratch, 0, n)
                }
                assertArrayEquals(payload, out.toByteArray())
            }

            // 2. Random-access seek crossing the 64 KiB -> 128 KiB boundary (`60_000 ..< 132_000`)
            SeaoChunkedStreamWindow(seaoFile.absolutePath, key).use { window ->
                val subLen = 72_000L
                val rem = window.open(startPosition = 60_000L, requestedLength = subLen)
                assertEquals(subLen, rem)

                val out = ByteArrayOutputStream(subLen.toInt())
                val scratch = ByteArray(9_100)
                while (true) {
                    val n = window.read(scratch, 0, scratch.size)
                    if (n == -1) break
                    out.write(scratch, 0, n)
                }
                assertArrayEquals(payload.copyOfRange(60_000, 132_000), out.toByteArray())
            }
        } finally {
            tempDir.deleteRecursively()
        }
    }
}
