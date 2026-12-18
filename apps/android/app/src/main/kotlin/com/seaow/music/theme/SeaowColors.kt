package com.seaow.music.theme

import java.util.Locale
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * Proprietary Seaow Nocturne (dark) and Seaow Daylight (light) color token palettes.
 *
 * Maintains strict token parity with `apps/desktop/web/src/lib/design/tokens.css` and the
 * validated `Seaow Music · Mobile UI` Penpot design system:
 * - **Seaow Nocturne**: `#09090B` canvas, `#121216` elevated surface, `#E11D48` crimson accent,
 *   `#10B981` `$accent-success` (`download-done` / `playlist-done`).
 * - **Seaow Daylight**: `#F8F8FA` alabaster canvas, `#FFFFFF` card surface, `#BE123C` WCAG AA
 *   crimson accent, `#059669` `$accent-success`.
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
            "dark", "nocturne" -> NOCTURNE
            "light", "daylight" -> DAYLIGHT
            else -> SYSTEM
        }
    }
}

/**
 * Complete semantic color token set for a single Seaow theme mode, stored as ARGB `0xAARRGGBB`.
 */
data class SeaowColorPalette(
    val isDark: Boolean,
    val background: Long,
    val surfaceElevated: Long,
    val surfaceCard: Long,
    val surfaceDim: Long,
    val surfaceContainerLow: Long,
    val surfaceContainer: Long,
    val surfaceContainerHigh: Long,
    val surfaceContainerHighest: Long,
    val inkPrimary: Long,
    val inkSecondary: Long,
    val inkMuted: Long,
    val accentCrimson: Long,
    val accentCrimsonSoft: Long,
    val onAccentCrimson: Long,
    val accentHeart: Long,
    val accentSuccess: Long,
    val accentSuccessSoft: Long,
    val secondary: Long,
    val tertiary: Long,
    val error: Long,
    val onError: Long,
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
)

object SeaowColors {
    const val NOCTURNE_BG_HEX = "#09090B"
    const val NOCTURNE_ELEVATED_HEX = "#121216"
    const val NOCTURNE_CRIMSON_HEX = "#E11D48"
    const val NOCTURNE_SUCCESS_HEX = "#10B981"

    const val DAYLIGHT_BG_HEX = "#F8F8FA"
    const val DAYLIGHT_CARD_HEX = "#FFFFFF"
    const val DAYLIGHT_CRIMSON_HEX = "#BE123C"
    const val DAYLIGHT_SUCCESS_HEX = "#059669"

    val Nocturne = SeaowColorPalette(
        isDark = true,
        background = 0xFF09090BL,
        surfaceElevated = 0xFF121216L,
        surfaceCard = 0xFF141419L,
        surfaceDim = 0xFF07070BL,
        surfaceContainerLow = 0xFF101016L,
        surfaceContainer = 0xFF13131BL,
        surfaceContainerHigh = 0xFF181822L,
        surfaceContainerHighest = 0xFF232330L,
        inkPrimary = 0xFFF5F5F7L,
        inkSecondary = 0xFFA1A1AEL,
        inkMuted = 0xFF8E8E98L,
        accentCrimson = 0xFFE11D48L,
        accentCrimsonSoft = 0x24E11D48L,
        onAccentCrimson = 0xFFFFFFFFL,
        accentHeart = 0xFFFA2D48L,
        accentSuccess = 0xFF10B981L,
        accentSuccessSoft = 0x2410B981L,
        secondary = 0xFFA78BFAL,
        tertiary = 0xFF38BDF8L,
        error = 0xFFFF453AL,
        onError = 0xFFFFFFFFL,
        outline = 0xFF787887L,
        outlineVariant = 0xFF242432L,
        borderHairline = 0x14FFFFFFL,
        playCtaBackground = 0xFFF5F5F7L,
        playCtaInk = 0xFF09090BL,
        navCapsuleBackground = 0xEB0F0F14L,
        navCapsuleRim = 0x36FFFFFFL,
        navActivePill = 0x22FFFFFFL,
        waveTrack = 0x28FFFFFFL,
        modalScrim = 0x9E000000L
    )

    val Daylight = SeaowColorPalette(
        isDark = false,
        background = 0xFFF8F8FAL,
        surfaceElevated = 0xFFFFFFFFL,
        surfaceCard = 0xFFFFFFFFL,
        surfaceDim = 0xFFE8E8F0L,
        surfaceContainerLow = 0xFFF7F7FBL,
        surfaceContainer = 0xFFF4F4F9L,
        surfaceContainerHigh = 0xFFEFEFF5L,
        surfaceContainerHighest = 0xFFE4E4EEL,
        inkPrimary = 0xFF111116L,
        inkSecondary = 0xFF575762L,
        inkMuted = 0xFF686873L,
        accentCrimson = 0xFFBE123CL,
        accentCrimsonSoft = 0x1CBE123CL,
        onAccentCrimson = 0xFFFFFFFFL,
        accentHeart = 0xFFBE123CL,
        accentSuccess = 0xFF059669L,
        accentSuccessSoft = 0x1F059669L,
        secondary = 0xFF7C3AEDL,
        tertiary = 0xFF0284C7L,
        error = 0xFFDC2626L,
        onError = 0xFFFFFFFFL,
        outline = 0xFF787886L,
        outlineVariant = 0xFFE4E4ECL,
        borderHairline = 0x14111116L,
        playCtaBackground = 0xFF111116L,
        playCtaInk = 0xFFFFFFFFL,
        navCapsuleBackground = 0xEBFFFFFFL,
        navCapsuleRim = 0x1C111116L,
        navActivePill = 0x12111116L,
        waveTrack = 0x22111116L,
        modalScrim = 0x5C0B0B0FL
    )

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
