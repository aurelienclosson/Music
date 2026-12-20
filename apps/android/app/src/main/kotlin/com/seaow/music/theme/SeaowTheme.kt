package com.seaow.music.theme

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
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
import androidx.core.view.WindowCompat
import com.seaow.music.R

/**
 * Jetpack Compose Material 3 Expressive theme binding [SeaowColors] (Espresso Dark & Crema Light),
 * [SeaowMaterialShapes], [SeaowExpressiveMotion], and [SeaowTypography] (`Google Sans` with
 * `includeFontPadding = false` optical centering).
 */
fun Long.toComposeColor(): Color = Color(this)

val LocalSeaowPalette = staticCompositionLocalOf { SeaowColors.EspressoDark }
val LocalSeaowThemeMode = staticCompositionLocalOf { SeaowThemeMode.NOCTURNE }

/** Bundled Google Sans font family (`res/font/google_sans_{regular,medium,semibold,bold}.ttf`, SIL OFL 1.1). */
val SeaowFontFamily: FontFamily = FontFamily(
    Font(R.font.google_sans_regular, FontWeight.Normal),
    Font(R.font.google_sans_medium, FontWeight.Medium),
    Font(R.font.google_sans_semibold, FontWeight.SemiBold),
    Font(R.font.google_sans_bold, FontWeight.Bold)
)

/** Material 3 Expressive shape scale (`XS 4 · SM 8 · MD 12 · LG 16 · XL 28`). */
val SeaowMaterialShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp)
)

/** Material 3 Expressive spring physics tokens for spatial morphing and color/opacity effects. */
object SeaowExpressiveMotion {
    fun <T> spatialSpring(): SpringSpec<T> = spring(
        dampingRatio = Spring.DampingRatioMediumBouncy,
        stiffness = 380f
    )

    fun <T> fastSpatialSpring(): SpringSpec<T> = spring(
        dampingRatio = Spring.DampingRatioLowBouncy,
        stiffness = 620f
    )

    fun <T> effectsSpring(): SpringSpec<T> = spring(
        dampingRatio = Spring.DampingRatioNoBouncy,
        stiffness = 480f
    )
}

private fun SeaowTextSpec.toComposeTextStyle(): TextStyle = TextStyle(
    fontFamily = SeaowFontFamily,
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
        primary = primary.toComposeColor(),
        onPrimary = onPrimary.toComposeColor(),
        primaryContainer = primaryContainer.toComposeColor(),
        onPrimaryContainer = onPrimaryContainer.toComposeColor(),
        inversePrimary = SeaowColors.CremaLight.primary.toComposeColor(),
        secondary = secondary.toComposeColor(),
        onSecondary = onSecondary.toComposeColor(),
        secondaryContainer = secondaryContainer.toComposeColor(),
        onSecondaryContainer = onSecondaryContainer.toComposeColor(),
        tertiary = tertiary.toComposeColor(),
        onTertiary = onTertiary.toComposeColor(),
        tertiaryContainer = tertiaryContainer.toComposeColor(),
        onTertiaryContainer = onTertiaryContainer.toComposeColor(),
        background = background.toComposeColor(),
        onBackground = inkPrimary.toComposeColor(),
        surface = surface.toComposeColor(),
        onSurface = inkPrimary.toComposeColor(),
        surfaceVariant = surfaceContainerHigh.toComposeColor(),
        onSurfaceVariant = inkSecondary.toComposeColor(),
        surfaceTint = primary.toComposeColor(),
        inverseSurface = SeaowColors.CremaLight.surface.toComposeColor(),
        inverseOnSurface = SeaowColors.CremaLight.inkPrimary.toComposeColor(),
        surfaceDim = surfaceDim.toComposeColor(),
        surfaceBright = surfaceBright.toComposeColor(),
        surfaceContainerLowest = surfaceContainerLowest.toComposeColor(),
        surfaceContainerLow = surfaceContainerLow.toComposeColor(),
        surfaceContainer = surfaceContainer.toComposeColor(),
        surfaceContainerHigh = surfaceContainerHigh.toComposeColor(),
        surfaceContainerHighest = surfaceContainerHighest.toComposeColor(),
        error = error.toComposeColor(),
        onError = onError.toComposeColor(),
        errorContainer = errorContainer.toComposeColor(),
        onErrorContainer = onErrorContainer.toComposeColor(),
        outline = outline.toComposeColor(),
        outlineVariant = outlineVariant.toComposeColor(),
        scrim = modalScrim.toComposeColor()
    )
} else {
    lightColorScheme(
        primary = primary.toComposeColor(),
        onPrimary = onPrimary.toComposeColor(),
        primaryContainer = primaryContainer.toComposeColor(),
        onPrimaryContainer = onPrimaryContainer.toComposeColor(),
        inversePrimary = SeaowColors.EspressoDark.primary.toComposeColor(),
        secondary = secondary.toComposeColor(),
        onSecondary = onSecondary.toComposeColor(),
        secondaryContainer = secondaryContainer.toComposeColor(),
        onSecondaryContainer = onSecondaryContainer.toComposeColor(),
        tertiary = tertiary.toComposeColor(),
        onTertiary = onTertiary.toComposeColor(),
        tertiaryContainer = tertiaryContainer.toComposeColor(),
        onTertiaryContainer = onTertiaryContainer.toComposeColor(),
        background = background.toComposeColor(),
        onBackground = inkPrimary.toComposeColor(),
        surface = surface.toComposeColor(),
        onSurface = inkPrimary.toComposeColor(),
        surfaceVariant = surfaceContainerHigh.toComposeColor(),
        onSurfaceVariant = inkSecondary.toComposeColor(),
        surfaceTint = primary.toComposeColor(),
        inverseSurface = SeaowColors.EspressoDark.surface.toComposeColor(),
        inverseOnSurface = SeaowColors.EspressoDark.inkPrimary.toComposeColor(),
        surfaceDim = surfaceDim.toComposeColor(),
        surfaceBright = surfaceBright.toComposeColor(),
        surfaceContainerLowest = surfaceContainerLowest.toComposeColor(),
        surfaceContainerLow = surfaceContainerLow.toComposeColor(),
        surfaceContainer = surfaceContainer.toComposeColor(),
        surfaceContainerHigh = surfaceContainerHigh.toComposeColor(),
        surfaceContainerHighest = surfaceContainerHighest.toComposeColor(),
        error = error.toComposeColor(),
        onError = onError.toComposeColor(),
        errorContainer = errorContainer.toComposeColor(),
        onErrorContainer = onErrorContainer.toComposeColor(),
        outline = outline.toComposeColor(),
        outlineVariant = outlineVariant.toComposeColor(),
        scrim = modalScrim.toComposeColor()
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
    val view = LocalView.current
    if (!view.isInEditMode) {
        SideEffect {
            val activity = view.context.findActivity()
            activity?.window?.let { window ->
                val controller = WindowCompat.getInsetsController(window, view)
                controller.isAppearanceLightStatusBars = !palette.isDark
                controller.isAppearanceLightNavigationBars = !palette.isDark
            }
        }
    }

    CompositionLocalProvider(
        LocalSeaowPalette provides palette,
        LocalSeaowThemeMode provides mode
    ) {
        MaterialTheme(
            colorScheme = palette.toMaterialColorScheme(),
            shapes = SeaowMaterialShapes,
            typography = SeaowMaterialTypography,
            content = content
        )
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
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
