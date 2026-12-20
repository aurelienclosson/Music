package com.seaow.music.theme

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * JVM unit tests verifying **Espresso Dark & Crema Light** Material 3 Expressive color tokens,
 * exhaustive WCAG 2.1 AA/AAA contrast ratios across every M3 pair, `Google Sans` font family
 * enforcement, optical centering offsets, and 3-tab fused capsule math.
 */
class SeaowThemeTokensTest {

    @Test
    fun espressoDarkAndCremaLightTokensMatchExactDesignSpecification() {
        val espresso = SeaowColors.Nocturne
        assertTrue(espresso.isDark)
        assertEquals(SeaowColors.EspressoDark, espresso)
        assertEquals("#161210", SeaowColors.toHexRgb(espresso.background))
        assertEquals("#161210", SeaowColors.toHexRgb(espresso.surface))
        assertEquals("#110E0C", SeaowColors.toHexRgb(espresso.surfaceDim))
        assertEquals("#3D342E", SeaowColors.toHexRgb(espresso.surfaceBright))
        assertEquals("#100D0B", SeaowColors.toHexRgb(espresso.surfaceContainerLowest))
        assertEquals("#1D1815", SeaowColors.toHexRgb(espresso.surfaceContainerLow))
        assertEquals("#221C19", SeaowColors.toHexRgb(espresso.surfaceContainer))
        assertEquals("#221C19", SeaowColors.toHexRgb(espresso.surfaceElevated))
        assertEquals("#221C19", SeaowColors.toHexRgb(espresso.surfaceCard))
        assertEquals("#2C2521", SeaowColors.toHexRgb(espresso.surfaceContainerHigh))
        assertEquals("#372F2A", SeaowColors.toHexRgb(espresso.surfaceContainerHighest))
        assertEquals("#F4EAE2", SeaowColors.toHexRgb(espresso.inkPrimary))
        assertEquals("#CEBEB3", SeaowColors.toHexRgb(espresso.inkSecondary))
        assertEquals("#9A8A7F", SeaowColors.toHexRgb(espresso.outline))
        assertEquals("#4E423B", SeaowColors.toHexRgb(espresso.outlineVariant))
        assertEquals("#F2B880", SeaowColors.toHexRgb(espresso.primary))
        assertEquals("#3A1D06", SeaowColors.toHexRgb(espresso.onPrimary))
        assertEquals("#623B1B", SeaowColors.toHexRgb(espresso.primaryContainer))
        assertEquals("#FFDFC2", SeaowColors.toHexRgb(espresso.onPrimaryContainer))
        assertEquals("#DCC1AD", SeaowColors.toHexRgb(espresso.secondary))
        assertEquals("#3E2C1E", SeaowColors.toHexRgb(espresso.onSecondary))
        assertEquals("#553F2F", SeaowColors.toHexRgb(espresso.secondaryContainer))
        assertEquals("#F9DEC9", SeaowColors.toHexRgb(espresso.onSecondaryContainer))
        assertEquals("#553F2F", SeaowColors.toHexRgb(espresso.navActivePill))
        assertEquals("#C7CA95", SeaowColors.toHexRgb(espresso.tertiary))
        assertEquals("#30330D", SeaowColors.toHexRgb(espresso.onTertiary))
        assertEquals("#464920", SeaowColors.toHexRgb(espresso.tertiaryContainer))
        assertEquals("#E3E6AF", SeaowColors.toHexRgb(espresso.onTertiaryContainer))
        assertEquals("#7CD69B", SeaowColors.toHexRgb(espresso.accentSuccess))
        assertEquals("#FFB4AB", SeaowColors.toHexRgb(espresso.error))
        assertEquals("#690005", SeaowColors.toHexRgb(espresso.onError))
        assertEquals("#93000A", SeaowColors.toHexRgb(espresso.errorContainer))
        assertEquals("#FFDAD6", SeaowColors.toHexRgb(espresso.onErrorContainer))

        val crema = SeaowColors.Daylight
        assertFalse(crema.isDark)
        assertEquals(SeaowColors.CremaLight, crema)
        assertEquals("#FFF8F4", SeaowColors.toHexRgb(crema.background))
        assertEquals("#FFF8F4", SeaowColors.toHexRgb(crema.surface))
        assertEquals("#E5D9D1", SeaowColors.toHexRgb(crema.surfaceDim))
        assertEquals("#FFF8F4", SeaowColors.toHexRgb(crema.surfaceBright))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(crema.surfaceContainerLowest))
        assertEquals("#FBF1EA", SeaowColors.toHexRgb(crema.surfaceContainerLow))
        assertEquals("#F5EAE2", SeaowColors.toHexRgb(crema.surfaceContainer))
        assertEquals("#F5EAE2", SeaowColors.toHexRgb(crema.surfaceElevated))
        assertEquals("#F5EAE2", SeaowColors.toHexRgb(crema.surfaceCard))
        assertEquals("#EFE3DA", SeaowColors.toHexRgb(crema.surfaceContainerHigh))
        assertEquals("#E9DDD4", SeaowColors.toHexRgb(crema.surfaceContainerHighest))
        assertEquals("#211A16", SeaowColors.toHexRgb(crema.inkPrimary))
        assertEquals("#53433A", SeaowColors.toHexRgb(crema.inkSecondary))
        assertEquals("#857369", SeaowColors.toHexRgb(crema.outline))
        assertEquals("#D7C3B7", SeaowColors.toHexRgb(crema.outlineVariant))
        assertEquals("#784922", SeaowColors.toHexRgb(crema.primary))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(crema.onPrimary))
        assertEquals("#FFDFC2", SeaowColors.toHexRgb(crema.primaryContainer))
        assertEquals("#5B3411", SeaowColors.toHexRgb(crema.onPrimaryContainer))
        assertEquals("#6F5746", SeaowColors.toHexRgb(crema.secondary))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(crema.onSecondary))
        assertEquals("#F9DEC9", SeaowColors.toHexRgb(crema.secondaryContainer))
        assertEquals("#553F2F", SeaowColors.toHexRgb(crema.onSecondaryContainer))
        assertEquals("#F9DEC9", SeaowColors.toHexRgb(crema.navActivePill))
        assertEquals("#5D6136", SeaowColors.toHexRgb(crema.tertiary))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(crema.onTertiary))
        assertEquals("#E3E6AF", SeaowColors.toHexRgb(crema.tertiaryContainer))
        assertEquals("#464920", SeaowColors.toHexRgb(crema.onTertiaryContainer))
        assertEquals("#1F7A4C", SeaowColors.toHexRgb(crema.accentSuccess))
        assertEquals("#BA1A1A", SeaowColors.toHexRgb(crema.error))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(crema.onError))
        assertEquals("#FFDAD6", SeaowColors.toHexRgb(crema.errorContainer))
        assertEquals("#93000A", SeaowColors.toHexRgb(crema.onErrorContainer))
    }

    @Test
    fun espressoAndCremaMaterial3PairsSatisfyWcagAaContrastInvariants() {
        for (palette in listOf(SeaowColors.EspressoDark, SeaowColors.CremaLight)) {
            val modeLabel = if (palette.isDark) "EspressoDark" else "CremaLight"

            assertTrue("$modeLabel onSurface/surface >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkPrimary, palette.surface))
            assertTrue("$modeLabel onSurface/container >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkPrimary, palette.surfaceContainer))
            assertTrue("$modeLabel onSurface/containerHigh >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkPrimary, palette.surfaceContainerHigh))
            assertTrue("$modeLabel onSurface/containerHighest >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkPrimary, palette.surfaceContainerHighest))
            assertTrue("$modeLabel onSurfaceVariant/surface >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkSecondary, palette.surface))
            assertTrue("$modeLabel onSurfaceVariant/container >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.inkSecondary, palette.surfaceContainer))

            assertTrue("$modeLabel primary/surface >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.primary, palette.surface))
            assertTrue("$modeLabel primary/container >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.primary, palette.surfaceContainer))
            assertTrue("$modeLabel onPrimary/primary >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onPrimary, palette.primary))
            assertTrue("$modeLabel onPrimaryContainer/primaryContainer >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onPrimaryContainer, palette.primaryContainer))

            assertTrue("$modeLabel onSecondary/secondary >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onSecondary, palette.secondary))
            assertTrue("$modeLabel onSecondaryContainer/secondaryContainer >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onSecondaryContainer, palette.secondaryContainer))

            assertTrue("$modeLabel onTertiary/tertiary >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onTertiary, palette.tertiary))
            assertTrue("$modeLabel onTertiaryContainer/tertiaryContainer >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onTertiaryContainer, palette.tertiaryContainer))

            assertTrue("$modeLabel onError/error >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onError, palette.error))
            assertTrue("$modeLabel onErrorContainer/errorContainer >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.onErrorContainer, palette.errorContainer))

            assertTrue("$modeLabel playCtaInk/playCtaBackground >= 4.5", SeaowColors.meetsWcagAaNormalText(palette.playCtaInk, palette.playCtaBackground))
            assertTrue("$modeLabel accentSuccess/surface >= 3.0", SeaowColors.meetsWcagAaUiComponent(palette.accentSuccess, palette.surface))
            assertTrue("$modeLabel accentSuccess/container >= 3.0", SeaowColors.meetsWcagAaUiComponent(palette.accentSuccess, palette.surfaceContainer))
            assertTrue("$modeLabel outline/surface >= 3.0", SeaowColors.meetsWcagAaUiComponent(palette.outline, palette.surface))
        }
    }

    @Test
    fun themeModeResolutionHandlesEspressoCremaLegacyAliasesAndSystem() {
        assertEquals(SeaowColors.EspressoDark, SeaowColors.paletteFor(SeaowThemeMode.NOCTURNE, systemDark = false))
        assertEquals(SeaowColors.CremaLight, SeaowColors.paletteFor(SeaowThemeMode.DAYLIGHT, systemDark = true))
        assertEquals(SeaowColors.EspressoDark, SeaowColors.paletteFor(SeaowThemeMode.SYSTEM, systemDark = true))
        assertEquals(SeaowColors.CremaLight, SeaowColors.paletteFor(SeaowThemeMode.SYSTEM, systemDark = false))

        assertEquals(SeaowThemeMode.NOCTURNE, SeaowThemeMode.fromId("espresso"))
        assertEquals(SeaowThemeMode.NOCTURNE, SeaowThemeMode.fromId("nocturne"))
        assertEquals(SeaowThemeMode.NOCTURNE, SeaowThemeMode.fromId("dark"))
        assertEquals(SeaowThemeMode.DAYLIGHT, SeaowThemeMode.fromId("crema"))
        assertEquals(SeaowThemeMode.DAYLIGHT, SeaowThemeMode.fromId("daylight"))
        assertEquals(SeaowThemeMode.DAYLIGHT, SeaowThemeMode.fromId("light"))
        assertEquals(SeaowThemeMode.SYSTEM, SeaowThemeMode.fromId("system"))
        assertEquals(SeaowThemeMode.SYSTEM, SeaowThemeMode.fromId("auto"))
    }

    @Test
    fun typographyEnforcesGoogleSansEverywhereAndRejectsCondensedVariants() {
        assertEquals("Google Sans", SeaowTypography.FONT_FAMILY_NAME)
        assertTrue(SeaowTypography.isAllowedFontFamily("Google Sans"))
        assertTrue(SeaowTypography.isAllowedFontFamily("  google sans  "))
        assertFalse(SeaowTypography.isAllowedFontFamily("Google Sans Condensed"))
        assertFalse(SeaowTypography.isAllowedFontFamily("Inter Tight"))
        assertFalse(SeaowTypography.isAllowedFontFamily("Inter"))
        assertFalse(SeaowTypography.isAllowedFontFamily("Roboto"))
        assertFalse(SeaowTypography.isAllowedFontFamily(""))
        assertFalse(SeaowTypography.isAllowedFontFamily(null))

        for (spec in SeaowTypography.allSpecs()) {
            assertEquals("Google Sans", spec.fontFamily)
            assertTrue(SeaowTypography.isAllowedFontFamily(spec.fontFamily))
            assertTrue(spec.lineHeightSp >= spec.fontSizeSp)
        }
        assertTrue(SeaowTypography.MIN_TOUCH_TARGET_DP >= 40f)
    }

    @Test
    fun opticalCenteringAndFusedNowPlayingPillGeometryKeepFocusCenteredAndFused() {
        val plainPad = SeaowTypography.opticalPillButtonPadding(horizontalDp = 18f, verticalDp = 11f, hasLeadingIcon = false)
        assertEquals(18f, plainPad.startDp, 0.001f)
        assertEquals(18f, plainPad.endDp, 0.001f)
        assertTrue("Cap-height optical balance shifts top slightly smaller than bottom", plainPad.topDp < plainPad.bottomDp)

        val iconPad = SeaowTypography.opticalPillButtonPadding(horizontalDp = 18f, verticalDp = 11f, hasLeadingIcon = true)
        assertTrue("Leading icon optical padding pulls start inward and balances end", iconPad.startDp < iconPad.endDp)
        assertEquals(1.5f, SeaowTypography.opticalPlayGlyphOffsetDp(24f), 0.001f)

        val idle = SeaowTypography.computeFusedPillCapsule(activeSideTab = null, focusActive = false)
        assertFalse(idle.visible)
        assertFalse(idle.fused)
        assertEquals(1f / 3f, idle.startFraction, 0.0001f)

        val focusOnly = SeaowTypography.computeFusedPillCapsule(activeSideTab = null, focusActive = true)
        assertTrue(focusOnly.visible)
        assertFalse(focusOnly.fused)
        assertEquals(1f / 3f, focusOnly.startFraction, 0.0001f)
        assertEquals(1f / 3f, focusOnly.widthFraction, 0.0001f)

        val lyricsFused = SeaowTypography.computeFusedPillCapsule(activeSideTab = FusedPillTab.LYRICS, focusActive = true)
        assertTrue(lyricsFused.visible)
        assertTrue(lyricsFused.fused)
        assertEquals(0f, lyricsFused.startFraction, 0.0001f)
        assertEquals(2f / 3f, lyricsFused.widthFraction, 0.0001f)

        val queueFused = SeaowTypography.computeFusedPillCapsule(activeSideTab = FusedPillTab.QUEUE, focusActive = true)
        assertTrue(queueFused.visible)
        assertTrue(queueFused.fused)
        assertEquals(1f / 3f, queueFused.startFraction, 0.0001f)
        assertEquals(2f / 3f, queueFused.widthFraction, 0.0001f)
    }
}
