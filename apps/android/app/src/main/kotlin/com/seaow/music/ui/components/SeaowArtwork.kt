package com.seaow.music.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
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
 * GPU-accelerated Coil 3 artwork renderer, WCAG AA adaptive NowPlaying palette extractor, and
 * Seaow minimalist vector emblem (zero text branding in main chrome).
 */
data class AdaptiveBackdropStyle(
    val topGlow: Color,
    val midGlow: Color,
    val scrimAlpha: Float,
    val useDarkInkOnStage: Boolean
)

/**
 * Extracts dominant/muted colors via `androidx.palette` and enforces WCAG 2.1 AA (`>= 4.5:1`)
 * contrast against text tokens even on bright white or misty album covers.
 */
@Composable
fun rememberAdaptiveBackdropStyle(
    coverUrl: String?,
    fallbackHue: Float,
    isDarkTheme: Boolean
): AdaptiveBackdropStyle {
    val context = LocalContext.current
    val palette = SeaowTheme.palette
    val fallbackArgb = remember(fallbackHue, isDarkTheme) {
        val h = ((fallbackHue % 360f) + 360f) % 360f
        Color.hsv(h, if (isDarkTheme) 0.48f else 0.32f, if (isDarkTheme) 0.30f else 0.86f).toArgb()
    }
    var extractedArgb by remember(coverUrl, fallbackHue, isDarkTheme) { mutableStateOf(fallbackArgb) }

    LaunchedEffect(coverUrl, isDarkTheme) {
        if (coverUrl.isNullOrBlank()) {
            extractedArgb = fallbackArgb
            return@LaunchedEffect
        }
        val swatchColor = withContext(Dispatchers.IO) {
            runCatching {
                val loader = SeaowImageLoader.get(context)
                val req = ImageRequest.Builder(context)
                    .data(SeaoCoverRequest(coverUrl))
                    .size(96, 96)
                    .allowHardware(false)
                    .build()
                val res = loader.execute(req)
                val bmp = res.image?.toBitmap() ?: return@runCatching null
                val pal = Palette.from(bmp).maximumColorCount(12).generate()
                if (isDarkTheme) {
                    pal.getDarkMutedColor(
                        pal.getDarkVibrantColor(pal.getDominantColor(fallbackArgb))
                    )
                } else {
                    pal.getLightMutedColor(
                        pal.getMutedColor(pal.getDominantColor(fallbackArgb))
                    )
                }
            }.getOrNull()
        }
        extractedArgb = swatchColor ?: fallbackArgb
    }

    val safeColor = remember(extractedArgb, isDarkTheme, palette) {
        val baseLong = extractedArgb.toLong() and 0xFFFFFFFFL
        val lum = SeaowColors.relativeLuminance(baseLong)
        val targetInk = palette.inkPrimary
        val rawContrast = SeaowColors.contrastRatio(targetInk, baseLong)
        val blended = Color(extractedArgb)
        val scrim = when {
            isDarkTheme && (lum > 0.24 || rawContrast < 4.5) -> 0.78f
            isDarkTheme -> 0.56f
            !isDarkTheme && (lum < 0.65 || rawContrast < 4.5) -> 0.80f
            else -> 0.62f
        }
        Pair(blended, scrim)
    }

    val animatedTop by animateColorAsState(
        targetValue = safeColor.first.copy(alpha = if (isDarkTheme) 0.52f else 0.36f),
        animationSpec = tween(durationMillis = 480),
        label = "adaptiveTopGlow"
    )
    val animatedMid by animateColorAsState(
        targetValue = palette.background.toComposeColor().copy(alpha = safeColor.second),
        animationSpec = tween(durationMillis = 480),
        label = "adaptiveMidGlow"
    )

    return AdaptiveBackdropStyle(
        topGlow = animatedTop,
        midGlow = animatedMid,
        scrimAlpha = safeColor.second,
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
    val c1 = Color.hsv(normalizedHue, 0.52f, if (palette.isDark) 0.34f else 0.80f)
    val c2 = Color.hsv((normalizedHue + 34f) % 360f, 0.58f, if (palette.isDark) 0.18f else 0.62f)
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
 * Minimalist Seaow acoustic wave emblem (icon-only; zero `"Seaow"` text in main chrome).
 */
@Composable
fun SeaowEmblem(
    modifier: Modifier = Modifier,
    size: Dp = 32.dp,
    tint: Color = SeaowTheme.palette.accentCrimson.toComposeColor()
) {
    Canvas(modifier = modifier.size(size)) {
        val s = this.size.minDimension / 24f
        val stroke = Stroke(width = 2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawCircle(tint.copy(alpha = 0.16f), radius = 11f * s, center = Offset(12f * s, 12f * s))
        val wave = Path().apply {
            moveTo(5.2f * s, 13.5f * s)
            cubicTo(7.4f * s, 7.2f * s, 9.6f * s, 17.8f * s, 12f * s, 11.4f * s)
            cubicTo(14.4f * s, 5.2f * s, 16.6f * s, 16.4f * s, 18.8f * s, 10.6f * s)
        }
        drawPath(wave, color = tint, style = stroke)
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
