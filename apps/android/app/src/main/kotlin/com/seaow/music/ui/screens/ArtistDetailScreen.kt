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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.ArtistDetailUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Native Compose Artist detail screen (`ArtistDetailScreen`) with Subscribe toggle, Top Tracks,
 * and clickable Discography carousels.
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
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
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
            .background(palette.background.toComposeColor())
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
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onBack),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "‹",
                        style = MaterialTheme.typography.headlineSmall,
                        color = palette.inkPrimary.toComposeColor()
                    )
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
                    color = palette.inkPrimary.toComposeColor(),
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )

                header?.stats?.takeIf { it.isNotBlank() }?.let { stats ->
                    Text(
                        text = stats,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor()
                    )
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    if (topTracks.isNotEmpty()) {
                        Row(
                            modifier = Modifier
                                .heightIn(min = 44.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.playCtaBackground.toComposeColor())
                                .clickable(role = Role.Button) { onPlayTracks(topTracks, 0, false) }
                                .seaowOpticalPillPadding(horizontalDp = 20f, verticalDp = 10f, hasLeadingIcon = true),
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

                    Box(
                        modifier = Modifier
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(
                                if (subscribed) palette.accentCrimsonSoft.toComposeColor()
                                else palette.surfaceContainer.toComposeColor()
                            )
                            .border(
                                1.dp,
                                if (subscribed) palette.accentCrimson.toComposeColor()
                                else palette.borderHairline.toComposeColor(),
                                RoundedCornerShape(999.dp)
                            )
                            .clickable(enabled = !state.togglingSubscribe, role = Role.Button, onClick = onToggleSubscribe)
                            .seaowOpticalPillPadding(horizontalDp = 18f, verticalDp = 10f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = if (subscribed) "Abonné" else "S'abonner",
                            style = MaterialTheme.typography.labelLarge,
                            color = if (subscribed) palette.accentCrimson.toComposeColor()
                            else palette.inkPrimary.toComposeColor()
                        )
                    }
                }
            }
        }

        if (state.loading) {
            item(key = "artistLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                }
            }
        } else {
            if (topTrackRows.isNotEmpty()) {
                item(key = "artistTopTracksTitle") {
                    Text(
                        text = "Titres populaires",
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.inkPrimary.toComposeColor(),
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
                            color = palette.inkPrimary.toComposeColor(),
                            modifier = Modifier.padding(horizontal = 16.dp)
                        )
                    }
                    item(key = "art_shelf_row_$shelfIdx") {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(14.dp)
                        ) {
                            items(items = shelf.items, key = { "disc_${shelfIdx}_${it.id}" }) { item ->
                                Column(
                                    modifier = Modifier
                                        .width(136.dp)
                                        .clip(RoundedCornerShape(16.dp))
                                        .clickable(role = Role.Button) {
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
                                        text = item.subtitle.ifBlank { item.artist },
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
