package com.seaow.music.ui.components

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import java.util.Locale
import kotlin.math.ceil

/**
 * Living sinusoidal **PixelWave** waveform scrubber for Seaow Music Native Android.
 *
 * Ports the exact cubic-Bezier sinusoidal waveform geometry of `PixelWaveProgress.svelte`:
 * - Fixed `24dp` wavelength computed against the live Canvas pixel width so the waveform never
 *   stretches across portrait, landscape, or tablet widths.
 * - Smooth animated phase drift while `playing == true`, gracefully settling to a flat line when
 *   paused.
 * - `>= 44dp` interactive touch height in scrubber mode + slim `10dp` variant for the mini-player.
 */
@Composable
fun PixelWaveScrubber(
    positionSeconds: Double,
    durationSeconds: Double,
    playing: Boolean,
    onSeekSeconds: (Double) -> Unit,
    modifier: Modifier = Modifier,
    mini: Boolean = false,
    showTimestamps: Boolean = !mini
) {
    val palette = SeaowTheme.palette
    val safeDuration = if (durationSeconds.isFinite() && durationSeconds > 0.0) durationSeconds else 0.0
    var isDragging by remember { mutableStateOf(false) }
    var dragFraction by remember { mutableFloatStateOf(0f) }

    val liveFraction = if (safeDuration > 0.0) {
        (positionSeconds / safeDuration).toFloat().coerceIn(0f, 1f)
    } else {
        0f
    }
    val activeFraction = if (isDragging) dragFraction else liveFraction

    val targetAmplitudeFactor = if (playing) 1f else 0f
    val amplitudeFactor by animateFloatAsState(
        targetValue = targetAmplitudeFactor,
        animationSpec = tween(durationMillis = 280),
        label = "pixelWaveAmplitude"
    )

    val infinite = rememberInfiniteTransition(label = "pixelWavePhase")
    val phaseFraction by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1600, easing = LinearEasing),
            repeatMode = RepeatMode.Restart
        ),
        label = "pixelWavePhaseShift"
    )

    val waveColor = palette.inkPrimary.toComposeColor()
    val trackColor = palette.waveTrack.toComposeColor()
    val thumbColor = palette.inkPrimary.toComposeColor()

    if (mini) {
        Canvas(
            modifier = modifier
                .fillMaxWidth()
                .height(10.dp)
        ) {
            val widthPx = size.width.coerceAtLeast(1f)
            val centerY = size.height / 2f
            val playedX = (widthPx * activeFraction).coerceIn(0f, widthPx)
            val periodPx = 24.dp.toPx()
            val ampPx = 2.5.dp.toPx() * amplitudeFactor
            val strokePx = 2.1.dp.toPx()

            if (playedX < widthPx) {
                drawLine(
                    color = trackColor,
                    start = Offset(playedX, centerY),
                    end = Offset(widthPx, centerY),
                    strokeWidth = strokePx,
                    cap = StrokeCap.Round
                )
            }
            if (playedX > 0f) {
                val path = buildSinusoidalWavePath(
                    widthPx = widthPx,
                    centerY = centerY,
                    periodPx = periodPx,
                    amplitudePx = ampPx,
                    phaseOffsetPx = if (playing) phaseFraction * periodPx else 0f
                )
                clipRect(left = 0f, top = 0f, right = playedX, bottom = size.height) {
                    drawPath(
                        path = path,
                        color = waveColor,
                        style = Stroke(width = strokePx, cap = StrokeCap.Round)
                    )
                }
            }
        }
        return
    }

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(2.dp)
    ) {
        Canvas(
            modifier = Modifier
                .fillMaxWidth()
                .height(44.dp)
                .semantics {
                    progressBarRangeInfo = ProgressBarRangeInfo(
                        current = activeFraction,
                        range = 0f..1f
                    )
                }
                .pointerInput(safeDuration) {
                    if (safeDuration <= 0.0) return@pointerInput
                    detectTapGestures { offset ->
                        val ratio = (offset.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                        onSeekSeconds(ratio * safeDuration)
                    }
                }
                .pointerInput(safeDuration) {
                    if (safeDuration <= 0.0) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { start ->
                            isDragging = true
                            dragFraction = (start.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                        },
                        onHorizontalDrag = { change, _ ->
                            change.consume()
                            dragFraction = (change.position.x / size.width.coerceAtLeast(1)).coerceIn(0f, 1f)
                        },
                        onDragCancel = {
                            isDragging = false
                        },
                        onDragEnd = {
                            val targetSeconds = dragFraction * safeDuration
                            isDragging = false
                            onSeekSeconds(targetSeconds)
                        }
                    )
                }
        ) {
            val widthPx = size.width.coerceAtLeast(1f)
            val centerY = size.height / 2f
            val playedX = (widthPx * activeFraction).coerceIn(0f, widthPx)
            val periodPx = 24.dp.toPx()
            val ampPx = 4.8.dp.toPx() * amplitudeFactor
            val strokePx = 3.0.dp.toPx()
            val thumbGapPx = 5.dp.toPx()

            val remainStart = (playedX + thumbGapPx).coerceAtMost(widthPx)
            if (remainStart < widthPx) {
                drawLine(
                    color = trackColor,
                    start = Offset(remainStart, centerY),
                    end = Offset(widthPx, centerY),
                    strokeWidth = strokePx,
                    cap = StrokeCap.Round
                )
            }

            val waveEnd = (playedX - thumbGapPx * 0.5f).coerceAtLeast(0f)
            if (waveEnd > 0f) {
                val path = buildSinusoidalWavePath(
                    widthPx = widthPx,
                    centerY = centerY,
                    periodPx = periodPx,
                    amplitudePx = ampPx,
                    phaseOffsetPx = if (playing) phaseFraction * periodPx else 0f
                )
                clipRect(left = 0f, top = 0f, right = waveEnd, bottom = size.height) {
                    drawPath(
                        path = path,
                        color = waveColor,
                        style = Stroke(width = strokePx, cap = StrokeCap.Round)
                    )
                }
            }

            // Interactive vertical capsule thumb matching Pixel MediaPlayer scrubber aesthetic
            val thumbRadiusPx = if (isDragging) 6.5.dp.toPx() else 5.2.dp.toPx()
            drawCircle(
                color = thumbColor,
                radius = thumbRadiusPx,
                center = Offset(playedX, centerY)
            )
        }

        if (showTimestamps) {
            val displaySeconds = activeFraction * safeDuration
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween
            ) {
                Text(
                    text = formatTimestamp(displaySeconds),
                    fontFamily = SeaowInterFontFamily,
                    fontSize = SeaowTypography.Timestamp.fontSizeSp.sp,
                    fontWeight = FontWeight.Medium,
                    color = palette.inkMuted.toComposeColor()
                )
                Text(
                    text = formatTimestamp(safeDuration),
                    fontFamily = SeaowInterFontFamily,
                    fontSize = SeaowTypography.Timestamp.fontSizeSp.sp,
                    fontWeight = FontWeight.Medium,
                    color = palette.inkMuted.toComposeColor()
                )
            }
        }
    }
}

private fun buildSinusoidalWavePath(
    widthPx: Float,
    centerY: Float,
    periodPx: Float,
    amplitudePx: Float,
    phaseOffsetPx: Float
): Path {
    val safePeriod = periodPx.coerceAtLeast(8f)
    val half = safePeriod / 2f
    val totalCycles = ceil((widthPx + safePeriod * 2f) / safePeriod).toInt() + 1
    val startX = -phaseOffsetPx

    return Path().apply {
        moveTo(startX, centerY)
        for (i in 0 until totalCycles) {
            val x0 = startX + i * safePeriod
            val xMid = x0 + half
            val x1 = x0 + safePeriod
            cubicTo(
                x0 + half * 0.42f,
                centerY - amplitudePx,
                x0 + half * 0.58f,
                centerY - amplitudePx,
                xMid,
                centerY
            )
            cubicTo(
                xMid + half * 0.42f,
                centerY + amplitudePx,
                xMid + half * 0.58f,
                centerY + amplitudePx,
                x1,
                centerY
            )
        }
    }
}

fun formatTimestamp(seconds: Double): String {
    if (!seconds.isFinite() || seconds <= 0.0) return "0:00"
    val total = seconds.toInt().coerceAtLeast(0)
    val mins = total / 60
    val secs = total % 60
    return String.format(Locale.ROOT, "%d:%02d", mins, secs)
}
