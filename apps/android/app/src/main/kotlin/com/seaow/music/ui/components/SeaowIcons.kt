package com.seaow.music.ui.components

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPlayOffset
import com.seaow.music.theme.toComposeColor

/**
 * Unified vector icon language for Seaow Music Native Android (Jetpack Compose × Material 3 Expressive).
 *
 * Implements the non-negotiable Seaow icon invariants:
 * - **`download-done`** ([DownloadDone]): `$accent-success` arrow/tray + solid success circular badge
 *   + high-contrast WCAG AA checkmark.
 * - **`playlist-done`** ([PlaylistDone]): `$accent-success` list lines + solid success circular badge
 *   + high-contrast WCAG AA checkmark, contrasted against neutral [ListPlus].
 * - Zero dependency on bulky icon font packs or missing Unicode glyphs.
 */
object SeaowIcons {
    private val BadgeCheckLight = Color(0xFFFFFFFF)
    private val BadgeCheckDark = Color(0xFF0E2918)

    @Composable
    fun DownloadDone(modifier: Modifier = Modifier, size: Dp = 20.dp) {
        val palette = SeaowTheme.palette
        val success = palette.accentSuccess.toComposeColor()
        val checkInk = if (palette.isDark) BadgeCheckDark else BadgeCheckLight
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.1f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)

            val arrow = Path().apply {
                moveTo(11f * s, 3.75f * s)
                lineTo(11f * s, 13.5f * s)
                moveTo(11f * s, 13.5f * s)
                lineTo(7.5f * s, 10f * s)
                moveTo(11f * s, 13.5f * s)
                lineTo(14.5f * s, 10f * s)
                moveTo(4.5f * s, 16.5f * s)
                lineTo(4.5f * s, 18.5f * s)
                lineTo(11.5f * s, 18.5f * s)
            }
            drawPath(arrow, color = success, style = stroke)
            drawSuccessBadge(
                centerX = 17.5f * s,
                centerY = 17.5f * s,
                radius = 5.5f * s,
                scale = s,
                badgeColor = success,
                checkColor = checkInk
            )
        }
    }

    @Composable
    fun DownloadIdle(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.1f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val path = Path().apply {
                moveTo(12f * s, 4f * s)
                lineTo(12f * s, 14.5f * s)
                moveTo(12f * s, 14.5f * s)
                lineTo(8.25f * s, 10.75f * s)
                moveTo(12f * s, 14.5f * s)
                lineTo(15.75f * s, 10.75f * s)
                moveTo(5f * s, 17.5f * s)
                lineTo(5f * s, 19.5f * s)
                lineTo(19f * s, 19.5f * s)
                lineTo(19f * s, 17.5f * s)
            }
            drawPath(path, color = tint, style = stroke)
        }
    }

    @Composable
    fun PlaylistDone(modifier: Modifier = Modifier, size: Dp = 20.dp) {
        val palette = SeaowTheme.palette
        val success = palette.accentSuccess.toComposeColor()
        val checkInk = if (palette.isDark) BadgeCheckDark else BadgeCheckLight
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val strokeWidth = 2.15f * s
            drawLine(success, Offset(3.75f * s, 6.5f * s), Offset(18.25f * s, 6.5f * s), strokeWidth, StrokeCap.Round)
            drawLine(success, Offset(3.75f * s, 11.5f * s), Offset(15.25f * s, 11.5f * s), strokeWidth, StrokeCap.Round)
            drawLine(success, Offset(3.75f * s, 16.5f * s), Offset(11.25f * s, 16.5f * s), strokeWidth, StrokeCap.Round)
            drawSuccessBadge(
                centerX = 17.5f * s,
                centerY = 17.25f * s,
                radius = 5.5f * s,
                scale = s,
                badgeColor = success,
                checkColor = checkInk
            )
        }
    }

    @Composable
    fun ListPlus(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val strokeWidth = 2.15f * s
            drawLine(tint, Offset(3.75f * s, 6.5f * s), Offset(19.25f * s, 6.5f * s), strokeWidth, StrokeCap.Round)
            drawLine(tint, Offset(3.75f * s, 11.5f * s), Offset(19.25f * s, 11.5f * s), strokeWidth, StrokeCap.Round)
            drawLine(tint, Offset(3.75f * s, 16.5f * s), Offset(12.5f * s, 16.5f * s), strokeWidth, StrokeCap.Round)
            drawLine(tint, Offset(17.5f * s, 13.75f * s), Offset(17.5f * s, 20.25f * s), strokeWidth, StrokeCap.Round)
            drawLine(tint, Offset(14.25f * s, 17f * s), Offset(20.75f * s, 17f * s), strokeWidth, StrokeCap.Round)
        }
    }

    @Composable
    fun Heart(
        liked: Boolean,
        modifier: Modifier = Modifier,
        size: Dp = 20.dp
    ) {
        val color = if (liked) {
            MaterialTheme.colorScheme.primary
        } else {
            MaterialTheme.colorScheme.onSurfaceVariant
        }
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val heart = Path().apply {
                moveTo(12f * s, 20.2f * s)
                cubicTo(7f * s, 16.4f * s, 3.2f * s, 13f * s, 3.2f * s, 8.6f * s)
                cubicTo(3.2f * s, 5.7f * s, 5.5f * s, 3.6f * s, 8.2f * s, 3.6f * s)
                cubicTo(9.9f * s, 3.6f * s, 11.2f * s, 4.4f * s, 12f * s, 5.7f * s)
                cubicTo(12.8f * s, 4.4f * s, 14.1f * s, 3.6f * s, 15.8f * s, 3.6f * s)
                cubicTo(18.5f * s, 3.6f * s, 20.8f * s, 5.7f * s, 20.8f * s, 8.6f * s)
                cubicTo(20.8f * s, 13f * s, 17f * s, 16.4f * s, 12f * s, 20.2f * s)
                close()
            }
            if (liked) {
                drawPath(heart, color = color)
            } else {
                drawPath(
                    heart,
                    color = color,
                    style = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
                )
            }
        }
    }

    @Composable
    fun MoreVertical(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val r = 1.65f * s
            drawCircle(tint, radius = r, center = Offset(12f * s, 5.5f * s))
            drawCircle(tint, radius = r, center = Offset(12f * s, 12f * s))
            drawCircle(tint, radius = r, center = Offset(12f * s, 18.5f * s))
        }
    }

    @Composable
    fun PlayPause(
        playing: Boolean,
        modifier: Modifier = Modifier,
        size: Dp = 28.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        val opticalModifier = if (playing) modifier.size(size) else modifier.seaowOpticalPlayOffset(size).size(size)
        Canvas(modifier = opticalModifier) {
            val s = this.size.minDimension / 24f
            if (playing) {
                val barWidth = 4.2f * s
                val barHeight = 14.5f * s
                val top = 4.75f * s
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(5.6f * s, top),
                    size = Size(barWidth, barHeight),
                    cornerRadius = CornerRadius(1.5f * s, 1.5f * s)
                )
                drawRoundRect(
                    color = tint,
                    topLeft = Offset(14.2f * s, top),
                    size = Size(barWidth, barHeight),
                    cornerRadius = CornerRadius(1.5f * s, 1.5f * s)
                )
            } else {
                val tri = Path().apply {
                    moveTo(6.2f * s, 4.4f * s)
                    lineTo(19.6f * s, 12f * s)
                    lineTo(6.2f * s, 19.6f * s)
                    close()
                }
                drawPath(tri, color = tint)
            }
        }
    }

    @Composable
    fun Skip(
        forward: Boolean,
        modifier: Modifier = Modifier,
        size: Dp = 24.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            if (forward) {
                val tri = Path().apply {
                    moveTo(4.5f * s, 5.5f * s)
                    lineTo(15.5f * s, 12f * s)
                    lineTo(4.5f * s, 18.5f * s)
                    close()
                }
                drawPath(tri, color = tint)
                drawRoundRect(tint, Offset(17.2f * s, 5.5f * s), Size(2.4f * s, 13f * s), CornerRadius(1.2f * s))
            } else {
                drawRoundRect(tint, Offset(4.4f * s, 5.5f * s), Size(2.4f * s, 13f * s), CornerRadius(1.2f * s))
                val tri = Path().apply {
                    moveTo(19.5f * s, 5.5f * s)
                    lineTo(8.5f * s, 12f * s)
                    lineTo(19.5f * s, 18.5f * s)
                    close()
                }
                drawPath(tri, color = tint)
            }
        }
    }

    @Composable
    fun ChevronDown(
        modifier: Modifier = Modifier,
        size: Dp = 22.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val path = Path().apply {
                moveTo(5.5f * s, 9.2f * s)
                lineTo(12f * s, 15.6f * s)
                lineTo(18.5f * s, 9.2f * s)
            }
            drawPath(path, tint, style = Stroke(width = 2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }

    @Composable
    fun ChevronLeft(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val path = Path().apply {
                moveTo(14.8f * s, 5.5f * s)
                lineTo(8.4f * s, 12f * s)
                lineTo(14.8f * s, 18.5f * s)
            }
            drawPath(path, tint, style = Stroke(width = 2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }

    @Composable
    fun ChevronRight(
        modifier: Modifier = Modifier,
        size: Dp = 16.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val path = Path().apply {
                moveTo(9.2f * s, 5.5f * s)
                lineTo(15.6f * s, 12f * s)
                lineTo(9.2f * s, 18.5f * s)
            }
            drawPath(path, tint, style = Stroke(width = 2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }

    @Composable
    fun MoreHorizontal(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val r = 1.65f * s
            drawCircle(tint, radius = r, center = Offset(5.5f * s, 12f * s))
            drawCircle(tint, radius = r, center = Offset(12f * s, 12f * s))
            drawCircle(tint, radius = r, center = Offset(18.5f * s, 12f * s))
        }
    }

    @Composable
    fun Plus(
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val w = 2.2f * s
            drawLine(tint, Offset(12f * s, 5.2f * s), Offset(12f * s, 18.8f * s), w, StrokeCap.Round)
            drawLine(tint, Offset(5.2f * s, 12f * s), Offset(18.8f * s, 12f * s), w, StrokeCap.Round)
        }
    }

    @Composable
    fun Shuffle(
        smart: Boolean = false,
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurface
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.05f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val pathA = Path().apply {
                moveTo(3.5f * s, 7.2f * s)
                lineTo(7.6f * s, 7.2f * s)
                lineTo(15.6f * s, 16.8f * s)
                lineTo(20.2f * s, 16.8f * s)
            }
            val headA = Path().apply {
                moveTo(17.8f * s, 14.4f * s)
                lineTo(20.4f * s, 16.8f * s)
                lineTo(17.8f * s, 19.2f * s)
            }
            val pathB = Path().apply {
                moveTo(3.5f * s, 16.8f * s)
                lineTo(7.6f * s, 16.8f * s)
                lineTo(15.6f * s, 7.2f * s)
                lineTo(20.2f * s, 7.2f * s)
            }
            val headB = Path().apply {
                moveTo(17.8f * s, 4.8f * s)
                lineTo(20.4f * s, 7.2f * s)
                lineTo(17.8f * s, 9.6f * s)
            }
            drawPath(pathA, tint, style = stroke)
            drawPath(headA, tint, style = stroke)
            drawPath(pathB, tint, style = stroke)
            drawPath(headB, tint, style = stroke)
            if (smart) {
                val star = Path().apply {
                    moveTo(6.0f * s, 1.8f * s)
                    lineTo(6.7f * s, 3.6f * s)
                    lineTo(8.5f * s, 4.3f * s)
                    lineTo(6.7f * s, 5.0f * s)
                    lineTo(6.0f * s, 6.8f * s)
                    lineTo(5.3f * s, 5.0f * s)
                    lineTo(3.5f * s, 4.3f * s)
                    lineTo(5.3f * s, 3.6f * s)
                    close()
                }
                drawPath(star, tint)
            }
        }
    }

    @Composable
    fun Repeat(
        repeatOne: Boolean = false,
        modifier: Modifier = Modifier,
        size: Dp = 20.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.05f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val topArc = Path().apply {
                moveTo(4.5f * s, 11.2f * s)
                lineTo(4.5f * s, 8.6f * s)
                cubicTo(4.5f * s, 7.0f * s, 5.8f * s, 5.8f * s, 7.4f * s, 5.8f * s)
                lineTo(19.2f * s, 5.8f * s)
            }
            val topHead = Path().apply {
                moveTo(16.8f * s, 3.5f * s)
                lineTo(19.5f * s, 5.8f * s)
                lineTo(16.8f * s, 8.1f * s)
            }
            val botArc = Path().apply {
                moveTo(19.5f * s, 12.8f * s)
                lineTo(19.5f * s, 15.4f * s)
                cubicTo(19.5f * s, 17.0f * s, 18.2f * s, 18.2f * s, 16.6f * s, 18.2f * s)
                lineTo(4.8f * s, 18.2f * s)
            }
            val botHead = Path().apply {
                moveTo(7.2f * s, 15.9f * s)
                lineTo(4.5f * s, 18.2f * s)
                lineTo(7.2f * s, 20.5f * s)
            }
            drawPath(topArc, tint, style = stroke)
            drawPath(topHead, tint, style = stroke)
            drawPath(botArc, tint, style = stroke)
            drawPath(botHead, tint, style = stroke)
            if (repeatOne) {
                drawLine(tint, Offset(12.2f * s, 9.4f * s), Offset(12.2f * s, 14.8f * s), 2.0f * s, StrokeCap.Round)
                drawLine(tint, Offset(10.7f * s, 10.6f * s), Offset(12.2f * s, 9.4f * s), 1.8f * s, StrokeCap.Round)
            }
        }
    }

    @Composable
    fun Login(
        modifier: Modifier = Modifier,
        size: Dp = 18.dp,
        tint: Color = MaterialTheme.colorScheme.onPrimary
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.15f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val door = Path().apply {
                moveTo(14f * s, 4.5f * s)
                lineTo(18.2f * s, 4.5f * s)
                cubicTo(19.2f * s, 4.5f * s, 20f * s, 5.3f * s, 20f * s, 6.3f * s)
                lineTo(20f * s, 17.7f * s)
                cubicTo(20f * s, 18.7f * s, 19.2f * s, 19.5f * s, 18.2f * s, 19.5f * s)
                lineTo(14f * s, 19.5f * s)
            }
            val arrow = Path().apply {
                moveTo(4f * s, 12f * s)
                lineTo(14.5f * s, 12f * s)
                moveTo(10.8f * s, 8.2f * s)
                lineTo(14.6f * s, 12f * s)
                lineTo(10.8f * s, 15.8f * s)
            }
            drawPath(door, tint, style = stroke)
            drawPath(arrow, tint, style = stroke)
        }
    }

    @Composable
    fun SleepMoon(
        modifier: Modifier = Modifier,
        size: Dp = 19.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            val moon = Path().apply {
                moveTo(19.5f * s, 14.6f * s)
                cubicTo(18.2f * s, 15.1f * s, 16.8f * s, 15.3f * s, 15.4f * s, 15.0f * s)
                cubicTo(11.6f * s, 14.2f * s, 9.0f * s, 10.6f * s, 9.6f * s, 6.7f * s)
                cubicTo(9.8f * s, 5.6f * s, 10.2f * s, 4.6f * s, 10.8f * s, 3.8f * s)
                cubicTo(7.1f * s, 4.5f * s, 4.3f * s, 7.8f * s, 4.3f * s, 11.7f * s)
                cubicTo(4.3f * s, 16.2f * s, 8.0f * s, 19.8f * s, 12.5f * s, 19.8f * s)
                cubicTo(15.7f * s, 19.8f * s, 18.4f * s, 17.7f * s, 19.5f * s, 14.6f * s)
                close()
            }
            drawPath(moon, tint, style = stroke)
        }
    }

    @Composable
    fun Share(
        modifier: Modifier = Modifier,
        size: Dp = 19.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawCircle(tint, radius = 2.6f * s, center = Offset(17.5f * s, 5.5f * s), style = stroke)
            drawCircle(tint, radius = 2.6f * s, center = Offset(6.5f * s, 12.0f * s), style = stroke)
            drawCircle(tint, radius = 2.6f * s, center = Offset(17.5f * s, 18.5f * s), style = stroke)
            drawLine(tint, Offset(8.8f * s, 10.7f * s), Offset(15.2f * s, 6.8f * s), 1.9f * s, StrokeCap.Round)
            drawLine(tint, Offset(8.8f * s, 13.3f * s), Offset(15.2f * s, 17.2f * s), 1.9f * s, StrokeCap.Round)
        }
    }

    @Composable
    fun AlbumDisc(
        modifier: Modifier = Modifier,
        size: Dp = 19.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawCircle(tint, radius = 8.4f * s, center = Offset(12f * s, 12f * s), style = stroke)
            drawCircle(tint, radius = 2.4f * s, center = Offset(12f * s, 12f * s), style = stroke)
        }
    }

    @Composable
    fun ArtistPerson(
        modifier: Modifier = Modifier,
        size: Dp = 19.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            drawCircle(tint, radius = 3.8f * s, center = Offset(12f * s, 8.2f * s), style = stroke)
            val shoulders = Path().apply {
                moveTo(5.2f * s, 19.4f * s)
                cubicTo(5.6f * s, 15.2f * s, 8.6f * s, 14.0f * s, 12f * s, 14.0f * s)
                cubicTo(15.4f * s, 14.0f * s, 18.4f * s, 15.2f * s, 18.8f * s, 19.4f * s)
            }
            drawPath(shoulders, tint, style = stroke)
        }
    }

    @Composable
    fun Close(
        modifier: Modifier = Modifier,
        size: Dp = 18.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val w = 2.2f * s
            drawLine(tint, Offset(6f * s, 6f * s), Offset(18f * s, 18f * s), w, StrokeCap.Round)
            drawLine(tint, Offset(18f * s, 6f * s), Offset(6f * s, 18f * s), w, StrokeCap.Round)
        }
    }

    @Composable
    fun Check(
        modifier: Modifier = Modifier,
        size: Dp = 18.dp,
        tint: Color = MaterialTheme.colorScheme.primary
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val path = Path().apply {
                moveTo(5f * s, 12.6f * s)
                lineTo(9.8f * s, 17.2f * s)
                lineTo(19.2f * s, 7.2f * s)
            }
            drawPath(path, tint, style = Stroke(width = 2.3f * s, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }

    @Composable
    fun Search(
        modifier: Modifier = Modifier,
        size: Dp = 18.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.1f * s, cap = StrokeCap.Round)
            drawCircle(tint, radius = 6.8f * s, center = Offset(10.6f * s, 10.6f * s), style = stroke)
            drawLine(tint, Offset(15.6f * s, 15.6f * s), Offset(20.2f * s, 20.2f * s), 2.2f * s, StrokeCap.Round)
        }
    }

    @Composable
    fun DeviceGlyph(
        kind: String,
        modifier: Modifier = Modifier,
        size: Dp = 18.dp,
        tint: Color = MaterialTheme.colorScheme.onSurfaceVariant
    ) {
        Canvas(modifier = modifier.size(size)) {
            val s = this.size.minDimension / 24f
            val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
            when (kind.lowercase()) {
                "bluetooth" -> {
                    val bt = Path().apply {
                        moveTo(7f * s, 7.5f * s)
                        lineTo(17f * s, 16.5f * s)
                        lineTo(12f * s, 21f * s)
                        lineTo(12f * s, 3f * s)
                        lineTo(17f * s, 7.5f * s)
                        lineTo(7f * s, 16.5f * s)
                    }
                    drawPath(bt, tint, style = stroke)
                }
                "desktop", "windows", "linux", "macos" -> {
                    drawRoundRect(tint, Offset(4f * s, 5f * s), Size(16f * s, 10.5f * s), CornerRadius(1.8f * s), stroke)
                    drawLine(tint, Offset(2.5f * s, 18.5f * s), Offset(21.5f * s, 18.5f * s), 2.1f * s, StrokeCap.Round)
                }
                else -> {
                    // Crisp headphones arc + earcups (matching 22h audio output indicator)
                    val band = Path().apply {
                        moveTo(4.5f * s, 13.5f * s)
                        lineTo(4.5f * s, 11.5f * s)
                        cubicTo(4.5f * s, 7.2f * s, 7.8f * s, 4.2f * s, 12f * s, 4.2f * s)
                        cubicTo(16.2f * s, 4.2f * s, 19.5f * s, 7.2f * s, 19.5f * s, 11.5f * s)
                        lineTo(19.5f * s, 13.5f * s)
                    }
                    drawPath(band, tint, style = stroke)
                    drawRoundRect(tint, Offset(3.4f * s, 12.8f * s), Size(3.6f * s, 6.2f * s), CornerRadius(1.6f * s))
                    drawRoundRect(tint, Offset(17.0f * s, 12.8f * s), Size(3.6f * s, 6.2f * s), CornerRadius(1.6f * s))
                }
            }
        }
    }

    @Composable
    fun EqualizerBars(
        playing: Boolean,
        modifier: Modifier = Modifier,
        tint: Color = MaterialTheme.colorScheme.primary
    ) {
        val transition = rememberInfiniteTransition(label = "seaowEqBars")
        val barA by transition.animateFloat(
            initialValue = 0.32f,
            targetValue = 1.0f,
            animationSpec = infiniteRepeatable(tween(520, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "eqBarA"
        )
        val barB by transition.animateFloat(
            initialValue = 0.95f,
            targetValue = 0.35f,
            animationSpec = infiniteRepeatable(tween(430, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "eqBarB"
        )
        val barC by transition.animateFloat(
            initialValue = 0.45f,
            targetValue = 0.88f,
            animationSpec = infiniteRepeatable(tween(610, easing = FastOutSlowInEasing), RepeatMode.Reverse),
            label = "eqBarC"
        )

        Row(
            modifier = modifier.height(14.dp).width(14.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalAlignment = Alignment.Bottom
        ) {
            listOf(barA, barB, barC).forEach { fraction ->
                val h = if (playing) fraction else 0.35f
                Box(modifier = Modifier.weight(1f).fillMaxHeight(h)) {
                    Canvas(modifier = Modifier.fillMaxHeight().width(3.dp)) {
                        drawRoundRect(
                            color = tint,
                            size = this.size,
                            cornerRadius = CornerRadius(2f, 2f)
                        )
                    }
                }
            }
        }
    }

    private fun DrawScope.drawSuccessBadge(
        centerX: Float,
        centerY: Float,
        radius: Float,
        scale: Float,
        badgeColor: Color,
        checkColor: Color
    ) {
        drawCircle(color = badgeColor, radius = radius, center = Offset(centerX, centerY))
        val check = Path().apply {
            moveTo(15.1f * scale, centerY + 0.05f * scale)
            lineTo(16.75f * scale, centerY + 1.7f * scale)
            lineTo(20.0f * scale, centerY - 1.7f * scale)
        }
        drawPath(
            path = check,
            color = checkColor,
            style = Stroke(width = 2.0f * scale, cap = StrokeCap.Round, join = StrokeJoin.Round)
        )
    }
}
