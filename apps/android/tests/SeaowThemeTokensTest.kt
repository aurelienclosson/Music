package com.seaow.music.theme

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * JVM unit tests verifying Seaow Nocturne & Daylight color tokens, WCAG 2.1 AA contrast ratios,
 * `Inter` font family enforcement, optical centering offsets, and 3-tab fused capsule math.
 */
class SeaowThemeTokensTest {

    @Test
    fun nocturneAndDaylightTokensMatchExactDesignSpecification() {
        val nocturne = SeaowColors.Nocturne
        assertTrue(nocturne.isDark)
        assertEquals("#09090B", SeaowColors.toHexRgb(nocturne.background))
        assertEquals("#121216", SeaowColors.toHexRgb(nocturne.surfaceElevated))
        assertEquals("#E11D48", SeaowColors.toHexRgb(nocturne.accentCrimson))
        assertEquals("#10B981", SeaowColors.toHexRgb(nocturne.accentSuccess))
        assertEquals("#F5F5F7", SeaowColors.toHexRgb(nocturne.inkPrimary))

        val daylight = SeaowColors.Daylight
        assertFalse(daylight.isDark)
        assertEquals("#F8F8FA", SeaowColors.toHexRgb(daylight.background))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(daylight.surfaceCard))
        assertEquals("#FFFFFF", SeaowColors.toHexRgb(daylight.surfaceElevated))
        assertEquals("#BE123C", SeaowColors.toHexRgb(daylight.accentCrimson))
        assertEquals("#059669", SeaowColors.toHexRgb(daylight.accentSuccess))
        assertEquals("#111116", SeaowColors.toHexRgb(daylight.inkPrimary))
    }

    @Test
    fun daylightAndNocturnePalettesSatisfyWcagAaContrastInvariants() {
        val daylight = SeaowColors.Daylight
        // Daylight crimson (#BE123C) must meet WCAG AA normal text (>= 4.5:1) on both alabaster and white cards
        assertTrue(
            "Daylight crimson must achieve >= 4.5:1 contrast on #F8F8FA",
            SeaowColors.meetsWcagAaNormalText(daylight.accentCrimson, daylight.background)
        )
        assertTrue(
            "Daylight crimson must achieve >= 4.5:1 contrast on #FFFFFF",
            SeaowColors.meetsWcagAaNormalText(daylight.accentCrimson, daylight.surfaceCard)
        )
        assertTrue(SeaowColors.meetsWcagAaNormalText(daylight.inkPrimary, daylight.background))
        assertTrue(SeaowColors.meetsWcagAaNormalText(daylight.inkSecondary, daylight.background))
        assertTrue(SeaowColors.meetsWcagAaNormalText(daylight.playCtaInk, daylight.playCtaBackground))
        assertTrue(SeaowColors.meetsWcagAaUiComponent(daylight.accentSuccess, daylight.surfaceCard))

        val nocturne = SeaowColors.Nocturne
        assertTrue(SeaowColors.meetsWcagAaNormalText(nocturne.inkPrimary, nocturne.background))
        assertTrue(SeaowColors.meetsWcagAaNormalText(nocturne.inkSecondary, nocturne.surfaceElevated))
        assertTrue(SeaowColors.meetsWcagAaNormalText(nocturne.playCtaInk, nocturne.playCtaBackground))
        assertTrue(SeaowColors.meetsWcagAaUiComponent(nocturne.accentCrimson, nocturne.background))
        assertTrue(SeaowColors.meetsWcagAaUiComponent(nocturne.accentSuccess, nocturne.background))
    }

    @Test
    fun themeModeResolutionHandlesNocturneDaylightAndSystem() {
        assertEquals(SeaowColors.Nocturne, SeaowColors.paletteFor(SeaowThemeMode.NOCTURNE, systemDark = false))
        assertEquals(SeaowColors.Daylight, SeaowColors.paletteFor(SeaowThemeMode.DAYLIGHT, systemDark = true))
        assertEquals(SeaowColors.Nocturne, SeaowColors.paletteFor(SeaowThemeMode.SYSTEM, systemDark = true))
        assertEquals(SeaowColors.Daylight, SeaowColors.paletteFor(SeaowThemeMode.SYSTEM, systemDark = false))
        assertEquals(SeaowThemeMode.NOCTURNE, SeaowThemeMode.fromId("nocturne"))
        assertEquals(SeaowThemeMode.DAYLIGHT, SeaowThemeMode.fromId("light"))
        assertEquals(SeaowThemeMode.SYSTEM, SeaowThemeMode.fromId("auto"))
    }

    @Test
    fun typographyEnforcesInterEverywhereAndRejectsInterTight() {
        assertEquals("Inter", SeaowTypography.FONT_FAMILY_NAME)
        assertTrue(SeaowTypography.isAllowedFontFamily("Inter"))
        assertTrue(SeaowTypography.isAllowedFontFamily("  inter  "))
        assertFalse(SeaowTypography.isAllowedFontFamily("Inter Tight"))
        assertFalse(SeaowTypography.isAllowedFontFamily("inter-tight"))
        assertFalse(SeaowTypography.isAllowedFontFamily("Roboto"))
        assertFalse(SeaowTypography.isAllowedFontFamily(""))
        assertFalse(SeaowTypography.isAllowedFontFamily(null))

        for (spec in SeaowTypography.allSpecs()) {
            assertEquals("Inter", spec.fontFamily)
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

        // Idle player: hidden capsule parked on center Focus slot
        val idle = SeaowTypography.computeFusedPillCapsule(activeSideTab = null, focusActive = false)
        assertFalse(idle.visible)
        assertFalse(idle.fused)
        assertEquals(1f / 3f, idle.startFraction, 0.0001f)

        // Focus alone: centered strictly at [1/3, 2/3] directly under Pause
        val focusOnly = SeaowTypography.computeFusedPillCapsule(activeSideTab = null, focusActive = true)
        assertTrue(focusOnly.visible)
        assertFalse(focusOnly.fused)
        assertEquals(1f / 3f, focusOnly.startFraction, 0.0001f)
        assertEquals(1f / 3f, focusOnly.widthFraction, 0.0001f)

        // Paroles + Focus: continuous 2/3 fused capsule [0, 2/3]
        val lyricsFused = SeaowTypography.computeFusedPillCapsule(activeSideTab = FusedPillTab.LYRICS, focusActive = true)
        assertTrue(lyricsFused.visible)
        assertTrue(lyricsFused.fused)
        assertEquals(0f, lyricsFused.startFraction, 0.0001f)
        assertEquals(2f / 3f, lyricsFused.widthFraction, 0.0001f)

        // Focus + File d'attente: continuous 2/3 fused capsule [1/3, 1]
        val queueFused = SeaowTypography.computeFusedPillCapsule(activeSideTab = FusedPillTab.QUEUE, focusActive = true)
        assertTrue(queueFused.visible)
        assertTrue(queueFused.fused)
        assertEquals(1f / 3f, queueFused.startFraction, 0.0001f)
        assertEquals(2f / 3f, queueFused.widthFraction, 0.0001f)
    }
}
