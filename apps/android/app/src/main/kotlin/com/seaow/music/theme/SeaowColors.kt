package com.seaow.music.theme

import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * Canonical **Espresso × Material 3 Expressive** color token palettes for Seaow Music Mobile (v2.1.0).
 *
 * Maintains 100% WCAG 2.1 AA/AAA verified parity with Desktop (`tokens.css`) and Penpot
 * (`Seaow Music · Mobile UI`):
 * - **Espresso Dark** ([SeaowColors.Nocturne] / [SeaowColors.EspressoDark]): `#161210` surface,
 *   `#221C19` container, `#F2B880` Caramel Crema primary, `#553F2F` Warm Cocoa secondaryContainer,
 *   `#7CD69B` sage success (`download-done` / `playlist-done`).
 * - **Crema Light** ([SeaowColors.Daylight] / [SeaowColors.CremaLight]): `#FFF8F4` warm crema
 *   surface, `#F5EAE2` container, `#784922` Roasted Espresso primary, `#F9DEC9` Warm Oat
 *   secondaryContainer (M3 Expressive Tone 30 on-container tokens), `#1F7A4C` forest success.
 *
 * Kept free of Android/Compose framework imports so JVM unit tests verify contrast and token
 * invariants identically on Windows and Linux.
 */
enum class SeaowThemeMode(val id: String) {
    NOCTURNE("dark"),
    DAYLIGHT("light"),
    SYSTEM("system");

    fun resolveIsDark(systemDark: Boolean): Boolean = when (this) {
        NOCTURNE -> true
        DAYLIGHT -> false
        SYSTEM -> systemDark
    }

    companion object {
        fun fromId(raw: String?): SeaowThemeMode = when (raw?.trim()?.lowercase(Locale.ROOT)) {
            "dark", "nocturne", "espresso" -> NOCTURNE
            "light", "daylight", "crema" -> DAYLIGHT
            else -> SYSTEM
        }
    }
}

/**
 * Complete Material 3 Expressive semantic color token set for a single Seaow theme mode,
 * stored as ARGB `0xAARRGGBB`.
 */
data class SeaowColorPalette(
    val isDark: Boolean,
    val background: Long,
    val surface: Long,
    val surfaceDim: Long,
    val surfaceBright: Long,
    val surfaceContainerLowest: Long,
    val surfaceContainerLow: Long,
    val surfaceContainer: Long,
    val surfaceContainerHigh: Long,
    val surfaceContainerHighest: Long,
    val surfaceElevated: Long,
    val surfaceCard: Long,
    val inkPrimary: Long,
    val inkSecondary: Long,
    val inkMuted: Long,
    val primary: Long,
    val onPrimary: Long,
    val primaryContainer: Long,
    val onPrimaryContainer: Long,
    val secondary: Long,
    val onSecondary: Long,
    val secondaryContainer: Long,
    val onSecondaryContainer: Long,
    val tertiary: Long,
    val onTertiary: Long,
    val tertiaryContainer: Long,
    val onTertiaryContainer: Long,
    val accentHeart: Long,
    val accentSuccess: Long,
    val accentSuccessSoft: Long,
    val error: Long,
    val onError: Long,
    val errorContainer: Long,
    val onErrorContainer: Long,
    val outline: Long,
    val outlineVariant: Long,
    val borderHairline: Long,
    val playCtaBackground: Long,
    val playCtaInk: Long,
    val navCapsuleBackground: Long,
    val navCapsuleRim: Long,
    val navActivePill: Long,
    val waveTrack: Long,
    val modalScrim: Long
) {
    /** Semantic primary accent alias (`primary`). */
    val accentPrimary: Long get() = primary

    /** Backwards-compatible accent alias pointing to Espresso `primary`. */
    val accentCrimson: Long get() = primary

    /** Backwards-compatible soft accent container alias pointing to `primaryContainer`. */
    val accentCrimsonSoft: Long get() = primaryContainer

    /** Backwards-compatible on-accent alias pointing to `onPrimary`. */
    val onAccentCrimson: Long get() = onPrimary
}

object SeaowColors {
    const val ESPRESSO_DARK_BG_HEX = "#161210"
    const val ESPRESSO_DARK_CONTAINER_HEX = "#221C19"
    const val ESPRESSO_DARK_PRIMARY_HEX = "#F2B880"
    const val ESPRESSO_DARK_SUCCESS_HEX = "#7CD69B"

    const val CREMA_LIGHT_BG_HEX = "#FFF8F4"
    const val CREMA_LIGHT_CONTAINER_HEX = "#F5EAE2"
    const val CREMA_LIGHT_PRIMARY_HEX = "#784922"
    const val CREMA_LIGHT_SUCCESS_HEX = "#1F7A4C"

    // Legacy constant names preserved pointing to canonical Espresso / Crema tokens
    const val NOCTURNE_BG_HEX = ESPRESSO_DARK_BG_HEX
    const val NOCTURNE_ELEVATED_HEX = ESPRESSO_DARK_CONTAINER_HEX
    const val NOCTURNE_CRIMSON_HEX = ESPRESSO_DARK_PRIMARY_HEX
    const val NOCTURNE_SUCCESS_HEX = ESPRESSO_DARK_SUCCESS_HEX

    const val DAYLIGHT_BG_HEX = CREMA_LIGHT_BG_HEX
    const val DAYLIGHT_CARD_HEX = CREMA_LIGHT_CONTAINER_HEX
    const val DAYLIGHT_CRIMSON_HEX = CREMA_LIGHT_PRIMARY_HEX
    const val DAYLIGHT_SUCCESS_HEX = CREMA_LIGHT_SUCCESS_HEX

    /** Espresso Dark (Sombre — default). */
    val Nocturne = SeaowColorPalette(
        isDark = true,
        background = 0xFF161210L,
        surface = 0xFF161210L,
        surfaceDim = 0xFF110E0CL,
        surfaceBright = 0xFF3D342EL,
        surfaceContainerLowest = 0xFF100D0BL,
        surfaceContainerLow = 0xFF1D1815L,
        surfaceContainer = 0xFF221C19L,
        surfaceContainerHigh = 0xFF2C2521L,
        surfaceContainerHighest = 0xFF372F2AL,
        surfaceElevated = 0xFF221C19L,
        surfaceCard = 0xFF221C19L,
        inkPrimary = 0xFFF4EAE2L,
        inkSecondary = 0xFFCEBEB3L,
        inkMuted = 0xFF9A8A7FL,
        primary = 0xFFF2B880L,
        onPrimary = 0xFF3A1D06L,
        primaryContainer = 0xFF623B1BL,
        onPrimaryContainer = 0xFFFFDFC2L,
        secondary = 0xFFDCC1ADL,
        onSecondary = 0xFF3E2C1EL,
        secondaryContainer = 0xFF553F2FL,
        onSecondaryContainer = 0xFFF9DEC9L,
        tertiary = 0xFFC7CA95L,
        onTertiary = 0xFF30330DL,
        tertiaryContainer = 0xFF464920L,
        onTertiaryContainer = 0xFFE3E6AFL,
        accentHeart = 0xFFF2B880L,
        accentSuccess = 0xFF7CD69BL,
        accentSuccessSoft = 0x297CD69BL,
        error = 0xFFFFB4ABL,
        onError = 0xFF690005L,
        errorContainer = 0xFF93000AL,
        onErrorContainer = 0xFFFFDAD6L,
        outline = 0xFF9A8A7FL,
        outlineVariant = 0xFF4E423BL,
        borderHairline = 0x24F4EAE2L,
        playCtaBackground = 0xFFF2B880L,
        playCtaInk = 0xFF3A1D06L,
        navCapsuleBackground = 0xF2221C19L,
        navCapsuleRim = 0x24F4EAE2L,
        navActivePill = 0xFF553F2FL,
        waveTrack = 0x33F4EAE2L,
        modalScrim = 0xA60D0A08L
    )

    /** Crema Light (Clair — M3 Expressive Tone 30 on-container tokens). */
    val Daylight = SeaowColorPalette(
        isDark = false,
        background = 0xFFFFF8F4L,
        surface = 0xFFFFF8F4L,
        surfaceDim = 0xFFE5D9D1L,
        surfaceBright = 0xFFFFF8F4L,
        surfaceContainerLowest = 0xFFFFFFFFL,
        surfaceContainerLow = 0xFFFBF1EAL,
        surfaceContainer = 0xFFF5EAE2L,
        surfaceContainerHigh = 0xFFEFE3DAL,
        surfaceContainerHighest = 0xFFE9DDD4L,
        surfaceElevated = 0xFFF5EAE2L,
        surfaceCard = 0xFFF5EAE2L,
        inkPrimary = 0xFF211A16L,
        inkSecondary = 0xFF53433AL,
        inkMuted = 0xFF857369L,
        primary = 0xFF784922L,
        onPrimary = 0xFFFFFFFFL,
        primaryContainer = 0xFFFFDFC2L,
        onPrimaryContainer = 0xFF5B3411L,
        secondary = 0xFF6F5746L,
        onSecondary = 0xFFFFFFFFL,
        secondaryContainer = 0xFFF9DEC9L,
        onSecondaryContainer = 0xFF553F2FL,
        tertiary = 0xFF5D6136L,
        onTertiary = 0xFFFFFFFFL,
        tertiaryContainer = 0xFFE3E6AFL,
        onTertiaryContainer = 0xFF464920L,
        accentHeart = 0xFF784922L,
        accentSuccess = 0xFF1F7A4CL,
        accentSuccessSoft = 0x241F7A4CL,
        error = 0xFFBA1A1AL,
        onError = 0xFFFFFFFFL,
        errorContainer = 0xFFFFDAD6L,
        onErrorContainer = 0xFF93000AL,
        outline = 0xFF857369L,
        outlineVariant = 0xFFD7C3B7L,
        borderHairline = 0x1F211A16L,
        playCtaBackground = 0xFF784922L,
        playCtaInk = 0xFFFFFFFFL,
        navCapsuleBackground = 0xF5F5EAE2L,
        navCapsuleRim = 0x1F211A16L,
        navActivePill = 0xFFF9DEC9L,
        waveTrack = 0x29211A16L,
        modalScrim = 0x66161210L
    )

    val EspressoDark: SeaowColorPalette = Nocturne
    val CremaLight: SeaowColorPalette = Daylight

    fun paletteFor(mode: SeaowThemeMode, systemDark: Boolean = true): SeaowColorPalette =
        if (mode.resolveIsDark(systemDark)) Nocturne else Daylight

    /** Formats the opaque 24-bit RGB channels of an ARGB token as uppercase `#RRGGBB`. */
    fun toHexRgb(argb: Long): String {
        val rgb = argb and 0x00FFFFFFL
        return String.format(Locale.ROOT, "#%06X", rgb)
    }

    /** Computes WCAG 2.1 relative luminance for the RGB channels of `argb`. */
    fun relativeLuminance(argb: Long): Double {
        val r = linearizeChannel(((argb shr 16) and 0xFFL).toInt())
        val g = linearizeChannel(((argb shr 8) and 0xFFL).toInt())
        val b = linearizeChannel((argb and 0xFFL).toInt())
        return 0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /** Computes WCAG 2.1 contrast ratio (`1.0` to `21.0`) between two opaque ARGB colors. */
    fun contrastRatio(foregroundArgb: Long, backgroundArgb: Long): Double {
        val l1 = relativeLuminance(foregroundArgb)
        val l2 = relativeLuminance(backgroundArgb)
        val lighter = max(l1, l2)
        val darker = min(l1, l2)
        return (lighter + 0.05) / (darker + 0.05)
    }

    /** Verifies WCAG 2.1 AA normal-text contrast (`>= 4.5:1`). */
    fun meetsWcagAaNormalText(foregroundArgb: Long, backgroundArgb: Long): Boolean =
        contrastRatio(foregroundArgb, backgroundArgb) >= 4.5

    /** Verifies WCAG 2.1 AA UI-component / large-text contrast (`>= 3.0:1`). */
    fun meetsWcagAaUiComponent(foregroundArgb: Long, backgroundArgb: Long): Boolean =
        contrastRatio(foregroundArgb, backgroundArgb) >= 3.0

    private fun linearizeChannel(channel8Bit: Int): Double {
        val s = (channel8Bit.coerceIn(0, 255)) / 255.0
        return if (s <= 0.03928) s / 12.92 else ((s + 0.055) / 1.055).pow(2.4)
    }
}
