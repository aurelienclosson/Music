package com.seaow.music.ui.components

import android.graphics.Bitmap
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.palette.graphics.Palette
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.allowHardware
import coil3.request.crossfade
import coil3.toBitmap
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.theme.SeaowColors
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Upgrades `googleusercontent.com`, `ggpht.com`, and `ytimg.com` artwork URLs to canonical FIFE
 * sizing (`=w544-h544-l90-rj` by default for heroes/now-playing, `256` for list/card thumbnails).
 */
fun upgradeCoverUrlHiRes(url: String?, targetPx: Int = AndroidArtworkPolicy.HERO_ARTWORK_DIMENSION): String? =
    AndroidArtworkPolicy.upgradeCoverUrlHiRes(url, targetPx)

/**
 * GPU-accelerated Coil 3 artwork renderer, dynamic 4-zone WCAG 2.1 AA adaptive cover aura
 * extractor ([AdaptiveNowPlayingPalette]), borderless 22h catalog cover tile
 * ([SeaowCatalogCoverTile]), and Espresso Waveform Emblem ([SeaowEmblem]).
 */
data class AdaptiveNowPlayingPalette(
    val topLeftGlow: Color,
    val topRightGlow: Color,
    val bottomGlow: Color,
    val midScrim: Color,
    val lowerStageColor: Color,
    val scrimAlpha: Float,
    val isLightTop: Boolean,
    val isLightBottom: Boolean,
    val useDarkInkOnStage: Boolean
)

private data class ExtractedCoverZones(
    val z1: Int,
    val z2: Int,
    val z3: Int,
    val isLightTop: Boolean,
    val isLightBottom: Boolean
)

/**
 * Extracts a 4-zone live palette + top/bottom WCAG zone luminance from the active cover and
 * computes an opaque cover-tinted [AdaptiveNowPlayingPalette.lowerStageColor] guaranteed to meet
 * WCAG 2.1 AA (`>= 4.5:1`) contrast against foreground text tokens.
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
        ExtractedCoverZones(
            z1 = Color.hsv(h1, sat, v).toArgb(),
            z2 = Color.hsv(h2, sat * 0.85f, v).toArgb(),
            z3 = Color.hsv(h3, sat * 0.75f, if (isDarkTheme) 0.26f else 0.90f).toArgb(),
            isLightTop = !isDarkTheme,
            isLightBottom = !isDarkTheme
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
                    .data(SeaoCoverRequest(coverUrl, targetPx = AndroidArtworkPolicy.LIST_ARTWORK_DIMENSION))
                    .size(96, 96)
                    .allowHardware(false)
                    .build()
                val res = loader.execute(req)
                val bmp = res.image?.toBitmap() ?: return@runCatching null
                val topLum = sampleStripLuminance(bmp, startFraction = 0f, endFraction = 0.24f)
                val bottomLum = sampleStripLuminance(bmp, startFraction = 0.72f, endFraction = 1f)
                val pal = Palette.from(bmp).maximumColorCount(16).generate()
                val dominant = pal.getDominantColor(fallbackZones.z1)
                if (isDarkTheme) {
                    val z1 = pal.getDarkVibrantColor(pal.getVibrantColor(dominant))
                    val z2 = pal.getDarkMutedColor(pal.getMutedColor(dominant))
                    val z3 = pal.getVibrantColor(pal.getDarkVibrantColor(dominant))
                    ExtractedCoverZones(
                        z1 = z1,
                        z2 = z2,
                        z3 = z3,
                        isLightTop = topLum >= 0.36,
                        isLightBottom = bottomLum >= 0.38
                    )
                } else {
                    val z1 = pal.getLightVibrantColor(pal.getLightMutedColor(dominant))
                    val z2 = pal.getLightMutedColor(pal.getMutedColor(dominant))
                    val z3 = pal.getMutedColor(pal.getLightVibrantColor(dominant))
                    ExtractedCoverZones(
                        z1 = z1,
                        z2 = z2,
                        z3 = z3,
                        isLightTop = topLum >= 0.48,
                        isLightBottom = bottomLum >= 0.50
                    )
                }
            }.getOrNull()
        }
        extractedZones = zones ?: fallbackZones
    }

    val safeScrim = remember(extractedZones, isDarkTheme, palette) {
        val baseLong = extractedZones.z1.toLong() and 0xFFFFFFFFL
        val lum = SeaowColors.relativeLuminance(baseLong)
        val rawContrast = SeaowColors.contrastRatio(palette.inkPrimary, baseLong)
        when {
            isDarkTheme && (extractedZones.isLightBottom || lum > 0.22 || rawContrast < 4.5) -> 0.80f
            isDarkTheme -> 0.58f
            !isDarkTheme && (!extractedZones.isLightBottom || lum < 0.68 || rawContrast < 4.5) -> 0.82f
            else -> 0.64f
        }
    }

    val targetLowerStage = remember(extractedZones, isDarkTheme, palette) {
        blendWcagSafeStageColor(
            accentArgb = extractedZones.z3,
            canvasArgb = palette.background,
            inkPrimaryArgb = palette.inkPrimary,
            inkSecondaryArgb = palette.inkSecondary,
            initialTintWeight = if (isDarkTheme) 0.28f else 0.16f
        )
    }

    val glowAlphaPrimary = if (isDarkTheme) 0.56f else 0.34f
    val glowAlphaSecondary = if (isDarkTheme) 0.44f else 0.26f
    val glowAlphaBottom = if (isDarkTheme) 0.38f else 0.22f

    val animatedTopLeft by animateColorAsState(
        targetValue = Color(extractedZones.z1).copy(alpha = glowAlphaPrimary),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraTopLeft"
    )
    val animatedTopRight by animateColorAsState(
        targetValue = Color(extractedZones.z2).copy(alpha = glowAlphaSecondary),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraTopRight"
    )
    val animatedBottom by animateColorAsState(
        targetValue = Color(extractedZones.z3).copy(alpha = glowAlphaBottom),
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveAuraBottom"
    )
    val animatedMidScrim by animateColorAsState(
        targetValue = palette.background.toComposeColor().copy(alpha = safeScrim),
        animationSpec = tween(durationMillis = 480),
        label = "adaptiveAuraScrim"
    )
    val animatedLowerStage by animateColorAsState(
        targetValue = targetLowerStage,
        animationSpec = tween(durationMillis = 520),
        label = "adaptiveLowerStage"
    )

    return AdaptiveNowPlayingPalette(
        topLeftGlow = animatedTopLeft,
        topRightGlow = animatedTopRight,
        bottomGlow = animatedBottom,
        midScrim = animatedMidScrim,
        lowerStageColor = animatedLowerStage,
        scrimAlpha = safeScrim,
        isLightTop = extractedZones.isLightTop,
        isLightBottom = extractedZones.isLightBottom,
        useDarkInkOnStage = !isDarkTheme
    )
}

private fun sampleStripLuminance(bitmap: Bitmap, startFraction: Float, endFraction: Float): Double {
    val w = bitmap.width
    val h = bitmap.height
    if (w <= 0 || h <= 0) return 0.2
    val yStart = (h * startFraction).toInt().coerceIn(0, h - 1)
    val yEnd = (h * endFraction).toInt().coerceIn(yStart + 1, h)
    val stepX = (w / 12).coerceAtLeast(1)
    val stepY = ((yEnd - yStart) / 6).coerceAtLeast(1)
    var sum = 0.0
    var count = 0
    var y = yStart
    while (y < yEnd) {
        var x = 0
        while (x < w) {
            val px = bitmap.getPixel(x, y).toLong() and 0xFFFFFFFFL
            sum += SeaowColors.relativeLuminance(px)
            count++
            x += stepX
        }
        y += stepY
    }
    return if (count > 0) sum / count else 0.2
}

private fun blendWcagSafeStageColor(
    accentArgb: Int,
    canvasArgb: Long,
    inkPrimaryArgb: Long,
    inkSecondaryArgb: Long,
    initialTintWeight: Float
): Color {
    val ar = (accentArgb shr 16) and 0xFF
    val ag = (accentArgb shr 8) and 0xFF
    val ab = accentArgb and 0xFF
    val cr = ((canvasArgb shr 16) and 0xFFL).toInt()
    val cg = ((canvasArgb shr 8) and 0xFFL).toInt()
    val cb = (canvasArgb and 0xFFL).toInt()

    var weight = initialTintWeight.coerceIn(0f, 0.45f)
    while (weight >= 0.02f) {
        val inv = 1f - weight
        val r = (ar * weight + cr * inv).toInt().coerceIn(0, 255)
        val g = (ag * weight + cg * inv).toInt().coerceIn(0, 255)
        val b = (ab * weight + cb * inv).toInt().coerceIn(0, 255)
        val candidate = 0xFF000000L or (r.toLong() shl 16) or (g.toLong() shl 8) or b.toLong()
        if (
            SeaowColors.meetsWcagAaNormalText(inkPrimaryArgb, candidate) &&
            SeaowColors.meetsWcagAaNormalText(inkSecondaryArgb, candidate)
        ) {
            return Color(candidate)
        }
        weight -= 0.04f
    }
    return canvasArgb.toComposeColor()
}

@Composable
fun SeaowArtworkImage(
    coverUrl: String?,
    hue: Float,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    cornerRadiusDp: Int = 12,
    targetPx: Int = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION,
    contentScale: ContentScale = ContentScale.Crop,
    overlay: (@Composable BoxScope.() -> Unit)? = null
) {
    val context = LocalContext.current
    val palette = SeaowTheme.palette
    val normalizedHue = ((hue % 360f) + 360f) % 360f
    val c1 = Color.hsv(normalizedHue, 0.42f, if (palette.isDark) 0.30f else 0.82f)
    val c2 = Color.hsv((normalizedHue + 28f) % 360f, 0.48f, if (palette.isDark) 0.18f else 0.68f)
    val shape = when {
        cornerRadiusDp <= 0 -> RectangleShape
        cornerRadiusDp >= 999 -> CircleShape
        else -> RoundedCornerShape(cornerRadiusDp.dp)
    }
    val clippedModifier = if (cornerRadiusDp <= 0) modifier else modifier.clip(shape)
    var fallbackToRaw by remember(coverUrl, targetPx) { mutableStateOf(false) }

    Box(
        modifier = clippedModifier.background(Brush.linearGradient(listOf(c1, c2))),
        contentAlignment = Alignment.Center
    ) {
        if (!coverUrl.isNullOrBlank()) {
            val imageLoader = remember(context) { SeaowImageLoader.get(context) }
            val effectivePx = if (fallbackToRaw) 0 else targetPx
            val request = remember(coverUrl, effectivePx, context) {
                ImageRequest.Builder(context)
                    .data(SeaoCoverRequest(url = coverUrl, targetPx = effectivePx))
                    .apply { if (effectivePx > 0) size(effectivePx, effectivePx) }
                    .crossfade(true)
                    .build()
            }
            AsyncImage(
                model = request,
                imageLoader = imageLoader,
                contentDescription = contentDescription,
                contentScale = contentScale,
                onError = {
                    if (!fallbackToRaw && targetPx > 0) {
                        fallbackToRaw = true
                    }
                },
                modifier = Modifier.fillMaxSize()
            )
        }
        overlay?.invoke(this)
    }
}

/**
 * Borderless 22h square cover carousel tile (`156.dp × 156.dp` default, `RoundedCornerShape(16.dp)`
 * M3 Large for albums/playlists/podcasts, `CircleShape` for artists, top-left `26.dp` frosted
 * offline-done badge, bottom-right `36.dp` round `CircleShape` quick-play overlay button, and
 * `14.sp` SemiBold title + `12.sp` `onSurfaceVariant` subtitle directly on the canvas — ZERO boxed
 * `Card` wrapper!).
 */
@Composable
fun SeaowCatalogCoverTile(
    title: String,
    subtitle: String,
    coverUrl: String?,
    hue: Float,
    isArtist: Boolean = false,
    isDownloaded: Boolean = false,
    tileSizeDp: Int = 156,
    onClick: () -> Unit,
    onQuickPlay: (() -> Unit)? = null,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val coverCornerDp = if (isArtist) 999 else 16
    val coverShape = if (isArtist) CircleShape else RoundedCornerShape(16.dp)

    Column(
        modifier = modifier
            .width(tileSizeDp.dp)
            .clip(RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick),
        horizontalAlignment = if (isArtist) Alignment.CenterHorizontally else Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Box(
            modifier = Modifier
                .size(tileSizeDp.dp)
                .clip(coverShape)
        ) {
            SeaowArtworkImage(
                coverUrl = coverUrl,
                hue = hue,
                contentDescription = title,
                cornerRadiusDp = coverCornerDp,
                targetPx = AndroidArtworkPolicy.LIST_ARTWORK_DIMENSION,
                modifier = Modifier.fillMaxSize()
            )

            if (isDownloaded) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(8.dp)
                        .size(26.dp)
                        .clip(CircleShape)
                        .background(colorScheme.background.copy(alpha = 0.90f)),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.DownloadDone(size = 15.dp)
                }
            }

            // Clean artwork without permanent play circle overlay (tap opens/plays directly).
            @Suppress("UNUSED_EXPRESSION")
            onQuickPlay
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 2.dp),
            horizontalAlignment = if (isArtist) Alignment.CenterHorizontally else Alignment.Start,
            verticalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            Text(
                text = title,
                fontFamily = SeaowFontFamily,
                fontSize = 14.sp,
                lineHeight = 18.sp,
                fontWeight = FontWeight.SemiBold,
                color = colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = if (isArtist) TextAlign.Center else TextAlign.Start
            )
            if (subtitle.isNotBlank()) {
                Text(
                    text = subtitle,
                    fontFamily = SeaowFontFamily,
                    fontSize = 12.sp,
                    lineHeight = 16.sp,
                    fontWeight = FontWeight.Normal,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = if (isArtist) TextAlign.Center else TextAlign.Start
                )
            }
        }
    }
}

/** Channel-specific color triad for [SeaowEmblem] (`release`, `beta`, `nightly`). */
data class SeaowEmblemColors(
    val container: Color,
    val primaryBar: Color,
    val outerBar: Color
)

/**
 * Resolves channel-specific emblem colors:
 * - `release`: **Espresso Dark** (warm coffee ground + terracotta/caramel waveform)
 * - `beta`: **Crema Light** (warm ivory container + deep roasted espresso bars)
 * - `nightly`: **Cold Brew Midnight** (deep indigo-slate `#111622` + cool ice `#8FB8FF` center bar)
 */
fun seaowEmblemColorsForChannel(channel: String): SeaowEmblemColors = when (channel.trim().lowercase()) {
    "beta" -> SeaowEmblemColors(
        container = Color(0xFFF6ECE2),
        primaryBar = Color(0xFFB55D2B),
        outerBar = Color(0xFF2B211C)
    )
    "nightly" -> SeaowEmblemColors(
        container = Color(0xFF111622),
        primaryBar = Color(0xFF8FB8FF),
        outerBar = Color(0xFFE6EEFF)
    )
    else -> SeaowEmblemColors(
        container = Color(0xFF1E1714),
        primaryBar = Color(0xFFE39B6D),
        outerBar = Color(0xFFF5EAE0)
    )
}

/**
 * Warm **Espresso Waveform Emblem** (`primary` center bar + `onSurface` outer bars).
 * Icon-only branding (zero `"Seaow"` / `"Seaow Music"` text in main chrome).
 * When [channel] is provided, renders the channel's signature palette (`release`/`beta`/`nightly`).
 */
@Composable
fun SeaowEmblem(
    modifier: Modifier = Modifier,
    size: Dp = 32.dp,
    channel: String? = null,
    primaryBarColor: Color = MaterialTheme.colorScheme.primary,
    outerBarColor: Color = MaterialTheme.colorScheme.onSurface,
    containerColor: Color = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f)
) {
    val resolved = channel?.let(::seaowEmblemColorsForChannel)
    val effectiveContainer = resolved?.container ?: containerColor
    val effectivePrimary = resolved?.primaryBar ?: primaryBarColor
    val effectiveOuter = resolved?.outerBar ?: outerBarColor

    Canvas(modifier = modifier.size(size)) {
        val s = this.size.minDimension / 24f
        if (effectiveContainer.alpha > 0.001f) {
            drawRoundRect(
                color = effectiveContainer,
                topLeft = Offset(1f * s, 1f * s),
                size = Size(22f * s, 22f * s),
                cornerRadius = CornerRadius(7f * s, 7f * s)
            )
        }
        val barWidth = 2.2f * s
        val barRadius = CornerRadius(barWidth / 2f, barWidth / 2f)
        val centerY = 12f * s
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
                color = if (isCenter) effectivePrimary else effectiveOuter,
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
