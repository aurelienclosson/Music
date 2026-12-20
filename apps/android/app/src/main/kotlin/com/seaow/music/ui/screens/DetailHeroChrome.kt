package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.ui.components.AdaptiveNowPlayingPalette
import com.seaow.music.ui.components.SeaowArtworkImage

/**
 * Shared 22h full-bleed `1:1` square `1080p` HD hero stage, frosted floating overlay pills,
 * `46.dp` triptych circle buttons, and bottom-sheet action items for [CollectionDetailScreen]
 * and [ArtistDetailScreen].
 */
@Composable
internal fun DetailFullBleedSquareArtwork(
    coverUrl: String?,
    hue: Float,
    title: String,
    aura: AdaptiveNowPlayingPalette,
    isDark: Boolean,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val topVeilColors = remember(isDark, aura.isLightTop) {
        if (isDark) {
            if (aura.isLightTop) {
                listOf(Color(0xB80D0A09), Color(0x5C0D0A09), Color.Transparent)
            } else {
                listOf(Color(0x730D0A09), Color(0x290D0A09), Color.Transparent)
            }
        } else {
            if (!aura.isLightTop) {
                listOf(Color(0xA8FFF8F4), Color(0x45FFF8F4), Color.Transparent)
            } else {
                listOf(Color(0x70FFF8F4), Color(0x24FFF8F4), Color.Transparent)
            }
        }
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(1f)
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Black,
                            0.54f to Color.Black,
                            0.82f to Color.Black.copy(alpha = 0.46f),
                            1.0f to Color.Transparent
                        ),
                        blendMode = BlendMode.DstIn
                    )
                }
        ) {
            SeaowArtworkImage(
                coverUrl = coverUrl,
                hue = hue,
                contentDescription = title,
                cornerRadiusDp = 0,
                targetPx = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(124.dp)
                .align(Alignment.TopCenter)
                .background(Brush.verticalGradient(topVeilColors))
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0.0f to Color.Transparent,
                        0.44f to Color.Transparent,
                        0.76f to aura.lowerStageColor.copy(alpha = 0.68f),
                        1.0f to colorScheme.background.copy(alpha = 0.92f)
                    )
                )
        )
    }
}

@Composable
internal fun DetailFloatingOverlayCircle(
    onClick: () -> Unit,
    backgroundColor: Color,
    borderColor: Color,
    content: @Composable () -> Unit
) {
    Box(
        modifier = Modifier
            .size(42.dp)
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
internal fun DetailTriptychCircleButton(
    enabled: Boolean,
    onClick: () -> Unit,
    content: @Composable () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    Box(
        modifier = Modifier
            .size(46.dp)
            .clip(CircleShape)
            .background(colorScheme.surfaceContainerHigh.copy(alpha = if (enabled) 0.88f else 0.42f))
            .border(1.dp, colorScheme.outlineVariant.copy(alpha = 0.55f), CircleShape)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center
    ) {
        content()
    }
}

@Composable
internal fun CollectionSheetActionItem(
    label: String,
    textColor: Color = MaterialTheme.colorScheme.onSurface,
    onClick: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    ListItem(
        headlineContent = {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = textColor
            )
        },
        colors = ListItemDefaults.colors(containerColor = colorScheme.surfaceContainer),
        modifier = Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.large)
            .clickable(role = Role.Button, onClick = onClick)
    )
}

internal fun formatCollectionDuration(totalSeconds: Long): String? {
    if (totalSeconds <= 0L) return null
    val totalMinutes = (totalSeconds / 60L).coerceAtLeast(1L)
    val hours = totalMinutes / 60L
    val mins = totalMinutes % 60L
    return if (hours > 0L) "${hours} h ${mins} min" else "${mins} min"
}
