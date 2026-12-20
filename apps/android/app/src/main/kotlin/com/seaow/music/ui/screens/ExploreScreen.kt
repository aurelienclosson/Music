package com.seaow.music.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.ui.ExploreUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Live Mobile Explore & Search screen (`Explorer`, Espresso × Material 3 Expressive).
 *
 * Uses M3 [OutlinedTextField] pill search bar (`surfaceContainerHigh`), M3 [AssistChip]
 * autocomplete suggestions, M3 [FilterChip] result filters (`secondaryContainer`), and M3 [Card]
 * category tiles mapped to Espresso `primaryContainer`, `secondaryContainer`, and `tertiaryContainer`.
 */
private data class ExploreCategorySpec(
    val id: String,
    val title: String,
    val subtitle: String,
    val toneIndex: Int
)

private val ExploreCategories = listOf(
    ExploreCategorySpec("new", "Nouveautés", "Albums & singles", 0),
    ExploreCategorySpec("charts", "Classements", "Top monde & tendances", 1),
    ExploreCategorySpec("podcasts", "Podcasts", "Épisodes & séries", 2)
)

@Composable
fun ExploreScreen(
    exploreState: ExploreUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onSelectSection: (String) -> Unit,
    onQueryChange: (String) -> Unit,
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
    var activeFilter by rememberSaveable { mutableStateOf("all") }

    val searchAllItems = remember(exploreState.searchResults) {
        val sr = exploreState.searchResults ?: return@remember emptyList()
        buildList {
            sr.top?.let { add(it) }
            addAll(sr.items)
        }.distinctBy { "${it.kind}_${it.id}" }
    }

    val filteredSearchItems = remember(searchAllItems, activeFilter) {
        when (activeFilter) {
            "tracks" -> searchAllItems.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
            "albums" -> searchAllItems.filter { it.kind == FfiItemKind.ALBUM }
            "artists" -> searchAllItems.filter { it.kind == FfiItemKind.ARTIST || it.kind == FfiItemKind.PROFILE }
            "playlists" -> searchAllItems.filter { it.kind == FfiItemKind.PLAYLIST || it.kind == FfiItemKind.PODCAST }
            else -> searchAllItems
        }
    }

    val searchPlayableTracks = remember(filteredSearchItems) {
        filteredSearchItems.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        item(key = "exploreHeader") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Text(
                    text = "Explorer",
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface
                )

                SearchPillField(
                    query = exploreState.query,
                    onQueryChange = onQueryChange,
                    onClear = { onQueryChange("") }
                )
            }
        }

        if (exploreState.query.isNotBlank()) {
            if (exploreState.suggestions.isNotEmpty()) {
                item(key = "searchSuggestions") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        exploreState.suggestions.forEach { suggestion ->
                            AssistChip(
                                onClick = { onQueryChange(suggestion) },
                                label = {
                                    Text(
                                        text = suggestion,
                                        style = MaterialTheme.typography.bodyMedium
                                    )
                                },
                                shape = CircleShape,
                                colors = AssistChipDefaults.assistChipColors(
                                    containerColor = colorScheme.surfaceContainerLow,
                                    labelColor = colorScheme.onSurface
                                ),
                                border = AssistChipDefaults.assistChipBorder(
                                    enabled = true,
                                    borderColor = colorScheme.outlineVariant
                                )
                            )
                        }
                    }
                }
            }

            item(key = "searchFilterTabs") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf(
                        "all" to "Tout",
                        "tracks" to "Titres",
                        "albums" to "Albums",
                        "artists" to "Artistes",
                        "playlists" to "Playlists"
                    ).forEach { (id, label) ->
                        val selected = activeFilter == id
                        FilterChip(
                            selected = selected,
                            onClick = { activeFilter = id },
                            label = { Text(text = label, style = MaterialTheme.typography.labelLarge) },
                            shape = CircleShape,
                            colors = FilterChipDefaults.filterChipColors(
                                containerColor = colorScheme.surfaceContainer,
                                labelColor = colorScheme.onSurface,
                                selectedContainerColor = colorScheme.secondaryContainer,
                                selectedLabelColor = colorScheme.onSecondaryContainer
                            ),
                            border = FilterChipDefaults.filterChipBorder(
                                enabled = true,
                                selected = selected,
                                borderColor = colorScheme.outlineVariant,
                                selectedBorderColor = Color.Transparent
                            ),
                            modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                        )
                    }
                }
            }

            if (exploreState.searching && filteredSearchItems.isEmpty()) {
                item(key = "searchLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = colorScheme.primary)
                    }
                }
            } else {
                item(key = "searchCount") {
                    Text(
                        text = "Résultats (${filteredSearchItems.size})",
                        style = MaterialTheme.typography.titleMedium,
                        color = colorScheme.onSurface,
                        modifier = Modifier.padding(horizontal = 16.dp)
                    )
                }

                itemsIndexed(
                    items = filteredSearchItems,
                    key = { idx, item -> "sr_${idx}_${item.kind}_${item.id}" }
                ) { _, item ->
                    if (item.kind == FfiItemKind.TRACK || item.kind == FfiItemKind.EPISODE) {
                        val row = item.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = {
                                val start = searchPlayableTracks.indexOfFirst { it.id == item.id }.coerceAtLeast(0)
                                onPlayTracks(searchPlayableTracks, start, true)
                            },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    } else {
                        ExploreEntityRow(
                            item = item,
                            onClick = {
                                if (item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE) {
                                    onOpenArtist(item.id, item.title, item.cover)
                                } else {
                                    val kindStr = when (item.kind) {
                                        FfiItemKind.ALBUM -> "album"
                                        FfiItemKind.PODCAST -> "podcast"
                                        else -> "playlist"
                                    }
                                    onOpenCollection(kindStr, item.id, item.title, item.subtitle, item.cover)
                                }
                            },
                            modifier = Modifier.padding(horizontal = 14.dp)
                        )
                    }
                }
            }
        } else {
            item(key = "categoryTiles") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    ExploreCategories.forEach { tile ->
                        val active = exploreState.section == tile.id
                        val containerBg = when (tile.toneIndex) {
                            0 -> colorScheme.primaryContainer
                            1 -> colorScheme.secondaryContainer
                            else -> colorScheme.tertiaryContainer
                        }
                        val contentInk = when (tile.toneIndex) {
                            0 -> colorScheme.onPrimaryContainer
                            1 -> colorScheme.onSecondaryContainer
                            else -> colorScheme.onTertiaryContainer
                        }
                        Card(
                            onClick = { onSelectSection(if (active) "explore" else tile.id) },
                            shape = MaterialTheme.shapes.large,
                            colors = CardDefaults.cardColors(containerColor = containerBg),
                            border = if (active) BorderStroke(1.5.dp, colorScheme.primary) else null,
                            modifier = Modifier.fillMaxWidth()
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .heightIn(min = 66.dp)
                                    .padding(horizontal = 18.dp, vertical = 14.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    Text(
                                        text = tile.title,
                                        style = MaterialTheme.typography.titleMedium,
                                        color = contentInk
                                    )
                                    Text(
                                        text = tile.subtitle,
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = contentInk.copy(alpha = 0.84f)
                                    )
                                }
                                Text(
                                    text = "›",
                                    style = MaterialTheme.typography.headlineSmall,
                                    color = contentInk
                                )
                            }
                        }
                    }
                }
            }

            if (exploreState.loading && exploreState.browsePage.tracks.isEmpty() && exploreState.browsePage.shelves.isEmpty()) {
                item(key = "browseLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = colorScheme.primary)
                    }
                }
            } else {
                val browseTracks = exploreState.browsePage.tracks
                if (browseTracks.isNotEmpty()) {
                    item(key = "browseTracksTitle") {
                        Text(
                            text = exploreState.browsePage.header?.title?.ifBlank { "Tendances" } ?: "Tendances",
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface,
                            modifier = Modifier.padding(horizontal = 16.dp)
                        )
                    }
                    itemsIndexed(
                        items = browseTracks.take(20),
                        key = { idx, tr -> "br_tr_${idx}_${tr.id}" }
                    ) { index, track ->
                        val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = { onPlayTracks(browseTracks, index, false) },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            rankNumber = index + 1,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    }
                }

                exploreState.browsePage.shelves.forEachIndexed { shelfIdx, shelf ->
                    if (shelf.items.isEmpty()) return@forEachIndexed
                    val onlyTracks = shelf.items.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
                    val isChartTracks = onlyTracks.size >= shelf.items.size * 0.7 && shelf.items.size <= 12

                    item(key = "br_sh_head_$shelfIdx") {
                        Text(
                            text = shelf.title.ifBlank { "Sélection" },
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface,
                            modifier = Modifier.padding(horizontal = 16.dp)
                        )
                    }

                    if (isChartTracks) {
                        itemsIndexed(
                            items = onlyTracks.take(10),
                            key = { idx, tr -> "br_sh_${shelfIdx}_${idx}_${tr.id}" }
                        ) { index, track ->
                            val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                            SeaowTrackRow(
                                track = row,
                                isCurrentTrack = row.id == currentTrackId,
                                isPlaying = isPlaying,
                                onPlayTrack = { onPlayTracks(onlyTracks, index, false) },
                                onToggleLike = onToggleLike,
                                onAddToPlaylist = onAddToPlaylist,
                                onOpenOverflow = onOpenTrackOverflow,
                                rankNumber = index + 1,
                                modifier = Modifier.padding(horizontal = 10.dp)
                            )
                        }
                    } else {
                        item(key = "br_sh_row_$shelfIdx") {
                            LazyRow(
                                contentPadding = PaddingValues(horizontal = 16.dp),
                                horizontalArrangement = Arrangement.spacedBy(12.dp)
                            ) {
                                items(items = shelf.items, key = { "br_card_${shelfIdx}_${it.id}" }) { item ->
                                    Card(
                                        onClick = {
                                            when (item.kind) {
                                                FfiItemKind.TRACK, FfiItemKind.EPISODE -> {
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
                                        },
                                        shape = MaterialTheme.shapes.large,
                                        colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainerLow),
                                        modifier = Modifier.width(146.dp)
                                    ) {
                                        Column(
                                            modifier = Modifier.padding(8.dp),
                                            verticalArrangement = Arrangement.spacedBy(6.dp)
                                        ) {
                                            SeaowArtworkImage(
                                                coverUrl = item.cover,
                                                hue = stableHueForId(item.id),
                                                contentDescription = item.title,
                                                cornerRadiusDp = if (item.kind == FfiItemKind.ARTIST) 999 else 14,
                                                modifier = Modifier.size(130.dp)
                                            )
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
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ExploreEntityRow(
    item: FfiTrack,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
    val kindLabel = when (item.kind) {
        FfiItemKind.ALBUM -> "Album"
        FfiItemKind.ARTIST, FfiItemKind.PROFILE -> "Artiste"
        FfiItemKind.PODCAST -> "Podcast"
        else -> "Playlist"
    }
    Card(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainerLow),
        modifier = modifier.fillMaxWidth()
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 62.dp)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            SeaowArtworkImage(
                coverUrl = item.cover,
                hue = stableHueForId(item.id),
                contentDescription = item.title,
                cornerRadiusDp = if (isArtist) 999 else 12,
                modifier = Modifier.size(48.dp)
            )
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.title,
                    style = MaterialTheme.typography.titleSmall,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = listOfNotNull(kindLabel, item.subtitle.ifBlank { item.artist }.takeIf { it.isNotBlank() }).joinToString(" · "),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            Text("›", style = MaterialTheme.typography.headlineSmall, color = colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun SearchPillField(
    query: String,
    onQueryChange: (String) -> Unit,
    onClear: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    OutlinedTextField(
        value = query,
        onValueChange = onQueryChange,
        singleLine = true,
        shape = CircleShape,
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = colorScheme.onSurface),
        placeholder = {
            Text(
                text = "Rechercher un titre, un album, un artiste…",
                style = MaterialTheme.typography.bodyLarge,
                color = colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        },
        leadingIcon = {
            SeaowIcons.Search(size = 18.dp, tint = colorScheme.onSurfaceVariant)
        },
        trailingIcon = if (query.isNotEmpty()) {
            {
                IconButton(onClick = onClear) {
                    SeaowIcons.Close(size = 16.dp, tint = colorScheme.onSurfaceVariant)
                }
            }
        } else {
            null
        },
        colors = OutlinedTextFieldDefaults.colors(
            focusedContainerColor = colorScheme.surfaceContainerHigh,
            unfocusedContainerColor = colorScheme.surfaceContainerHigh,
            focusedBorderColor = colorScheme.primary,
            unfocusedBorderColor = colorScheme.outlineVariant,
            cursorColor = colorScheme.primary
        ),
        modifier = Modifier.fillMaxWidth()
    )
}
