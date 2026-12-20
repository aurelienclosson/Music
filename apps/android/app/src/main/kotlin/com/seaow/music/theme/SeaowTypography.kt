package com.seaow.music.theme

import java.util.Locale

/**
 * Typography specifications and optical-centering geometry for Seaow Music Mobile (Android).
 *
 * Enforces non-negotiable Seaow design invariants (`CONTRIBUTING.md` & Penpot `Seaow Music · Mobile UI`):
 * - **`Google Sans` everywhere** (SIL OFL 1.1; rejects condensed/tight variants and fallback fonts).
 * - **Optical centering** on pill buttons, play triangle glyphs, and the 3-tab bottom NowPlaying pill
 *   (`Paroles · Focus · File d'attente`) where `Focus` stays centered directly beneath `Pause` and
 *   fuses seamlessly into a `2/3` capsule when combined with `Paroles` or `File d'attente`.
 */
data class SeaowTextSpec(
    val fontFamily: String = SeaowTypography.FONT_FAMILY_NAME,
    val fontSizeSp: Float,
    val lineHeightSp: Float,
    val weight: Int,
    val letterSpacingEm: Float
)

data class SeaowOpticalInsetsDp(
    val startDp: Float,
    val topDp: Float,
    val endDp: Float,
    val bottomDp: Float
)

enum class FusedPillTab {
    LYRICS,
    FOCUS,
    QUEUE
}

data class FusedCapsuleGeometry(
    val visible: Boolean,
    val fused: Boolean,
    val startFraction: Float,
    val widthFraction: Float
)

object SeaowTypography {
    const val FONT_FAMILY_NAME = "Google Sans"

    const val WEIGHT_REGULAR = 400
    const val WEIGHT_MEDIUM = 500
    const val WEIGHT_SEMIBOLD = 600
    const val WEIGHT_BOLD = 700

    /** Minimum interactive touch target dimension on Android mobile screens (`>= 40dp`). */
    const val MIN_TOUCH_TARGET_DP = 40f
    const val PRIMARY_CTA_HEIGHT_DP = 48f
    const val FUSED_PILL_HEIGHT_DP = 58f

    val HeroTitle = SeaowTextSpec(
        fontSizeSp = 28f,
        lineHeightSp = 32f,
        weight = WEIGHT_BOLD,
        letterSpacingEm = -0.025f
    )

    val NowPlayingTitle = SeaowTextSpec(
        fontSizeSp = 26f,
        lineHeightSp = 30f,
        weight = WEIGHT_BOLD,
        letterSpacingEm = -0.025f
    )

    val ScreenTitle = SeaowTextSpec(
        fontSizeSp = 22f,
        lineHeightSp = 27f,
        weight = WEIGHT_BOLD,
        letterSpacingEm = -0.02f
    )

    val SectionTitle = SeaowTextSpec(
        fontSizeSp = 18f,
        lineHeightSp = 23f,
        weight = WEIGHT_BOLD,
        letterSpacingEm = -0.015f
    )

    val SectionEyebrow = SeaowTextSpec(
        fontSizeSp = 11f,
        lineHeightSp = 14f,
        weight = WEIGHT_BOLD,
        letterSpacingEm = 0.08f
    )

    val TrackTitle = SeaowTextSpec(
        fontSizeSp = 15f,
        lineHeightSp = 20f,
        weight = WEIGHT_SEMIBOLD,
        letterSpacingEm = -0.01f
    )

    val TrackSubtitle = SeaowTextSpec(
        fontSizeSp = 13f,
        lineHeightSp = 17f,
        weight = WEIGHT_REGULAR,
        letterSpacingEm = 0f
    )

    val Body = SeaowTextSpec(
        fontSizeSp = 14f,
        lineHeightSp = 20f,
        weight = WEIGHT_REGULAR,
        letterSpacingEm = 0f
    )

    val PillButton = SeaowTextSpec(
        fontSizeSp = 14f,
        lineHeightSp = 16f,
        weight = WEIGHT_SEMIBOLD,
        letterSpacingEm = -0.005f
    )

    val PillTabLabel = SeaowTextSpec(
        fontSizeSp = 10f,
        lineHeightSp = 11f,
        weight = WEIGHT_SEMIBOLD,
        letterSpacingEm = 0f
    )

    val Timestamp = SeaowTextSpec(
        fontSizeSp = 11f,
        lineHeightSp = 14f,
        weight = WEIGHT_MEDIUM,
        letterSpacingEm = 0.01f
    )

    fun allSpecs(): List<SeaowTextSpec> = listOf(
        HeroTitle,
        NowPlayingTitle,
        ScreenTitle,
        SectionTitle,
        SectionEyebrow,
        TrackTitle,
        TrackSubtitle,
        Body,
        PillButton,
        PillTabLabel,
        Timestamp
    )

    /** Returns `true` exclusively for the canonical `Google Sans` family (rejecting condensed/tight variants). */
    fun isAllowedFontFamily(familyName: String?): Boolean {
        val normalized = familyName?.trim()?.lowercase(Locale.ROOT) ?: return false
        if (normalized.contains("tight") || normalized.contains("condensed")) return false
        return normalized == "google sans"
    }

    /**
     * Computes optical padding for rounded pill buttons so cap-height glyphs sit visually centered
     * along both axes and leading icons do not pull visual weight to the left.
     */
    fun opticalPillButtonPadding(
        horizontalDp: Float = 18f,
        verticalDp: Float = 11f,
        hasLeadingIcon: Boolean = false
    ): SeaowOpticalInsetsDp {
        val start = if (hasLeadingIcon) (horizontalDp - 2f).coerceAtLeast(8f) else horizontalDp
        val end = if (hasLeadingIcon) horizontalDp + 1.5f else horizontalDp
        // Nudge baseline up by 0.5dp so Google Sans uppercase/ascender cap-height looks optically centered.
        val top = (verticalDp - 0.5f).coerceAtLeast(0f)
        val bottom = verticalDp + 0.5f
        return SeaowOpticalInsetsDp(startDp = start, topDp = top, endDp = end, bottomDp = bottom)
    }

    /**
     * Horizontal optical offset (in `dp`) applied to right-pointing play triangles (`▶`) inside
     * circular buttons so the triangle's visual centroid aligns with the circle's geometric center.
     */
    fun opticalPlayGlyphOffsetDp(iconSizeDp: Float): Float =
        (iconSizeDp.coerceAtLeast(0f) * 0.0625f)

    /**
     * Computes the continuous highlight capsule geometry inside the symmetric 3-column bottom pill
     * (`Paroles · Focus · File d'attente`), keeping `Focus` strictly centered at `[1/3, 2/3]`
     * beneath `Pause` and fusing into `[0, 2/3]` or `[1/3, 1]` when combined with a side tab.
     */
    fun computeFusedPillCapsule(
        activeSideTab: FusedPillTab?,
        focusActive: Boolean
    ): FusedCapsuleGeometry {
        val hasLyrics = activeSideTab == FusedPillTab.LYRICS
        val hasQueue = activeSideTab == FusedPillTab.QUEUE
        return when {
            hasLyrics && focusActive -> FusedCapsuleGeometry(
                visible = true,
                fused = true,
                startFraction = 0f,
                widthFraction = 2f / 3f
            )
            focusActive && hasQueue -> FusedCapsuleGeometry(
                visible = true,
                fused = true,
                startFraction = 1f / 3f,
                widthFraction = 2f / 3f
            )
            hasLyrics -> FusedCapsuleGeometry(
                visible = true,
                fused = false,
                startFraction = 0f,
                widthFraction = 1f / 3f
            )
            focusActive || activeSideTab == FusedPillTab.FOCUS -> FusedCapsuleGeometry(
                visible = true,
                fused = false,
                startFraction = 1f / 3f,
                widthFraction = 1f / 3f
            )
            hasQueue -> FusedCapsuleGeometry(
                visible = true,
                fused = false,
                startFraction = 2f / 3f,
                widthFraction = 1f / 3f
            )
            else -> FusedCapsuleGeometry(
                visible = false,
                fused = false,
                startFraction = 1f / 3f,
                widthFraction = 1f / 3f
            )
        }
    }
}
