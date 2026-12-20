package com.seaow.music.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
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
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.ui.HomeUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowEmblem
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Live Mobile Home screen (`Accueil`, Espresso × Material 3 Expressive).
 *
 * Renders:
 * - Symmetrical mobile top bar (Espresso Waveform Emblem / avatar, M3 search pill, settings icon;
 *   zero `"Seaow"` text branding).
 * - M3 [FilterChip] mood pills (`Pour vous`, `Détente`, `Focus`, `Nuit`, `Podcasts`).
 * - M3 [ElevatedCard] Hero Spotlight & Local `TasteEngine` **"Pour toi maintenant"** Smart Flow shelf.
 * - Live YouTube Music `homeJson(...)` shelves using M3 [Card] & uniform [SeaowTrackRow] clusters.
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
    bottomContentPaddingDp: Int = 164
) {
    val colorScheme = MaterialTheme.colorScheme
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
            .background(colorScheme.background)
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
                    FilterChip(
                        selected = active,
                        onClick = { onSelectMood(mood) },
                        label = {
                            Text(
                                text = mood,
                                style = MaterialTheme.typography.labelLarge
                            )
                        },
                        shape = CircleShape,
                        colors = FilterChipDefaults.filterChipColors(
                            containerColor = colorScheme.surfaceContainer,
                            labelColor = colorScheme.onSurface,
                            selectedContainerColor = colorScheme.secondaryContainer,
                            selectedLabelColor = colorScheme.onSecondaryContainer
                        ),
                        border = FilterChipDefaults.filterChipBorder(
                            enabled = true,
                            selected = active,
                            borderColor = colorScheme.outlineVariant,
                            selectedBorderColor = Color.Transparent
                        ),
                        modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                    )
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

        if (homeState.forYouNow.isNotEmpty()) {
            item(key = "forYouNowHeader") {
                Text(
                    text = "Pour toi maintenant",
                    style = MaterialTheme.typography.titleMedium,
                    color = colorScheme.onSurface,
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
                    CircularProgressIndicator(color = colorScheme.primary)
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
                        color = colorScheme.onSurfaceVariant
                    )
                    FilledTonalButton(
                        onClick = onRefresh,
                        shape = CircleShape
                    ) {
                        Text(text = "Réessayer", style = MaterialTheme.typography.labelLarge)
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
                        color = colorScheme.onSurface,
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
                            horizontalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            itemsIndexed(
                                items = shelf.items,
                                key = { idx, item -> "card_${shelfIdx}_${idx}_${item.id}" }
                            ) { _, item ->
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
    val colorScheme = MaterialTheme.colorScheme
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        SeaowEmblem(size = 38.dp)

        Surface(
            modifier = Modifier
                .weight(1f)
                .height(44.dp),
            shape = CircleShape,
            color = colorScheme.surfaceContainerHigh,
            border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.6f))
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .clickable(role = Role.Button, onClick = onOpenSearch)
                    .padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                SeaowIcons.Search(size = 17.dp, tint = colorScheme.onSurfaceVariant)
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
                .size(42.dp)
        ) {
            if (!accountAvatarUrl.isNullOrBlank()) {
                SeaowArtworkImage(
                    coverUrl = accountAvatarUrl,
                    hue = 28f,
                    contentDescription = "Compte et paramètres",
                    cornerRadiusDp = 999,
                    modifier = Modifier.size(42.dp)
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
private fun HeroSpotlightCard(
    eyebrow: String,
    title: String,
    subtitle: String,
    coverUrl: String?,
    hue: Float,
    onPlay: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val cardShape = MaterialTheme.shapes.extraLarge
    val gradient = Brush.linearGradient(
        colors = listOf(
            colorScheme.primaryContainer,
            colorScheme.surfaceContainerHigh,
            colorScheme.surfaceContainer
        )
    )

    ElevatedCard(
        onClick = onPlay,
        modifier = modifier.fillMaxWidth(),
        shape = cardShape,
        colors = CardDefaults.elevatedCardColors(
            containerColor = colorScheme.surfaceContainer
        ),
        elevation = CardDefaults.elevatedCardElevation(defaultElevation = 3.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(gradient)
                .padding(18.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp)
        ) {
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    text = eyebrow,
                    style = MaterialTheme.typography.labelMedium,
                    color = colorScheme.onPrimaryContainer
                )
                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Spacer(modifier = Modifier.height(4.dp))
                Button(
                    onClick = onPlay,
                    shape = CircleShape,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colorScheme.primary,
                        contentColor = colorScheme.onPrimary
                    ),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 10.dp),
                    modifier = Modifier.heightIn(min = 42.dp)
                ) {
                    SeaowIcons.PlayPause(playing = false, size = 15.dp, tint = colorScheme.onPrimary)
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        text = "Écouter",
                        style = MaterialTheme.typography.labelLarge
                    )
                }
            }

            SeaowArtworkImage(
                coverUrl = coverUrl,
                hue = hue,
                contentDescription = title,
                cornerRadiusDp = 18,
                modifier = Modifier.size(104.dp)
            )
        }
    }
}

@Composable
private fun HomeCatalogCard(
    item: FfiTrack,
    isDownloaded: Boolean,
    onClick: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
    Card(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainerLow),
        modifier = Modifier.width(148.dp)
    ) {
        Column(
            modifier = Modifier.padding(8.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            Box {
                SeaowArtworkImage(
                    coverUrl = item.cover,
                    hue = stableHueForId(item.id),
                    contentDescription = item.title,
                    cornerRadiusDp = if (isArtist) 999 else 14,
                    modifier = Modifier.size(132.dp)
                )
                if (isDownloaded) {
                    Box(
                        modifier = Modifier
                            .padding(6.dp)
                            .size(26.dp)
                            .clip(CircleShape)
                            .background(colorScheme.surface.copy(alpha = 0.85f)),
                        contentAlignment = Alignment.Center
                    ) {
                        SeaowIcons.DownloadDone(size = 16.dp)
                    }
                }
            }
            Text(
                text = item.title,
                style = MaterialTheme.typography.titleSmall,
                color = colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = item.artist.ifBlank { item.subtitle },
                style = MaterialTheme.typography.bodyMedium,
                color = colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
    }
}
