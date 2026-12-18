package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem

/**
 * Mobile Explore & Search screen (`Explorer`, Penpot `D04 / N04` `Seaow Music · Mobile UI`).
 *
 * Combines live search filtering with clean tokenized category tiles (`Nouveautés`, `Classements`,
 * `Podcasts` — zero rainbow SaaS gradients) and numbered `Tendances` chart rows using [SeaowTrackRow].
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
    ExploreCategoryTile("charts", "Classements", "Top 50 monde", 0xFF1F1836L, 0xFFEDE9FEL),
    ExploreCategoryTile("podcasts", "Podcasts", "Épisodes & séries", 0xFF112636L, 0xFFE0F2FEL)
)

@Composable
fun ExploreScreen(
    trendingTracks: List<SeaowTrackRowItem>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onPlayTrack: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
    var query by rememberSaveable { mutableStateOf("") }
    var activeFilter by rememberSaveable { mutableStateOf("all") }

    val filteredTracks = if (query.isBlank()) {
        trendingTracks
    } else {
        val needle = query.trim().lowercase()
        trendingTracks.filter {
            it.title.lowercase().contains(needle) ||
                it.artist.lowercase().contains(needle) ||
                it.album.lowercase().contains(needle)
        }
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
                    query = query,
                    onQueryChange = { query = it },
                    onClear = { query = "" }
                )
            }
        }

        if (query.isNotBlank()) {
            item(key = "searchFilterTabs") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf("all" to "Tout", "tracks" to "Titres", "artists" to "Artistes").forEach { (id, label) ->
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
        } else {
            item(key = "categoryTiles") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    ExploreCategories.forEach { tile ->
                        val tileBg = Color(if (palette.isDark) tile.darkSurfaceArgb else tile.lightSurfaceArgb)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 66.dp)
                                .clip(RoundedCornerShape(18.dp))
                                .background(tileBg)
                                .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(18.dp))
                                .clickable(role = Role.Button) {
                                    trendingTracks.firstOrNull()?.let(onPlayTrack)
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
        }

        item(key = "trendingTitle") {
            Text(
                text = if (query.isBlank()) "Tendances" else "Résultats (${filteredTracks.size})",
                style = MaterialTheme.typography.titleMedium,
                color = palette.inkPrimary.toComposeColor(),
                modifier = Modifier.padding(horizontal = 16.dp)
            )
        }

        itemsIndexed(items = filteredTracks, key = { _, tr -> "exp_${tr.id}" }) { index, track ->
            SeaowTrackRow(
                track = track,
                isCurrentTrack = track.id == currentTrackId,
                isPlaying = isPlaying,
                onPlayTrack = onPlayTrack,
                onToggleLike = onToggleLike,
                onAddToPlaylist = onAddToPlaylist,
                onOpenOverflow = onOpenTrackOverflow,
                rankNumber = if (query.isBlank()) index + 1 else null,
                modifier = Modifier.padding(horizontal = 10.dp)
            )
        }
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
                textStyle = MaterialTheme.typography.bodyLarge.copy(
                    color = palette.inkPrimary.toComposeColor()
                ),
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
