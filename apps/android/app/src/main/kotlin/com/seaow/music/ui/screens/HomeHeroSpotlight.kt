package com.seaow.music.ui.screens

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowExpressiveMotion
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowEmblem
import com.seaow.music.ui.components.SeaowIcons
import kotlinx.coroutines.launch

/**
 * Top bar, borderless mood pills, and full-bleed `276.dp` photographic Hero Spotlight pager
 * (`HorizontalPager`, `RoundedCornerShape(28.dp)`, edge-to-edge `1080p` HD cover + dark bottom
 * vignette + `CircleShape` `[ ▶ Écouter ]` + round `42.dp` frosted `[ 🔀 ]` + pager dots) for
 * [HomeScreen].
 */
internal val HomeMoods = listOf("Pour vous", "Détente", "Focus", "Nuit", "Nouveautés")

internal data class HomeHeroSlide(
    val key: String,
    val eyebrow: String,
    val title: String,
    val subtitle: String,
    val coverUrl: String?,
    val hue: Float,
    val item: FfiTrack,
    val trackPool: List<FfiTrack>
)

@Composable
internal fun HomeSymmetricalTopBar(
    accountInitial: String,
    accountAvatarUrl: String?,
    activeChannel: String = "release",
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .padding(top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        SeaowEmblem(size = 38.dp, channel = activeChannel)

        Surface(
            modifier = Modifier
                .weight(1f)
                .height(42.dp),
            shape = CircleShape,
            color = colorScheme.surfaceContainerHigh,
            border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.45f))
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(role = Role.Button, onClick = onOpenSearch)
                    .padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                SeaowIcons.Search(size = 16.dp, tint = colorScheme.onSurfaceVariant)
                Text(
                    text = "Rechercher un titre, un artiste…",
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }

        FilledTonalIconButton(
            onClick = onOpenSettings,
            colors = IconButtonDefaults.filledTonalIconButtonColors(
                containerColor = colorScheme.primaryContainer,
                contentColor = colorScheme.onPrimaryContainer
            ),
            modifier = Modifier
                .sizeIn(minWidth = minTouch, minHeight = minTouch)
                .size(40.dp)
        ) {
            if (!accountAvatarUrl.isNullOrBlank()) {
                SeaowArtworkImage(
                    coverUrl = accountAvatarUrl,
                    hue = 28f,
                    contentDescription = "Compte et paramètres",
                    cornerRadiusDp = 999,
                    targetPx = 256,
                    modifier = Modifier.size(40.dp)
                )
            } else {
                Text(
                    text = accountInitial.take(1).ifBlank { "M" },
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    color = colorScheme.onPrimaryContainer
                )
            }
        }
    }
}

@Composable
internal fun HomeLightweightMoodTabs(
    selectedMood: String,
    onSelectMood: (String) -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        HomeMoods.forEach { mood ->
            val active = mood == selectedMood
            val containerColor by animateColorAsState(
                targetValue = if (active) colorScheme.secondaryContainer else colorScheme.surfaceContainerLow,
                animationSpec = SeaowExpressiveMotion.effectsSpring(),
                label = "moodPillBg"
            )
            val inkColor by animateColorAsState(
                targetValue = if (active) colorScheme.onSecondaryContainer else colorScheme.onSurfaceVariant,
                animationSpec = SeaowExpressiveMotion.effectsSpring(),
                label = "moodPillInk"
            )

            Box(
                modifier = Modifier
                    .height(38.dp)
                    .clip(CircleShape)
                    .background(containerColor)
                    .clickable(role = Role.Tab) { onSelectMood(mood) }
                    .padding(horizontal = 16.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = mood,
                    fontFamily = SeaowFontFamily,
                    fontSize = 13.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    color = inkColor,
                    maxLines = 1
                )
            }
        }
    }
}

@Composable
internal fun HomeFullBleedHeroPager(
    slides: List<HomeHeroSlide>,
    onOpenSlide: (HomeHeroSlide) -> Unit,
    onPlaySlide: (HomeHeroSlide, Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val pagerState = rememberPagerState(pageCount = { slides.size })
    val scope = rememberCoroutineScope()
    val heroShape = RoundedCornerShape(28.dp)
    val vignette = remember {
        Brush.verticalGradient(
            0.0f to Color(0x180C0A09),
            0.38f to Color(0x400C0A09),
            0.68f to Color(0xB8110D0B),
            1.0f to Color(0xEE120E0C)
        )
    }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(276.dp)
            .clip(heroShape)
            .background(Color(0xFF120E0C))
    ) {
        HorizontalPager(
            state = pagerState,
            modifier = Modifier.fillMaxSize()
        ) { pageIdx ->
            val slide = slides[pageIdx]
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(role = Role.Button) { onOpenSlide(slide) }
            ) {
                SeaowArtworkImage(
                    coverUrl = slide.coverUrl,
                    hue = slide.hue,
                    contentDescription = slide.title,
                    cornerRadiusDp = 0,
                    targetPx = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize()
                )

                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(vignette)
                )

                Column(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth()
                        .padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                    Column(
                        modifier = Modifier.fillMaxWidth(0.86f),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Text(
                            text = slide.eyebrow,
                            fontFamily = SeaowFontFamily,
                            fontSize = 11.sp,
                            lineHeight = 14.sp,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = 0.11.em,
                            color = Color.White.copy(alpha = 0.80f),
                            maxLines = 1
                        )
                        Text(
                            text = slide.title,
                            fontFamily = SeaowFontFamily,
                            fontSize = 25.sp,
                            lineHeight = 30.sp,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = (-0.025).em,
                            color = Color.White,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                        if (slide.subtitle.isNotBlank()) {
                            Text(
                                text = slide.subtitle,
                                fontFamily = SeaowFontFamily,
                                fontSize = 13.sp,
                                lineHeight = 18.sp,
                                fontWeight = FontWeight.Medium,
                                color = Color.White.copy(alpha = 0.84f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp)
                        ) {
                            Button(
                                onClick = { onPlaySlide(slide, false) },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = colorScheme.primary,
                                    contentColor = colorScheme.onPrimary
                                ),
                                contentPadding = PaddingValues(horizontal = 20.dp, vertical = 10.dp),
                                modifier = Modifier.height(42.dp)
                            ) {
                                SeaowIcons.PlayPause(
                                    playing = false,
                                    size = 15.dp,
                                    tint = colorScheme.onPrimary
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                                Text(
                                    text = "Écouter",
                                    style = MaterialTheme.typography.labelLarge,
                                    fontWeight = FontWeight.Bold
                                )
                            }

                            Box(
                                modifier = Modifier
                                    .size(42.dp)
                                    .clip(CircleShape)
                                    .background(Color(0x73161210))
                                    .border(1.dp, Color.White.copy(alpha = 0.24f), CircleShape)
                                    .clickable(role = Role.Button) { onPlaySlide(slide, true) },
                                contentAlignment = Alignment.Center
                            ) {
                                SeaowIcons.Shuffle(
                                    smart = false,
                                    size = 18.dp,
                                    tint = Color.White
                                )
                            }
                        }

                        Spacer(modifier = Modifier.width(56.dp))
                    }
                }
            }
        }

        if (slides.size > 1) {
            Row(
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 20.dp, bottom = 34.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                slides.forEachIndexed { idx, _ ->
                    val active = pagerState.currentPage == idx
                    val dotWidth by animateDpAsState(
                        targetValue = if (active) 20.dp else 5.dp,
                        animationSpec = SeaowExpressiveMotion.spatialSpring(),
                        label = "heroPagerDotWidth"
                    )
                    Box(
                        modifier = Modifier
                            .width(dotWidth)
                            .height(5.dp)
                            .clip(CircleShape)
                            .background(if (active) Color.White else Color.White.copy(alpha = 0.40f))
                            .clickable(role = Role.Tab) {
                                scope.launch { pagerState.animateScrollToPage(idx) }
                            }
                    )
                }
            }
        }
    }
}
