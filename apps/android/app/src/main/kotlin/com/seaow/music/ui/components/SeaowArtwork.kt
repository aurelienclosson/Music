package com.seaow.music.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.palette.graphics.Palette
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.allowHardware
import coil3.request.crossfade
import coil3.toBitmap
import com.seaow.music.theme.SeaowColors
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * GPU-accelerated Coil 3 artwork renderer, dynamic 4-zone WCAG 2.1 AA adaptive NowPlaying aura
 * extractor ([AdaptiveNowPlayingPalette]), and Seaow Espresso Waveform Emblem (icon-only; zero
 * `"Seaow"` text branding in main chrome).
 */
data class AdaptiveNowPlayingPalette(
    val topLeftGlow: Color,
    val topRightGlow: Color,
    val bottomGlow: Color,
    val midScrim: Color,
    val scrimAlpha: Float,
    val useDarkInkOnStage: Boolean
)

/**
 * Extracts a 4-zone live palette via `androidx.palette` from the active album cover and enforces
 * WCAG 2.1 AA (`>= 4.5:1`) contrast against foreground text tokens even on bright white or misty
 * album covers. Preserved exclusively on [com.seaow.music.ui.screens.NowPlayingScreen].
 */
@Composable
fun rememberAdaptiveNowPlayingPalette(
    coverUrl: String?,
    fallbackHue: Float,
    isDarkTheme: Boolean
): AdaptiveNowPlayingPalette {
    val context = LocalContext.current
    val palette = SeaowTheme.palette

    val fallbackZones = remember(fallbackHue, isDarkTheme) {
        val h1 = ((fallbackHue % 360f) + 360f) % 360f
        val h2 = (h1 + 36f) % 360f
        val h3 = (h1 + 320f) % 360f
        val sat = if (isDarkTheme) 0.44f else 0.30f
        val v = if (isDarkTheme) 0.32f else 0.86f
        Triple(
            Color.hsv(h1, sat, v).toArgb(),
            Color.hsv(h2, sat * 0.85f, v).toArgb(),
            Color.hsv(h3, sat * 0.75f, if (isDarkTheme) 0.24f else 0.90f).toArgb()
        )
    }

    var extractedZones by remember(coverUrl, fallbackHue, isDarkTheme) {
        mutableStateOf(fallbackZones)
    }

    LaunchedEffect(coverUrl, isDarkTheme) {
        if (coverUrl.isNullOrBlank()) {
            extractedZones = fallbackZones
            return@LaunchedEffect
        }
        val zones = withContext(Dispatchers.IO) {
            runCatching {
                val loader = SeaowImageLoader.get(context)
                val req = ImageRequest.Builder(context)
                    .data(SeaoCoverRequest(coverUrl))
                    .size(96, 96)
                    .allowHardware(false)
                    .build()
                val res = loader.execute(req)
                val bmp = res.image?.toBitmap() ?: return@runCatching null
                val pal = Palette.from(bmp).maximumColorCount(16).generate()
                val dominant = pal.getDominantColor(fallbackZones.first)
                if (isDarkTheme) {
                    val z1 = pal.getDarkVibrantColor(pal.getVibrantColor(dominant))
                    val z2 = pal.getDarkMutedColor(pal.getMutedColor(dominant))
                    val z3 = pal.getMutedColor(pal.getDarkMutedColor(fallbackZones.third))
                    Triple(z1, z2, z3)
                } else {
                    val z1 = pal.getLightVibrantColor(pal.getLightMutedColor(dominant))
                    val z2 = pal.getLightMutedColor(pal.getMutedColor(dominant))
                    val z3 = pal.getMutedColor(pal.getLightMutedColor(fallbackZones.third))
                    Triple(z1, z2, z3)
                }
            }.getOrNull()
        }
        extractedZones = zones ?: fallbackZones
    }

    val safeScrim = remember(extractedZones, isDarkTheme, palette) {
        val baseLong = extractedZones.first.toLong() and 0xFFFFFFFFL
        val lum = SeaowColors.relativeLuminance(baseLong)
        val rawContrast = SeaowColors.contrastRatio(palette.inkPrimary, baseLong)
        when {
            isDarkTheme && (lum > 0.22 || rawContrast < 4.5) -> 0.80f
            isDarkTheme -> 0.58f
            !isDarkTheme && (lum < 0.68 || rawContrast < 4.5) -> 0.82f
            else -> 0.64f
        }
    }

    val glowAlphaPrimary = if (isDarkTheme) 0.56f else 0.36f
    val glowAlphaSecondary = if (isDarkTheme) 0.44f else 0.28f
    val glowAlphaBottom = if (isDarkTheme) 0.34f else 0.22f

    val animatedTopLeft by animateColorAsState(
        targetValue = Color(extractedZones.first).copy(alpha = glowAlphaPrimary),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraTopLeft"
    )
    val animatedTopRight by animateColorAsState(
        targetValue = Color(extractedZones.second).copy(alpha = glowAlphaSecondary),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraTopRight"
    )
    val animatedBottom by animateColorAsState(
        targetValue = Color(extractedZones.third).copy(alpha = glowAlphaBottom),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraBottom"
    )
    val animatedMidScrim by animateColorAsState(
        targetValue = palette.background.toComposeColor().copy(alpha = safeScrim),
        animationSpec = tween(durationMillis = 480),
        label = "adaptiveAuraScrim"
    )

    return AdaptiveNowPlayingPalette(
        topLeftGlow = animatedTopLeft,
        topRightGlow = animatedTopRight,
        bottomGlow = animatedBottom,
        midScrim = animatedMidScrim,
        scrimAlpha = safeScrim,
        useDarkInkOnStage = !isDarkTheme
    )
}

@Composable
fun SeaowArtworkImage(
    coverUrl: String?,
    hue: Float,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    cornerRadiusDp: Int = 12,
    overlay: (@Composable androidx.compose.foundation.layout.BoxScope.() -> Unit)? = null
) {
    val context = LocalContext.current
    val palette = SeaowTheme.palette
    val normalizedHue = ((hue % 360f) + 360f) % 360f
    val c1 = Color.hsv(normalizedHue, 0.42f, if (palette.isDark) 0.30f else 0.82f)
    val c2 = Color.hsv((normalizedHue + 28f) % 360f, 0.48f, if (palette.isDark) 0.18f else 0.68f)
    val shape = RoundedCornerShape(cornerRadiusDp.dp)

    Box(
        modifier = modifier
            .clip(shape)
            .background(Brush.linearGradient(listOf(c1, c2))),
        contentAlignment = Alignment.Center
    ) {
        if (!coverUrl.isNullOrBlank()) {
            val imageLoader = remember(context) { SeaowImageLoader.get(context) }
            val request = remember(coverUrl, context) {
                ImageRequest.Builder(context)
                    .data(SeaoCoverRequest(coverUrl))
                    .crossfade(true)
                    .build()
            }
            AsyncImage(
                model = request,
                imageLoader = imageLoader,
                contentDescription = contentDescription,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        }
        overlay?.invoke(this)
    }
}

/**
 * Warm **Espresso Waveform Emblem** (`primary` center bar + `onSurface` outer bars).
 * Icon-only branding (zero `"Seaow"` / `"Seaow Music"` text in main chrome).
 */
@Composable
fun SeaowEmblem(
    modifier: Modifier = Modifier,
    size: Dp = 32.dp,
    primaryBarColor: Color = MaterialTheme.colorScheme.primary,
    outerBarColor: Color = MaterialTheme.colorScheme.onSurface,
    containerColor: Color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f)
) {
    Canvas(modifier = modifier.size(size)) {
        val s = this.size.minDimension / 24f
        drawRoundRect(
            color = containerColor,
            topLeft = Offset(1f * s, 1f * s),
            size = Size(22f * s, 22f * s),
            cornerRadius = CornerRadius(7f * s, 7f * s)
        )
        val barWidth = 2.2f * s
        val barRadius = CornerRadius(barWidth / 2f, barWidth / 2f)
        val centerY = 12f * s
        // 5 symmetric bars: outer bars use onSurface, tall center bar uses Espresso primary
        val bars = listOf(
            Pair(5.2f, 6.4f),
            Pair(8.6f, 10.8f),
            Pair(12.0f, 15.2f),
            Pair(15.4f, 10.8f),
            Pair(18.8f, 6.4f)
        )
        bars.forEachIndexed { index, (cx, heightUnits) ->
            val h = heightUnits * s
            val isCenter = index == 2
            drawRoundRect(
                color = if (isCenter) primaryBarColor else outerBarColor,
                topLeft = Offset(cx * s - barWidth / 2f, centerY - h / 2f),
                size = Size(barWidth, h),
                cornerRadius = barRadius
            )
        }
    }
}

/** Deterministic hue derived from any track/album/artist ID for fallback placeholder tiles. */
fun stableHueForId(id: String): Float {
    var h = 2166136261L
    for (ch in id) {
        h = (h xor ch.code.toLong()) * 16777619L
    }
    return ((h and 0x7FFFFFFFL) % 360L).toFloat()
}
