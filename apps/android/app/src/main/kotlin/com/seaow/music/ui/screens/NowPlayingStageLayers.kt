package com.seaow.music.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.theme.SeaowExpressiveMotion
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.ui.components.AdaptiveNowPlayingPalette
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import kotlin.math.abs

/**
 * Immersive Planes 0, 1, and 2 for [NowPlayingScreen] (1:1 `NowPlayingMobilePortrait.svelte`):
 * - Plane 0 ([NowPlayingFourZoneCoverAura]): Full-screen 4-zone WCAG 2.1 AA cover aura.
 * - Plane 1 ([NowPlayingFullBleedCoverStage]): Edge-to-edge top `62%` `1080p` HD cover stage
 *   (`top = 0, left = 0, right = 0`) with horizontal swipe-to-skip, top WCAG header veil, and
 *   multi-stop bottom gradient dissolve ("zéro cassure").
 * - Plane 2 ([NowPlayingFloatingHeader]): Floating translucent header with `statusBarsPadding()`
 *   (`40.dp` `[ ⌄ ]` circle, frosted `38.dp` `CircleShape` `[ Titre | Clip ]` capsule, `[ ↓✓ ]`, `[ ··· ]`).
 */
@Composable
internal fun NowPlayingFourZoneCoverAura(
    coverUrl: String?,
    hue: Float,
    aura: AdaptiveNowPlayingPalette,
    isDark: Boolean
) {
    if (!coverUrl.isNullOrBlank()) {
        SeaowArtworkImage(
            coverUrl = coverUrl,
            hue = hue,
            contentDescription = null,
            cornerRadiusDp = 0,
            targetPx = 512,
            modifier = Modifier
                .fillMaxSize()
                .blur(56.dp)
                .alpha(if (isDark) 0.28f else 0.18f)
        )
    }
    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.topLeftGlow, Color.Transparent),
                center = Offset(w * 0.16f, h * 0.14f),
                radius = w * 0.95f
            )
        )
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.topRightGlow, Color.Transparent),
                center = Offset(w * 0.86f, h * 0.24f),
                radius = w * 0.90f
            )
        )
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.bottomGlow, Color.Transparent),
                center = Offset(w * 0.50f, h * 0.48f),
                radius = w * 0.92f
            )
        )
        drawRect(
            brush = Brush.verticalGradient(
                0.0f to aura.lowerStageColor.copy(alpha = if (isDark) 0.16f else 0.26f),
                0.36f to aura.midScrim,
                0.58f to aura.lowerStageColor,
                1.0f to aura.lowerStageColor
            )
        )
    }
}

@Composable
internal fun NowPlayingFullBleedCoverStage(
    track: NativePlayerTrack,
    aura: AdaptiveNowPlayingPalette,
    isDark: Boolean,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    modifier: Modifier = Modifier
) {
    val density = LocalDensity.current
    val swipeThresholdPx = with(density) { 64.dp.toPx() }
    var rawDragX by remember(track.id) { mutableFloatStateOf(0f) }
    val animatedDragX by animateFloatAsState(
        targetValue = rawDragX,
        animationSpec = SeaowExpressiveMotion.spatialSpring(),
        label = "nowPlayingCoverSwipeX"
    )

    val topVeilColors = remember(isDark, aura.isLightTop, aura.lowerStageColor) {
        if (isDark) {
            if (aura.isLightTop) {
                listOf(Color(0xBD0D0A09), Color(0x6B0D0A09), Color.Transparent)
            } else {
                listOf(Color(0x780D0A09), Color(0x300D0A09), Color.Transparent)
            }
        } else {
            if (!aura.isLightTop) {
                listOf(Color(0xADFFF8F4), Color(0x4DFFF8F4), Color.Transparent)
            } else {
                listOf(Color(0x78FFF8F4), Color(0x28FFF8F4), Color.Transparent)
            }
        }
    }

    Box(
        modifier = modifier
            .pointerInput(track.id) {
                detectHorizontalDragGestures(
                    onDragEnd = {
                        when {
                            rawDragX <= -swipeThresholdPx -> onSkipNext()
                            rawDragX >= swipeThresholdPx -> onSkipPrevious()
                        }
                        rawDragX = 0f
                    },
                    onDragCancel = { rawDragX = 0f },
                    onHorizontalDrag = { change, dragAmount ->
                        change.consume()
                        rawDragX = (rawDragX + dragAmount).coerceIn(-360f, 360f)
                    }
                )
            }
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    compositingStrategy = CompositingStrategy.Offscreen
                    translationX = animatedDragX * 0.42f
                    alpha = (1f - abs(animatedDragX) / 820f).coerceIn(0.52f, 1f)
                }
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Black,
                            0.46f to Color.Black,
                            0.76f to Color.Black.copy(alpha = 0.50f),
                            0.92f to Color.Black.copy(alpha = 0.14f),
                            1.0f to Color.Transparent
                        ),
                        blendMode = BlendMode.DstIn
                    )
                }
        ) {
            SeaowArtworkImage(
                coverUrl = track.cover,
                hue = track.hue,
                contentDescription = track.title,
                cornerRadiusDp = 0,
                targetPx = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(132.dp)
                .align(Alignment.TopCenter)
                .background(Brush.verticalGradient(topVeilColors))
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.Transparent,
                        0.42f to Color.Transparent,
                        0.64f to aura.lowerStageColor.copy(alpha = 0.40f),
                        0.82f to aura.lowerStageColor.copy(alpha = 0.78f),
                        1.0f to aura.lowerStageColor
                    )
                )
        )
    }
}

@Composable
internal fun NowPlayingFloatingHeader(
    track: NativePlayerTrack,
    showClipToggle: Boolean,
    clipSelected: Boolean,
    aura: AdaptiveNowPlayingPalette,
    isDark: Boolean,
    onCollapse: () -> Unit,
    onSelectClip: (Boolean) -> Unit,
    onToggleDownload: () -> Unit,
    onOpenOverflow: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val pillBg = when {
        isDark && aura.isLightTop -> Color(0xBD161210)
        isDark -> Color(0x8A1D1815)
        !aura.isLightTop -> Color(0xE0FFF8F4)
        else -> Color(0xCCFFF8F4)
    }
    val pillBorder = if (isDark) Color.White.copy(alpha = 0.18f) else Color(0x26211A16)
    val pillInk = colorScheme.onSurface

    Row(
        modifier = modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 12.dp, vertical = 6.dp)
            .height(48.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(modifier = Modifier.width(96.dp), contentAlignment = Alignment.CenterStart) {
            FrostedHeaderCircleButton(
                onClick = onCollapse,
                backgroundColor = pillBg,
                borderColor = pillBorder
            ) {
                SeaowIcons.ChevronDown(size = 20.dp, tint = pillInk)
            }
        }

        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.Center) {
            if (showClipToggle) {
                NowPlayingGlassModeCapsule(
                    clipSelected = clipSelected,
                    isDark = isDark,
                    pillBg = pillBg,
                    pillBorder = pillBorder,
                    pillInk = pillInk,
                    onSelectClip = onSelectClip
                )
            }
        }

        Row(
            modifier = Modifier.width(96.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
            verticalAlignment = Alignment.CenterVertically
        ) {
            FrostedHeaderCircleButton(
                onClick = onToggleDownload,
                backgroundColor = pillBg,
                borderColor = pillBorder
            ) {
                if (track.isDownloadedOffline) {
                    SeaowIcons.DownloadDone(size = 19.dp)
                } else {
                    SeaowIcons.DownloadIdle(size = 19.dp, tint = pillInk)
                }
            }
            FrostedHeaderCircleButton(
                onClick = onOpenOverflow,
                backgroundColor = pillBg,
                borderColor = pillBorder
            ) {
                SeaowIcons.MoreHorizontal(size = 19.dp, tint = pillInk)
            }
        }
    }
}

@Composable
private fun FrostedHeaderCircleButton(
    onClick: () -> Unit,
    backgroundColor: Color,
    borderColor: Color,
    content: @Composable () -> Unit
) {
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(backgroundColor)
            .border(1.dp, borderColor, CircleShape)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        content()
    }
}

@Composable
private fun NowPlayingGlassModeCapsule(
    clipSelected: Boolean,
    isDark: Boolean,
    pillBg: Color,
    pillBorder: Color,
    pillInk: Color,
    onSelectClip: (Boolean) -> Unit
) {
    val activeHalfBg = if (isDark) Color.White.copy(alpha = 0.20f) else Color.White
    val activeHalfBorder = if (isDark) Color.White.copy(alpha = 0.28f) else Color(0x22211A16)

    Row(
        modifier = Modifier
            .height(38.dp)
            .clip(CircleShape)
            .background(pillBg)
            .border(1.dp, pillBorder, CircleShape)
            .padding(2.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        listOf(false to "Titre", true to "Clip").forEach { (isClip, label) ->
            val selected = clipSelected == isClip
            val halfBg by animateColorAsState(
                targetValue = if (selected) activeHalfBg else Color.Transparent,
                animationSpec = SeaowExpressiveMotion.effectsSpring(),
                label = "modeCapsuleHalfBg"
            )
            Box(
                modifier = Modifier
                    .height(34.dp)
                    .clip(CircleShape)
                    .background(halfBg)
                    .then(
                        if (selected) Modifier.border(1.dp, activeHalfBorder, CircleShape) else Modifier
                    )
                    .clickable(role = Role.Tab) { onSelectClip(isClip) }
                    .padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = label,
                    fontFamily = SeaowFontFamily,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = if (selected) pillInk else pillInk.copy(alpha = 0.82f),
                    maxLines = 1
                )
            }
        }
    }
}
