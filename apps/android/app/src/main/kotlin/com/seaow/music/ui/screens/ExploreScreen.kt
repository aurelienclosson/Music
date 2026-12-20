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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.ExploreUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Live Mobile Explore & Search screen (`Explorer`, Penpot `D04 / N04` `Seaow Music · Mobile UI`).
 *
 * Wired directly to `FfiSeaowRuntime.browseJson("explore"|"new"|"charts"|"podcasts")`,
 * debounced `searchJson(...)` (auto re-ranked by `TasteEngine`), and `suggest(...)` autocomplete.
 */
private data class ExploreCategoryTile(
    val id: String,
    val title: String,
    val subtitle: String,
    val darkSurfaceArgb: Long,
    val lightSurfaceArgb: Long
)

private val ExploreCategories = listOf(
    ExploreCategoryTile("new", "Nouveautés", "Albums & singles", 0xFF2A1421L, 0xFFFCE7F3L),
    ExploreCategoryTile("charts", "Classements", "Top monde & tendances", 0xFF1F1836L, 0xFFEDE9FEL),
    ExploreCategoryTile("podcasts", "Podcasts", "Épisodes & séries", 0xFF112636L, 0xFFE0F2FEL)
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
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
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
            .background(palette.background.toComposeColor())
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
                    color = palette.inkPrimary.toComposeColor()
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
                            Box(
                                modifier = Modifier
                                    .heightIn(min = 36.dp)
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(palette.surfaceContainerLow.toComposeColor())
                                    .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(999.dp))
                                    .clickable(role = Role.Button) { onQueryChange(suggestion) }
                                    .padding(horizontal = 14.dp, vertical = 7.dp),
                                contentAlignment = Alignment.Center
                            ) {
                                Text(
                                    text = suggestion,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = palette.inkPrimary.toComposeColor()
                                )
                            }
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
                        Box(
                            modifier = Modifier
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(
                                    if (selected) palette.inkPrimary.toComposeColor()
                                    else palette.surfaceContainer.toComposeColor()
                                )
                                .clickable(role = Role.Tab) { activeFilter = id }
                                .padding(horizontal = 16.dp, vertical = 9.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge,
                                color = if (selected) palette.background.toComposeColor()
                                else palette.inkPrimary.toComposeColor()
                            )
                        }
                    }
                }
            }

            if (exploreState.searching && filteredSearchItems.isEmpty()) {
                item(key = "searchLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                    }
                }
            } else {
                item(key = "searchCount") {
                    Text(
                        text = "Résultats (${filteredSearchItems.size})",
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.inkPrimary.toComposeColor(),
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
                        val tileBg = Color(if (palette.isDark) tile.darkSurfaceArgb else tile.lightSurfaceArgb)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 64.dp)
                                .clip(RoundedCornerShape(18.dp))
                                .background(tileBg)
                                .border(
                                    width = if (active) 1.5.dp else 1.dp,
                                    color = if (active) palette.accentCrimson.toComposeColor()
                                    else palette.borderHairline.toComposeColor(),
                                    shape = RoundedCornerShape(18.dp)
                                )
                                .clickable(role = Role.Button) {
                                    onSelectSection(if (active) "explore" else tile.id)
                                }
                                .padding(horizontal = 18.dp, vertical = 14.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(
                                    text = tile.title,
                                    style = MaterialTheme.typography.titleMedium,
                                    color = palette.inkPrimary.toComposeColor()
                                )
                                Text(
                                    text = tile.subtitle,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = palette.inkSecondary.toComposeColor()
                                )
                            }
                            Text(
                                text = "›",
                                style = MaterialTheme.typography.headlineSmall,
                                color = palette.inkSecondary.toComposeColor()
                            )
                        }
                    }
                }
            }

            if (exploreState.loading && exploreState.browsePage.tracks.isEmpty() && exploreState.browsePage.shelves.isEmpty()) {
                item(key = "browseLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                    }
                }
            } else {
                val browseTracks = exploreState.browsePage.tracks
                if (browseTracks.isNotEmpty()) {
                    item(key = "browseTracksTitle") {
                        Text(
                            text = exploreState.browsePage.header?.title?.ifBlank { "Tendances" } ?: "Tendances",
                            style = MaterialTheme.typography.titleMedium,
                            color = palette.inkPrimary.toComposeColor(),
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
                            color = palette.inkPrimary.toComposeColor(),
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
                                horizontalArrangement = Arrangement.spacedBy(14.dp)
                            ) {
                                items(items = shelf.items, key = { "br_card_${shelfIdx}_${it.id}" }) { item ->
                                    Column(
                                        modifier = Modifier
                                            .width(136.dp)
                                            .clip(RoundedCornerShape(16.dp))
                                            .clickable(role = Role.Button) {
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
                                        verticalArrangement = Arrangement.spacedBy(6.dp)
                                    ) {
                                        SeaowArtworkImage(
                                            coverUrl = item.cover,
                                            hue = stableHueForId(item.id),
                                            contentDescription = item.title,
                                            cornerRadiusDp = if (item.kind == FfiItemKind.ARTIST) 999 else 16,
                                            modifier = Modifier.size(136.dp)
                                        )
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
    val palette = SeaowTheme.palette
    val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
    val kindLabel = when (item.kind) {
        FfiItemKind.ALBUM -> "Album"
        FfiItemKind.ARTIST, FfiItemKind.PROFILE -> "Artiste"
        FfiItemKind.PODCAST -> "Podcast"
        else -> "Playlist"
    }
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(palette.surfaceContainerLow.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick)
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
                color = palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = listOfNotNull(kindLabel, item.subtitle.ifBlank { item.artist }.takeIf { it.isNotBlank() }).joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkSecondary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        Text("›", style = MaterialTheme.typography.headlineSmall, color = palette.inkMuted.toComposeColor())
    }
}

@Composable
private fun SearchPillField(
    query: String,
    onQueryChange: (String) -> Unit,
    onClear: () -> Unit
) {
    val palette = SeaowTheme.palette
    val shape = RoundedCornerShape(999.dp)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 46.dp)
            .clip(shape)
            .background(palette.surfaceContainer.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), shape)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween
    ) {
        Box(modifier = Modifier.weight(1f)) {
            if (query.isEmpty()) {
                Text(
                    text = "Rechercher un titre, un album, un artiste…",
                    style = MaterialTheme.typography.bodyLarge,
                    color = palette.inkMuted.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                modifier = Modifier.fillMaxWidth()
            )
        }

        if (query.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .clickable(role = Role.Button, onClick = onClear)
                    .padding(6.dp),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Close(size = 16.dp)
            }
        }
    }
}
