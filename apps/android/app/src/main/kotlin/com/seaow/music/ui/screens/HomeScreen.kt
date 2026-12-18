package com.seaow.music.ui.screens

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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.TrackCoverTile

/**
 * Mobile Home screen (`Accueil`, Penpot `N01 / D01` `Seaow Music · Mobile UI`).
 *
 * Renders the symmetrical mobile top bar (zero desktop `Ctrl+K` hint), mood filter chips,
 * editorial hero spotlight card with optically centered `▶ Écouter` pill CTA, `En rotation`
 * quick-pick rows with uniform `[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]` actions, and `Écoutés récemment`
 * horizontal album/playlist cards with `download-done` badges.
 */
data class SeaowRecentCardItem(
    val id: String,
    val title: String,
    val subtitle: String,
    val hue: Float,
    val isDownloaded: Boolean = false
)

private val HomeMoods = listOf("Pour vous", "Détente", "Focus", "Nuit", "Podcasts")

@Composable
fun HomeScreen(
    accountInitial: String,
    quickPicks: List<SeaowTrackRowItem>,
    recentCards: List<SeaowRecentCardItem>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    onPlayHeroSpotlight: () -> Unit,
    onPlayTrack: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
    var selectedMood by rememberSaveable { mutableStateOf(HomeMoods.first()) }
    val heroTrack = quickPicks.firstOrNull()

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp)
    ) {
        item(key = "topBar") {
            HomeSymmetricalTopBar(
                accountInitial = accountInitial,
                onOpenSearch = onOpenSearch,
                onOpenSettings = onOpenSettings
            )
        }

        item(key = "moodChips") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                HomeMoods.forEach { mood ->
                    val active = mood == selectedMood
                    val chipShape = RoundedCornerShape(999.dp)
                    Box(
                        modifier = Modifier
                            .heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            .clip(chipShape)
                            .background(
                                if (active) {
                                    palette.inkPrimary.toComposeColor()
                                } else {
                                    palette.surfaceContainer.toComposeColor()
                                }
                            )
                            .border(
                                width = 1.dp,
                                color = palette.borderHairline.toComposeColor(),
                                shape = chipShape
                            )
                            .clickable(role = Role.Tab) { selectedMood = mood }
                            .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 9f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = mood,
                            style = MaterialTheme.typography.labelLarge,
                            color = if (active) {
                                palette.background.toComposeColor()
                            } else {
                                palette.inkPrimary.toComposeColor()
                            }
                        )
                    }
                }
            }
        }

        item(key = "heroSpotlight") {
            HeroSpotlightCard(
                title = heroTrack?.title ?: "Sélection Nocturne",
                subtitle = heroTrack?.let { "${it.artist} · Mix éditorial" } ?: "Pour vous ce soir",
                onPlay = onPlayHeroSpotlight,
                modifier = Modifier.padding(horizontal = 16.dp)
            )
        }

        item(key = "quickPicksHeader") {
            SectionHeaderRow(
                title = "En rotation",
                modifier = Modifier.padding(horizontal = 16.dp)
            )
        }

        items(items = quickPicks, key = { "qp_${it.id}" }) { track ->
            SeaowTrackRow(
                track = track,
                isCurrentTrack = track.id == currentTrackId,
                isPlaying = isPlaying,
                onPlayTrack = onPlayTrack,
                onToggleLike = onToggleLike,
                onAddToPlaylist = onAddToPlaylist,
                onOpenOverflow = onOpenTrackOverflow,
                modifier = Modifier.padding(horizontal = 10.dp)
            )
        }

        if (recentCards.isNotEmpty()) {
            item(key = "recentHeader") {
                SectionHeaderRow(
                    title = "Écoutés récemment",
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }

            item(key = "recentCarousel") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                    items(items = recentCards, key = { "rc_${it.id}" }) { card ->
                        RecentCollectionCard(card = card, onClick = {
                            quickPicks.firstOrNull()?.let(onPlayTrack)
                        })
                    }
                }
            }
        }
    }
}

@Composable
private fun HomeSymmetricalTopBar(
    accountInitial: String,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit
) {
    val palette = SeaowTheme.palette
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Box(
            modifier = Modifier
                .sizeIn(minWidth = minTouch, minHeight = minTouch)
                .size(42.dp)
                .clip(CircleShape)
                .background(palette.accentCrimsonSoft.toComposeColor())
                .clickable(role = Role.Button, onClick = onOpenSettings),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = accountInitial.take(1).ifBlank { "S" },
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                color = palette.accentCrimson.toComposeColor()
            )
        }

        Row(
            modifier = Modifier
                .weight(1f)
                .height(42.dp)
                .clip(RoundedCornerShape(999.dp))
                .background(palette.surfaceContainer.toComposeColor())
                .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(999.dp))
                .clickable(role = Role.Button, onClick = onOpenSearch)
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "Rechercher un titre, un artiste…",
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkMuted.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }

        Box(
            modifier = Modifier
                .sizeIn(minWidth = minTouch, minHeight = minTouch)
                .size(42.dp)
                .clip(CircleShape)
                .background(palette.surfaceContainer.toComposeColor())
                .clickable(role = Role.Button, onClick = onOpenSettings),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = "⚙",
                style = MaterialTheme.typography.titleMedium,
                color = palette.inkPrimary.toComposeColor()
            )
        }
    }
}

@Composable
private fun HeroSpotlightCard(
    title: String,
    subtitle: String,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val cardShape = RoundedCornerShape(22.dp)
    val gradient = Brush.linearGradient(
        colors = listOf(
            Color(0xFF3A0D1C),
            Color(0xFF15151D),
            Color(0xFF09090B)
        )
    )

    Box(
        modifier = modifier
            .fillMaxWidth()
            .clip(cardShape)
            .background(gradient)
            .border(1.dp, Color.White.copy(alpha = 0.10f), cardShape)
            .padding(20.dp)
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = "POUR VOUS CE SOIR",
                style = MaterialTheme.typography.labelMedium,
                color = Color(0xFFFF8A9E)
            )
            Text(
                text = title,
                style = MaterialTheme.typography.displaySmall,
                color = Color(0xFFF5F5F7),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = Color(0xFFC8C8D2),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Spacer(modifier = Modifier.height(6.dp))

            Row(
                modifier = Modifier
                    .heightIn(min = 44.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.playCtaBackground.toComposeColor())
                    .clickable(role = Role.Button, onClick = onPlay)
                    .seaowOpticalPillPadding(horizontalDp = 20f, verticalDp = 11f, hasLeadingIcon = true),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                SeaowIcons.PlayPause(
                    playing = false,
                    size = 16.dp,
                    tint = palette.playCtaInk.toComposeColor()
                )
                Text(
                    text = "Écouter",
                    style = MaterialTheme.typography.labelLarge,
                    color = palette.playCtaInk.toComposeColor()
                )
            }
        }
    }
}

@Composable
private fun SectionHeaderRow(
    title: String,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = palette.inkPrimary.toComposeColor()
        )
    }
}

@Composable
private fun RecentCollectionCard(
    card: SeaowRecentCardItem,
    onClick: () -> Unit
) {
    val palette = SeaowTheme.palette
    Column(
        modifier = Modifier
            .width(138.dp)
            .clip(RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick),
        verticalArrangement = Arrangement.spacedBy(7.dp)
    ) {
        Box {
            TrackCoverTile(
                hue = card.hue,
                isCurrentTrack = false,
                isPlaying = false,
                tileSizeDp = 138,
                cornerRadiusDp = 16
            )
            if (card.isDownloaded) {
                Box(
                    modifier = Modifier
                        .padding(8.dp)
                        .size(26.dp)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.55f)),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.DownloadDone(size = 16.dp)
                }
            }
        }
        Text(
            text = card.title,
            style = MaterialTheme.typography.titleSmall,
            color = palette.inkPrimary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Text(
            text = card.subtitle,
            style = MaterialTheme.typography.bodyMedium,
            color = palette.inkSecondary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
