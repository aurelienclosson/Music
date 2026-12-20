package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.ui.ArtistDetailUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Native Compose Artist detail screen (Espresso × Material 3 Expressive) with M3 Subscribe toggle,
 * Top Tracks, and clickable M3 [Card] Discography carousels.
 */
@Composable
fun ArtistDetailScreen(
    state: ArtistDetailUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onBack: () -> Unit,
    onToggleSubscribe: () -> Unit,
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
    val header = state.page.header
    val artistName = header?.title?.ifBlank { state.destination.name } ?: state.destination.name
    val coverUrl = header?.cover ?: state.destination.coverUrl
    val subscribed = header?.subscribed == true

    val topTracks = state.page.tracks
    val topTrackRows = remember(topTracks, likedIds, playlistTrackIds, offlineTrackIds) {
        topTracks.map { it.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds) }
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
            .statusBarsPadding()
            .navigationBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp)
    ) {
        item(key = "artistTopBar") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                FilledTonalIconButton(
                    onClick = onBack,
                    colors = IconButtonDefaults.filledTonalIconButtonColors(
                        containerColor = colorScheme.surfaceContainerHigh,
                        contentColor = colorScheme.onSurface
                    ),
                    modifier = Modifier.size(44.dp)
                ) {
                    Text(text = "‹", style = MaterialTheme.typography.headlineSmall)
                }
            }
        }

        item(key = "artistHeader") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                SeaowArtworkImage(
                    coverUrl = coverUrl,
                    hue = stableHueForId(state.destination.artistId),
                    contentDescription = artistName,
                    cornerRadiusDp = 999,
                    modifier = Modifier.size(164.dp)
                )

                Text(
                    text = artistName,
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )

                header?.stats?.takeIf { it.isNotBlank() }?.let { stats ->
                    Text(
                        text = stats,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant
                    )
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (topTracks.isNotEmpty()) {
                        Button(
                            onClick = { onPlayTracks(topTracks, 0, false) },
                            shape = CircleShape,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = colorScheme.primary,
                                contentColor = colorScheme.onPrimary
                            ),
                            contentPadding = PaddingValues(horizontal = 20.dp, vertical = 11.dp),
                            modifier = Modifier.heightIn(min = 44.dp)
                        ) {
                            SeaowIcons.PlayPause(playing = false, size = 15.dp, tint = colorScheme.onPrimary)
                            Spacer(modifier = Modifier.width(8.dp))
                            Text(text = "Écouter", style = MaterialTheme.typography.labelLarge)
                        }
                    }

                    FilledTonalButton(
                        enabled = !state.togglingSubscribe,
                        onClick = onToggleSubscribe,
                        shape = CircleShape,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = if (subscribed) colorScheme.secondaryContainer else colorScheme.surfaceContainerHigh,
                            contentColor = if (subscribed) colorScheme.onSecondaryContainer else colorScheme.onSurface
                        ),
                        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 11.dp),
                        modifier = Modifier.heightIn(min = 44.dp)
                    ) {
                        Text(
                            text = if (subscribed) "Abonné" else "S'abonner",
                            style = MaterialTheme.typography.labelLarge
                        )
                    }
                }
            }
        }

        if (state.loading) {
            item(key = "artistLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            }
        } else {
            if (topTrackRows.isNotEmpty()) {
                item(key = "artistTopTracksTitle") {
                    Text(
                        text = "Titres populaires",
                        style = MaterialTheme.typography.titleMedium,
                        color = colorScheme.onSurface,
                        modifier = Modifier.padding(horizontal = 16.dp)
                    )
                }

                itemsIndexed(items = topTrackRows, key = { idx, tr -> "art_tr_${idx}_${tr.id}" }) { index, row ->
                    SeaowTrackRow(
                        track = row,
                        isCurrentTrack = row.id == currentTrackId,
                        isPlaying = isPlaying,
                        onPlayTrack = { onPlayTracks(topTracks, index, false) },
                        onToggleLike = onToggleLike,
                        onAddToPlaylist = onAddToPlaylist,
                        onOpenOverflow = onOpenTrackOverflow,
                        rankNumber = index + 1,
                        modifier = Modifier.padding(horizontal = 10.dp)
                    )
                }
            }

            state.page.shelves.forEachIndexed { shelfIdx, shelf ->
                if (shelf.items.isNotEmpty()) {
                    item(key = "art_shelf_title_$shelfIdx") {
                        Text(
                            text = shelf.title.ifBlank { "Discographie" },
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface,
                            modifier = Modifier.padding(horizontal = 16.dp)
                        )
                    }
                    item(key = "art_shelf_row_$shelfIdx") {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp)
                        ) {
                            items(items = shelf.items, key = { "disc_${shelfIdx}_${it.id}" }) { item ->
                                Card(
                                    onClick = {
                                        when (item.kind) {
                                            FfiItemKind.ARTIST, FfiItemKind.PROFILE ->
                                                onOpenArtist(item.id, item.title, item.cover)
                                            FfiItemKind.TRACK, FfiItemKind.EPISODE ->
                                                onPlayTracks(shelf.items, shelf.items.indexOf(item), false)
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
                                            text = item.subtitle.ifBlank { item.artist },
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
