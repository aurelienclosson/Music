package com.seaow.music.ui.components

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.theme.FusedPillTab
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor

/**
 * Symmetric 3-tab bottom NowPlaying pill (**`Paroles · Focus · File d'attente`**) with liquid
 * continuous capsule fusion (`Penpot Screens D07/N07 & D08/N08`).
 *
 * Invariants:
 * - Equal `1/3` grid columns so **`Focus` stays optically centered directly beneath `Pause`**.
 * - When `Focus` is active alongside `Paroles` or `File d'attente`, the background highlight
 *   morphs smoothly (`cubic-bezier(0.32, 0.72, 0, 1)`) into one seamless `2/3` fused capsule.
 */
private val SeaowLiquidPillEasing = CubicBezierEasing(0.32f, 0.72f, 0f, 1f)

@Composable
fun FusedNowPlayingPill(
    activeSideTab: FusedPillTab?,
    focusActive: Boolean,
    onToggleLyrics: () -> Unit,
    onToggleFocus: () -> Unit,
    onToggleQueue: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val geometry = SeaowTypography.computeFusedPillCapsule(
        activeSideTab = activeSideTab,
        focusActive = focusActive
    )

    val animatedStart by animateFloatAsState(
        targetValue = geometry.startFraction,
        animationSpec = tween(durationMillis = 320, easing = SeaowLiquidPillEasing),
        label = "fusedCapsuleStart"
    )
    val animatedWidth by animateFloatAsState(
        targetValue = geometry.widthFraction,
        animationSpec = tween(durationMillis = 320, easing = SeaowLiquidPillEasing),
        label = "fusedCapsuleWidth"
    )
    val animatedAlpha by animateFloatAsState(
        targetValue = if (geometry.visible) 1f else 0f,
        animationSpec = tween(durationMillis = 220, easing = SeaowLiquidPillEasing),
        label = "fusedCapsuleAlpha"
    )

    val outerShape = RoundedCornerShape(29.dp)
    val innerCapsuleShape = RoundedCornerShape(25.dp)

    Box(
        modifier = modifier.fillMaxWidth(),
        contentAlignment = Alignment.Center
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .widthIn(max = 318.dp)
                .fillMaxWidth()
                .height(SeaowTypography.FUSED_PILL_HEIGHT_DP.dp)
                .clip(outerShape)
                .background(palette.navCapsuleBackground.toComposeColor())
                .border(1.dp, palette.navCapsuleRim.toComposeColor(), outerShape)
                .padding(4.dp)
        ) {
            val innerWidth: Dp = maxWidth

            if (animatedAlpha > 0.01f) {
                Box(
                    modifier = Modifier
                        .offset(x = innerWidth * animatedStart)
                        .width(innerWidth * animatedWidth)
                        .fillMaxHeight()
                        .alpha(animatedAlpha)
                        .clip(innerCapsuleShape)
                        .background(palette.navActivePill.toComposeColor())
                )
            }

            Row(
                modifier = Modifier.fillMaxSize(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                val lyricsSelected = activeSideTab == FusedPillTab.LYRICS
                val queueSelected = activeSideTab == FusedPillTab.QUEUE

                PillTabItem(
                    label = "Paroles",
                    selected = lyricsSelected,
                    accentActive = false,
                    onClick = onToggleLyrics,
                    modifier = Modifier.weight(1f)
                ) { tint ->
                    LyricsMicGlyph(tint = tint)
                }

                PillTabItem(
                    label = "Focus",
                    selected = focusActive,
                    accentActive = focusActive,
                    onClick = onToggleFocus,
                    modifier = Modifier.weight(1f)
                ) { tint ->
                    FocusCrosshairGlyph(tint = tint)
                }

                PillTabItem(
                    label = "File d'attente",
                    selected = queueSelected,
                    accentActive = false,
                    onClick = onToggleQueue,
                    modifier = Modifier.weight(1f)
                ) { tint ->
                    QueueStackGlyph(tint = tint)
                }
            }
        }
    }
}

@Composable
private fun PillTabItem(
    label: String,
    selected: Boolean,
    accentActive: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: @Composable (Color) -> Unit
) {
    val palette = SeaowTheme.palette
    val ink = when {
        accentActive -> palette.accentCrimson.toComposeColor()
        selected -> palette.inkPrimary.toComposeColor()
        else -> palette.inkMuted.toComposeColor()
    }

    Column(
        modifier = modifier
            .fillMaxHeight()
            .clip(RoundedCornerShape(25.dp))
            .clickable(role = Role.Tab, onClick = onClick)
            .padding(horizontal = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically)
    ) {
        icon(ink)
        Text(
            text = label,
            fontFamily = SeaowInterFontFamily,
            fontSize = SeaowTypography.PillTabLabel.fontSizeSp.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            color = ink,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}

@Composable
private fun LyricsMicGlyph(tint: Color) {
    Canvas(modifier = Modifier.size(18.dp)) {
        val s = size.minDimension / 24f
        val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round)
        drawCircle(tint, radius = 3.6f * s, center = Offset(12f * s, 7.5f * s), style = stroke)
        drawLine(tint, Offset(12f * s, 11.2f * s), Offset(12f * s, 19.5f * s), 2.0f * s, StrokeCap.Round)
        drawLine(tint, Offset(8.5f * s, 19.5f * s), Offset(15.5f * s, 19.5f * s), 2.0f * s, StrokeCap.Round)
    }
}

@Composable
private fun FocusCrosshairGlyph(tint: Color) {
    Canvas(modifier = Modifier.size(18.dp)) {
        val s = size.minDimension / 24f
        val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round)
        drawCircle(tint, radius = 6.8f * s, center = Offset(12f * s, 12f * s), style = stroke)
        drawCircle(tint, radius = 2.1f * s, center = Offset(12f * s, 12f * s))
        drawLine(tint, Offset(12f * s, 2.5f * s), Offset(12f * s, 5.2f * s), 2.0f * s, StrokeCap.Round)
        drawLine(tint, Offset(12f * s, 18.8f * s), Offset(12f * s, 21.5f * s), 2.0f * s, StrokeCap.Round)
        drawLine(tint, Offset(2.5f * s, 12f * s), Offset(5.2f * s, 12f * s), 2.0f * s, StrokeCap.Round)
        drawLine(tint, Offset(18.8f * s, 12f * s), Offset(21.5f * s, 12f * s), 2.0f * s, StrokeCap.Round)
    }
}

@Composable
private fun QueueStackGlyph(tint: Color) {
    Canvas(modifier = Modifier.size(18.dp)) {
        val s = size.minDimension / 24f
        val w = 2.1f * s
        drawLine(tint, Offset(4f * s, 6.5f * s), Offset(20f * s, 6.5f * s), w, StrokeCap.Round)
        drawLine(tint, Offset(4f * s, 12f * s), Offset(20f * s, 12f * s), w, StrokeCap.Round)
        drawLine(tint, Offset(4f * s, 17.5f * s), Offset(14.5f * s, 17.5f * s), w, StrokeCap.Round)
    }
}
