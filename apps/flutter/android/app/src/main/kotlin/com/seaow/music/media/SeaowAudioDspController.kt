package com.seaow.music.media

import android.media.audiofx.DynamicsProcessing
import android.media.audiofx.Equalizer
import android.os.Build
import androidx.media3.common.C
import com.seaow.music.bridge.FfiEqBand
import com.seaow.music.bridge.FfiLoudnessGain
import kotlin.math.abs

/**
 * Dirty-checked Android AudioEffect controller (`DynamicsProcessing` on API 28+,
 * `Equalizer` fallback) attached to ExoPlayer's audio session.
 *
 * Guarantees stutter-free Bluetooth/A2DP playback:
 * 1. Bypasses AudioEffect attachment completely when EQ is flat and loudness gain is unity.
 * 2. Never re-applies DSP parameters on periodic 250 ms progress ticks; only sends Binder IPC
 *    to AudioFlinger when `sessionId`, `bands`, or `loudness` actually change.
 */
internal class SeaowAudioDspController {
    private var dynamicsProcessing: DynamicsProcessing? = null
    private var fallbackEqualizer: Equalizer? = null
    private var attachedSessionId: Int = C.AUDIO_SESSION_ID_UNSET
    private var lastBands: List<FfiEqBand>? = null
    private var lastLoudness: FfiLoudnessGain? = null

    private fun needsDsp(bands: List<FfiEqBand>, loudness: FfiLoudnessGain): Boolean {
        val hasEq = bands.any { abs(it.gainDb) > 0.05 }
        val hasLoudness = abs(loudness.gainDb) > 0.05 || loudness.limiterActive
        return hasEq || hasLoudness
    }

    fun sync(sessionId: Int, bands: List<FfiEqBand>, loudness: FfiLoudnessGain) {
        if (sessionId == C.AUDIO_SESSION_ID_UNSET) return
        if (!needsDsp(bands, loudness)) {
            if (dynamicsProcessing != null || fallbackEqualizer != null) {
                release()
            }
            lastBands = bands
            lastLoudness = loudness
            return
        }
        val sessionChanged = sessionId != attachedSessionId ||
            (dynamicsProcessing == null && fallbackEqualizer == null)
        if (!sessionChanged && bands == lastBands && loudness == lastLoudness) {
            return
        }
        if (sessionChanged) {
            attach(sessionId, bands, loudness)
        } else {
            applyGains(bands, loudness)
        }
        lastBands = bands
        lastLoudness = loudness
    }

    private fun attach(sessionId: Int, bands: List<FfiEqBand>, loudness: FfiLoudnessGain) {
        release()
        attachedSessionId = sessionId
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            runCatching {
                val config = DynamicsProcessing.Config.Builder(
                    DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION,
                    2, false, 0, false, 0, true, 10, true
                ).build()
                val dp = DynamicsProcessing(0, sessionId, config)
                dp.enabled = true
                dynamicsProcessing = dp
                applyGains(bands, loudness)
                return
            }
        }
        runCatching {
            val eq = Equalizer(0, sessionId)
            eq.enabled = true
            fallbackEqualizer = eq
            applyGains(bands, loudness)
        }
    }

    private fun applyGains(bands: List<FfiEqBand>, loudness: FfiLoudnessGain) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val dp = dynamicsProcessing
            if (dp != null) {
                runCatching {
                    for (band in bands) {
                        val idx = band.index.toInt()
                        if (idx in 0 until 10) {
                            dp.setPostEqBandAllChannelsTo(
                                idx,
                                DynamicsProcessing.EqBand(true, band.centerHz.toFloat() * 1.414f, band.gainDb.toFloat())
                            )
                        }
                    }
                    dp.setLimiterAllChannelsTo(
                        DynamicsProcessing.Limiter(
                            true, loudness.limiterActive, 0, 1.5f, 60f, 10f,
                            loudness.truePeakCeilingDb.toFloat().coerceIn(-6f, 0f),
                            loudness.gainDb.toFloat().coerceIn(-12f, 12f)
                        )
                    )
                }
                return
            }
        }
        val eq = fallbackEqualizer ?: return
        runCatching {
            val count = eq.numberOfBands.toInt()
            val range = eq.bandLevelRange
            val minMb = range.getOrNull(0)?.toInt() ?: -1200
            val maxMb = range.getOrNull(1)?.toInt() ?: 1200
            for (b in 0 until count) {
                val centerHz = (eq.getCenterFreq(b.toShort()) / 1000).coerceAtLeast(1)
                val nearest = bands.minByOrNull { abs(it.centerHz.toInt() - centerHz) }
                eq.setBandLevel(b.toShort(), (nearest?.millibels ?: 0).coerceIn(minMb, maxMb).toShort())
            }
        }
    }

    fun release() {
        runCatching { dynamicsProcessing?.release() }
        dynamicsProcessing = null
        runCatching { fallbackEqualizer?.release() }
        fallbackEqualizer = null
        attachedSessionId = C.AUDIO_SESSION_ID_UNSET
        lastBands = null
        lastLoudness = null
    }
}
