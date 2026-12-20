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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.HomeUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Live Mobile Home screen (`Accueil`, Penpot `N01 / D01` `Seaow Music · Mobile UI`).
 *
 * Renders:
 * - Symmetrical mobile top bar (account avatar, search pill, settings gear; zero app-name text).
 * - Mood filter chips (`Pour vous`, `Détente`, `Focus`, `Nuit`, `Podcasts`).
 * - Local `TasteEngine` **"Pour toi maintenant"** shelf at top whenever `>= 3` signals exist.
 * - Live YouTube Music `homeJson(...)` shelves (clickable collection/artist cards + uniform track rows).
 */
private val HomeMoods = listOf("Pour vous", "Détente", "Focus", "Nuit", "Podcasts")

@Composable
fun HomeScreen(
    accountInitial: String,
    accountAvatarUrl: String?,
    homeState: HomeUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    downloadedCollectionIds: Set<String>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onSelectMood: (String) -> Unit,
    onRefresh: () -> Unit,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    onPlayTracks: (List<FfiTrack>, Int, Boolean) -> Unit,
    onOpenCollection: (String, String, String, String, String?) -> Unit,
    onOpenArtist: (String, String, String?) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
    val visibleShelves = remember(homeState.shelves, homeState.selectedMood) {
        if (homeState.selectedMood == "Pour vous") {
            homeState.shelves
        } else {
            val needle = homeState.selectedMood.lowercase()
            val matched = homeState.shelves.filter { shelf ->
                shelf.title.lowercase().contains(needle) ||
                    shelf.items.any { item ->
                        (needle == "podcasts" && (item.kind == FfiItemKind.PODCAST || item.kind == FfiItemKind.EPISODE)) ||
                            item.title.lowercase().contains(needle) ||
                            item.subtitle.lowercase().contains(needle)
                    }
            }
            matched.ifEmpty { homeState.shelves }
        }
    }

    val heroTracks = remember(homeState.forYouNow, visibleShelves) {
        if (homeState.forYouNow.isNotEmpty()) {
            homeState.forYouNow
        } else {
            visibleShelves.flatMap { it.items }
                .filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
        }
    }
    val heroTrack = heroTracks.firstOrNull()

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
                accountAvatarUrl = accountAvatarUrl,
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
                    val active = mood == homeState.selectedMood
                    val chipShape = RoundedCornerShape(999.dp)
                    Box(
                        modifier = Modifier
                            .heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            .clip(chipShape)
                            .background(
                                if (active) palette.inkPrimary.toComposeColor()
                                else palette.surfaceContainer.toComposeColor()
                            )
                            .border(1.dp, palette.borderHairline.toComposeColor(), chipShape)
                            .clickable(role = Role.Tab) { onSelectMood(mood) }
                            .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 9f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = mood,
                            style = MaterialTheme.typography.labelLarge,
                            color = if (active) palette.background.toComposeColor()
                            else palette.inkPrimary.toComposeColor()
                        )
                    }
                }
            }
        }

        if (heroTrack != null) {
            item(key = "heroSpotlight") {
                HeroSpotlightCard(
                    eyebrow = if (homeState.forYouNow.isNotEmpty()) "SMART FLOW · POUR TOI MAINTENANT" else "SÉLECTION DU MOMENT",
                    title = heroTrack.title,
                    subtitle = heroTrack.artist.ifBlank { heroTrack.subtitle },
                    coverUrl = heroTrack.cover,
                    hue = stableHueForId(heroTrack.id),
                    onPlay = { onPlayTracks(heroTracks, 0, homeState.forYouNow.isNotEmpty()) },
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }
        }

        // Local on-device TasteEngine "Pour toi maintenant" shelf at top when non-empty
        if (homeState.forYouNow.isNotEmpty()) {
            item(key = "forYouNowHeader") {
                Text(
                    text = "Pour toi maintenant",
                    style = MaterialTheme.typography.titleMedium,
                    color = palette.inkPrimary.toComposeColor(),
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }

            itemsIndexed(
                items = homeState.forYouNow.take(6),
                key = { idx, tr -> "fyn_${idx}_${tr.id}" }
            ) { index, track ->
                val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                SeaowTrackRow(
                    track = row,
                    isCurrentTrack = row.id == currentTrackId,
                    isPlaying = isPlaying,
                    onPlayTrack = { onPlayTracks(homeState.forYouNow, index, false) },
                    onToggleLike = onToggleLike,
                    onAddToPlaylist = onAddToPlaylist,
                    onOpenOverflow = onOpenTrackOverflow,
                    modifier = Modifier.padding(horizontal = 10.dp)
                )
            }
        }

        if (homeState.loading && homeState.shelves.isEmpty()) {
            item(key = "homeLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                }
            }
        } else if (!homeState.error.isNullOrBlank() && homeState.shelves.isEmpty()) {
            item(key = "homeError") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    Text(
                        text = homeState.error,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor()
                    )
                    Box(
                        modifier = Modifier
                            .heightIn(min = 42.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .clickable(role = Role.Button, onClick = onRefresh)
                            .seaowOpticalPillPadding(horizontalDp = 18f, verticalDp = 9f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Réessayer",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.inkPrimary.toComposeColor()
                        )
                    }
                }
            }
        } else {
            visibleShelves.forEachIndexed { shelfIdx, shelf ->
                if (shelf.items.isEmpty()) return@forEachIndexed
                val trackItems = shelf.items.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
                val isTrackListShelf = trackItems.size >= shelf.items.size * 0.7 && shelf.items.size <= 10

                item(key = "shelf_header_$shelfIdx") {
                    Text(
                        text = shelf.title.ifBlank { "Découverte" },
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.inkPrimary.toComposeColor(),
                        modifier = Modifier.padding(horizontal = 16.dp)
                    )
                }

                if (isTrackListShelf) {
                    itemsIndexed(
                        items = trackItems.take(8),
                        key = { idx, tr -> "sh_${shelfIdx}_${idx}_${tr.id}" }
                    ) { index, track ->
                        val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = { onPlayTracks(trackItems, index, false) },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    }
                } else {
                    item(key = "shelf_carousel_$shelfIdx") {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(14.dp)
                        ) {
                            itemsIndexed(
                                items = shelf.items,
                                key = { idx, item -> "card_${shelfIdx}_${idx}_${item.id}" }
                            ) { idx, item ->
                                HomeCatalogCard(
                                    item = item,
                                    isDownloaded = item.id in downloadedCollectionIds || item.id in offlineTrackIds,
                                    onClick = {
                                        when (item.kind) {
                                            FfiItemKind.TRACK, FfiItemKind.EPISODE -> {
                                                val onlyTracks = shelf.items.filter {
                                                    it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE
                                                }
                                                val start = onlyTracks.indexOfFirst { it.id == item.id }.coerceAtLeast(0)
                                                onPlayTracks(onlyTracks, start, false)
                                            }
                                            FfiItemKind.ARTIST, FfiItemKind.PROFILE ->
                                                onOpenArtist(item.id, item.title, item.cover)
                                            else -> {
                                                val kindStr = when (item.kind) {
                                                    FfiItemKind.ALBUM -> "album"
                                                    FfiItemKind.PODCAST -> "podcast"
                                                    else -> "playlist"
                                                }
                                                onOpenCollection(kindStr, item.id, item.title, item.subtitle, item.cover)
                                            }
                                        }
                                    }
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun HomeSymmetricalTopBar(
    accountInitial: String,
    accountAvatarUrl: String?,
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
            if (!accountAvatarUrl.isNullOrBlank()) {
                SeaowArtworkImage(
                    coverUrl = accountAvatarUrl,
                    hue = 345f,
                    contentDescription = "Compte",
                    cornerRadiusDp = 999,
                    modifier = Modifier.size(42.dp)
                )
            } else {
                Text(
                    text = accountInitial.take(1).ifBlank { "M" },
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    color = palette.accentCrimson.toComposeColor()
                )
            }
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
    eyebrow: String,
    title: String,
    subtitle: String,
    coverUrl: String?,
    hue: Float,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val cardShape = RoundedCornerShape(22.dp)
    val gradient = Brush.linearGradient(
        colors = listOf(Color(0xFF3A0D1C), Color(0xFF15151D), Color(0xFF09090B))
    )

    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(cardShape)
            .background(gradient)
            .border(1.dp, Color.White.copy(alpha = 0.10f), cardShape)
            .clickable(role = Role.Button, onClick = onPlay)
            .padding(18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(
                text = eyebrow,
                style = MaterialTheme.typography.labelMedium,
                color = Color(0xFFFF8A9E)
            )
            Text(
                text = title,
                style = MaterialTheme.typography.headlineSmall,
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
            Spacer(modifier = Modifier.height(4.dp))
            Row(
                modifier = Modifier
                    .heightIn(min = 42.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.playCtaBackground.toComposeColor())
                    .clickable(role = Role.Button, onClick = onPlay)
                    .seaowOpticalPillPadding(horizontalDp = 18f, verticalDp = 10f, hasLeadingIcon = true),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                SeaowIcons.PlayPause(playing = false, size = 15.dp, tint = palette.playCtaInk.toComposeColor())
                Text(
                    text = "Écouter",
                    style = MaterialTheme.typography.labelLarge,
                    color = palette.playCtaInk.toComposeColor()
                )
            }
        }

        SeaowArtworkImage(
            coverUrl = coverUrl,
            hue = hue,
            contentDescription = title,
            cornerRadiusDp = 16,
            modifier = Modifier.size(104.dp)
        )
    }
}

@Composable
private fun HomeCatalogCard(
    item: FfiTrack,
    isDownloaded: Boolean,
    onClick: () -> Unit
) {
    val palette = SeaowTheme.palette
    val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
    Column(
        modifier = Modifier
            .width(138.dp)
            .clip(RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick),
        verticalArrangement = Arrangement.spacedBy(6.dp)
    ) {
        Box {
            SeaowArtworkImage(
                coverUrl = item.cover,
                hue = stableHueForId(item.id),
                contentDescription = item.title,
                cornerRadiusDp = if (isArtist) 999 else 16,
                modifier = Modifier.size(138.dp)
            )
            if (isDownloaded) {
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
            text = item.title,
            style = MaterialTheme.typography.titleSmall,
            color = palette.inkPrimary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
        Text(
            text = item.artist.ifBlank { item.subtitle },
            style = MaterialTheme.typography.bodyMedium,
            color = palette.inkSecondary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
