package com.seaow.music.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.R

/**
 * Jetpack Compose Material 3 theme binding [SeaowColors] (Nocturne & Daylight) and
 * [SeaowTypography] (`Inter` with `includeFontPadding = false` optical centering).
 */
fun Long.toComposeColor(): Color = Color(this)

val LocalSeaowPalette = staticCompositionLocalOf { SeaowColors.Nocturne }
val LocalSeaowThemeMode = staticCompositionLocalOf { SeaowThemeMode.NOCTURNE }

/** Bundled Inter font family (`res/font/inter_{regular,medium,semibold,bold}.ttf`, never Inter Tight). */
val SeaowInterFontFamily: FontFamily = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold)
)

private fun SeaowTextSpec.toComposeTextStyle(): TextStyle = TextStyle(
    fontFamily = SeaowInterFontFamily,
    fontSize = fontSizeSp.sp,
    lineHeight = lineHeightSp.sp,
    fontWeight = FontWeight(weight),
    letterSpacing = letterSpacingEm.em,
    platformStyle = PlatformTextStyle(includeFontPadding = false),
    lineHeightStyle = LineHeightStyle(
        alignment = LineHeightStyle.Alignment.Center,
        trim = LineHeightStyle.Trim.None
    )
)

val SeaowMaterialTypography = Typography(
    displaySmall = SeaowTypography.HeroTitle.toComposeTextStyle(),
    headlineMedium = SeaowTypography.NowPlayingTitle.toComposeTextStyle(),
    headlineSmall = SeaowTypography.ScreenTitle.toComposeTextStyle(),
    titleMedium = SeaowTypography.SectionTitle.toComposeTextStyle(),
    titleSmall = SeaowTypography.TrackTitle.toComposeTextStyle(),
    bodyLarge = SeaowTypography.Body.toComposeTextStyle(),
    bodyMedium = SeaowTypography.TrackSubtitle.toComposeTextStyle(),
    labelLarge = SeaowTypography.PillButton.toComposeTextStyle(),
    labelMedium = SeaowTypography.SectionEyebrow.toComposeTextStyle(),
    labelSmall = SeaowTypography.PillTabLabel.toComposeTextStyle()
)

fun SeaowColorPalette.toMaterialColorScheme(): ColorScheme = if (isDark) {
    darkColorScheme(
        primary = accentCrimson.toComposeColor(),
        onPrimary = onAccentCrimson.toComposeColor(),
        primaryContainer = accentCrimsonSoft.toComposeColor(),
        onPrimaryContainer = inkPrimary.toComposeColor(),
        secondary = secondary.toComposeColor(),
        onSecondary = onAccentCrimson.toComposeColor(),
        tertiary = tertiary.toComposeColor(),
        background = background.toComposeColor(),
        onBackground = inkPrimary.toComposeColor(),
        surface = background.toComposeColor(),
        onSurface = inkPrimary.toComposeColor(),
        surfaceVariant = surfaceContainerHigh.toComposeColor(),
        onSurfaceVariant = inkSecondary.toComposeColor(),
        surfaceContainerLowest = surfaceDim.toComposeColor(),
        surfaceContainerLow = surfaceContainerLow.toComposeColor(),
        surfaceContainer = surfaceContainer.toComposeColor(),
        surfaceContainerHigh = surfaceContainerHigh.toComposeColor(),
        surfaceContainerHighest = surfaceContainerHighest.toComposeColor(),
        error = error.toComposeColor(),
        onError = onError.toComposeColor(),
        outline = outline.toComposeColor(),
        outlineVariant = outlineVariant.toComposeColor()
    )
} else {
    lightColorScheme(
        primary = accentCrimson.toComposeColor(),
        onPrimary = onAccentCrimson.toComposeColor(),
        primaryContainer = accentCrimsonSoft.toComposeColor(),
        onPrimaryContainer = accentCrimson.toComposeColor(),
        secondary = secondary.toComposeColor(),
        onSecondary = onAccentCrimson.toComposeColor(),
        tertiary = tertiary.toComposeColor(),
        background = background.toComposeColor(),
        onBackground = inkPrimary.toComposeColor(),
        surface = surfaceCard.toComposeColor(),
        onSurface = inkPrimary.toComposeColor(),
        surfaceVariant = surfaceContainerHigh.toComposeColor(),
        onSurfaceVariant = inkSecondary.toComposeColor(),
        surfaceContainerLowest = surfaceCard.toComposeColor(),
        surfaceContainerLow = surfaceContainerLow.toComposeColor(),
        surfaceContainer = surfaceContainer.toComposeColor(),
        surfaceContainerHigh = surfaceContainerHigh.toComposeColor(),
        surfaceContainerHighest = surfaceContainerHighest.toComposeColor(),
        error = error.toComposeColor(),
        onError = onError.toComposeColor(),
        outline = outline.toComposeColor(),
        outlineVariant = outlineVariant.toComposeColor()
    )
}

object SeaowTheme {
    val palette: SeaowColorPalette
        @Composable
        @ReadOnlyComposable
        get() = LocalSeaowPalette.current

    val mode: SeaowThemeMode
        @Composable
        @ReadOnlyComposable
        get() = LocalSeaowThemeMode.current
}

@Composable
fun SeaowTheme(
    mode: SeaowThemeMode = SeaowThemeMode.NOCTURNE,
    systemDark: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit
) {
    val palette = SeaowColors.paletteFor(mode, systemDark)
    CompositionLocalProvider(
        LocalSeaowPalette provides palette,
        LocalSeaowThemeMode provides mode
    ) {
        MaterialTheme(
            colorScheme = palette.toMaterialColorScheme(),
            typography = SeaowMaterialTypography,
            content = content
        )
    }
}

/** Applies optically balanced pill padding using [SeaowTypography.opticalPillButtonPadding]. */
fun Modifier.seaowOpticalPillPadding(
    horizontalDp: Float = 18f,
    verticalDp: Float = 11f,
    hasLeadingIcon: Boolean = false
): Modifier {
    val insets = SeaowTypography.opticalPillButtonPadding(horizontalDp, verticalDp, hasLeadingIcon)
    return this.padding(
        PaddingValues(
            start = insets.startDp.dp,
            top = insets.topDp.dp,
            end = insets.endDp.dp,
            bottom = insets.bottomDp.dp
        )
    )
}

/** Shifts a right-pointing play glyph (`▶`) horizontally so its centroid looks optically centered. */
fun Modifier.seaowOpticalPlayOffset(iconSize: Dp): Modifier =
    this.offset(x = SeaowTypography.opticalPlayGlyphOffsetDp(iconSize.value).dp)
