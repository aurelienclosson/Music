package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.CollectionDetailUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Native Compose Album / Playlist / Podcast detail screen (`CollectionDetailScreen`).
 *
 * Supports Play All, Smart Shuffle (`TasteEngine`), `.seao` v2 offline collection download toggle,
 * Save to Library, continuation pagination (`continuePageJson`), and Rename/Delete for user playlists.
 */
@Composable
fun CollectionDetailScreen(
    state: CollectionDetailUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    isCollectionDownloaded: Boolean,
    currentTrackId: String?,
    isPlaying: Boolean,
    onBack: () -> Unit,
    onPlayAll: (List<FfiTrack>, Int, Boolean) -> Unit,
    onToggleSaveLibrary: () -> Unit,
    onToggleDownloadCollection: () -> Unit,
    onLoadMore: () -> Unit,
    onRenamePlaylist: (String) -> Unit,
    onDeletePlaylist: () -> Unit,
    onOpenArtist: (String, String) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
    val header = state.page.header
    val title = header?.title?.ifBlank { state.destination.title } ?: state.destination.title
    val subtitle = header?.subtitle?.ifBlank { state.destination.subtitle } ?: state.destination.subtitle
    val coverUrl = header?.cover ?: state.destination.coverUrl
    val isEditableUserPlaylist = state.destination.kind == "playlist" &&
        state.destination.id !in setOf("LM", "SE") &&
        !state.destination.id.startsWith("RD") &&
        !state.destination.id.startsWith("OLAK")

    var renameDialogOpen by remember { mutableStateOf(false) }
    var renameDraft by remember(title) { mutableStateOf(title) }
    var deleteConfirmOpen by remember { mutableStateOf(false) }

    val trackList = state.page.tracks
    val trackRows = remember(trackList, likedIds, playlistTrackIds, offlineTrackIds) {
        trackList.map { it.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds) }
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
            .statusBarsPadding()
            .navigationBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        item(key = "colTopBar") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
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

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (isEditableUserPlaylist) {
                        Box(
                            modifier = Modifier
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainer.toComposeColor())
                                .clickable(role = Role.Button) {
                                    renameDraft = title
                                    renameDialogOpen = true
                                }
                                .seaowOpticalPillPadding(horizontalDp = 12f, verticalDp = 8f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Renommer",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.inkPrimary.toComposeColor()
                            )
                        }
                        Box(
                            modifier = Modifier
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainer.toComposeColor())
                                .clickable(role = Role.Button) { deleteConfirmOpen = true }
                                .seaowOpticalPillPadding(horizontalDp = 12f, verticalDp = 8f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Supprimer",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.error.toComposeColor()
                            )
                        }
                    }
                }
            }
        }

        item(key = "colHero") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                SeaowArtworkImage(
                    coverUrl = coverUrl,
                    hue = stableHueForId(state.destination.id),
                    contentDescription = title,
                    cornerRadiusDp = 22,
                    modifier = Modifier.size(216.dp)
                )

                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineSmall,
                    color = palette.inkPrimary.toComposeColor(),
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )

                val artistLabel = header?.artist?.takeIf { it.isNotBlank() }
                if (artistLabel != null) {
                    Text(
                        text = artistLabel,
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.accentCrimson.toComposeColor(),
                        modifier = Modifier.clickable(enabled = !header.artistId.isNullOrBlank()) {
                            header.artistId?.let { id -> onOpenArtist(id, artistLabel) }
                        }
                    )
                }

                val metaText = listOfNotNull(
                    subtitle.takeIf { it.isNotBlank() },
                    header?.stats?.takeIf { it.isNotBlank() }
                ).joinToString(" · ")
                if (metaText.isNotBlank()) {
                    Text(
                        text = metaText,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor(),
                        textAlign = TextAlign.Center,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                }

                Spacer(modifier = Modifier.height(4.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Row(
                        modifier = Modifier
                            .heightIn(min = 46.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.playCtaBackground.toComposeColor())
                            .clickable(enabled = trackList.isNotEmpty(), role = Role.Button) {
                                onPlayAll(trackList, 0, false)
                            }
                            .seaowOpticalPillPadding(horizontalDp = 20f, verticalDp = 11f, hasLeadingIcon = true),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        SeaowIcons.PlayPause(playing = false, size = 16.dp, tint = palette.playCtaInk.toComposeColor())
                        Text(
                            text = "Écouter",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.playCtaInk.toComposeColor()
                        )
                    }

                    Row(
                        modifier = Modifier
                            .heightIn(min = 46.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(999.dp))
                            .clickable(enabled = trackList.isNotEmpty(), role = Role.Button) {
                                onPlayAll(trackList, 0, true)
                            }
                            .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 11f),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        Text(
                            text = "⇄ Smart",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.inkPrimary.toComposeColor()
                        )
                    }

                    Box(
                        modifier = Modifier
                            .size(46.dp)
                            .clip(CircleShape)
                            .background(palette.surfaceContainer.toComposeColor())
                            .border(1.dp, palette.borderHairline.toComposeColor(), CircleShape)
                            .clickable(enabled = !state.downloading, role = Role.Button, onClick = onToggleDownloadCollection),
                        contentAlignment = Alignment.Center
                    ) {
                        if (state.downloading) {
                            CircularProgressIndicator(
                                color = palette.accentCrimson.toComposeColor(),
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(18.dp)
                            )
                        } else if (isCollectionDownloaded) {
                            SeaowIcons.DownloadDone(size = 20.dp)
                        } else {
                            SeaowIcons.DownloadIdle(size = 20.dp)
                        }
                    }

                    if (header?.inLibrary != null) {
                        val saved = header.inLibrary == true
                        Box(
                            modifier = Modifier
                                .size(46.dp)
                                .clip(CircleShape)
                                .background(palette.surfaceContainer.toComposeColor())
                                .border(1.dp, palette.borderHairline.toComposeColor(), CircleShape)
                                .clickable(enabled = !state.mutating, role = Role.Button, onClick = onToggleSaveLibrary),
                            contentAlignment = Alignment.Center
                        ) {
                            if (saved) SeaowIcons.PlaylistDone(size = 20.dp) else SeaowIcons.ListPlus(size = 20.dp)
                        }
                    }
                }
            }
        }

        if (state.loading) {
            item(key = "colLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                }
            }
        } else if (!state.error.isNullOrBlank() && trackRows.isEmpty()) {
            item(key = "colError") {
                Text(
                    text = state.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.error.toComposeColor(),
                    textAlign = TextAlign.Center,
                    modifier = Modifier.fillMaxWidth().padding(24.dp)
                )
            }
        } else {
            itemsIndexed(items = trackRows, key = { idx, tr -> "col_${idx}_${tr.id}" }) { index, row ->
                SeaowTrackRow(
                    track = row,
                    isCurrentTrack = row.id == currentTrackId,
                    isPlaying = isPlaying,
                    onPlayTrack = { onPlayAll(trackList, index, false) },
                    onToggleLike = onToggleLike,
                    onAddToPlaylist = onAddToPlaylist,
                    onOpenOverflow = onOpenTrackOverflow,
                    rankNumber = if (state.destination.kind == "album") index + 1 else null,
                    modifier = Modifier.padding(horizontal = 10.dp)
                )
            }

            if (!state.page.continuation.isNullOrBlank()) {
                item(key = "colLoadMore") {
                    Box(modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp), contentAlignment = Alignment.Center) {
                        Box(
                            modifier = Modifier
                                .heightIn(min = 44.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainer.toComposeColor())
                                .clickable(enabled = !state.loadingMore, role = Role.Button, onClick = onLoadMore)
                                .seaowOpticalPillPadding(horizontalDp = 20f, verticalDp = 10f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = if (state.loadingMore) "Chargement…" else "Charger plus",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.inkPrimary.toComposeColor()
                            )
                        }
                    }
                }
            }
        }
    }

    if (renameDialogOpen) {
        AlertDialog(
            onDismissRequest = { renameDialogOpen = false },
            containerColor = palette.surfaceElevated.toComposeColor(),
            title = { Text("Renommer la playlist", color = palette.inkPrimary.toComposeColor()) },
            text = {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.surfaceContainer.toComposeColor())
                        .padding(horizontal = 14.dp, vertical = 12.dp)
                ) {
                    BasicTextField(
                        value = renameDraft,
                        onValueChange = { renameDraft = it },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                        cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    renameDialogOpen = false
                    onRenamePlaylist(renameDraft)
                }) {
                    Text("Enregistrer", color = palette.accentCrimson.toComposeColor())
                }
            },
            dismissButton = {
                TextButton(onClick = { renameDialogOpen = false }) {
                    Text("Annuler", color = palette.inkSecondary.toComposeColor())
                }
            }
        )
    }

    if (deleteConfirmOpen) {
        AlertDialog(
            onDismissRequest = { deleteConfirmOpen = false },
            containerColor = palette.surfaceElevated.toComposeColor(),
            title = { Text("Supprimer la playlist ?", color = palette.inkPrimary.toComposeColor()) },
            text = {
                Text(
                    text = "« $title » sera supprimée définitivement de votre compte.",
                    color = palette.inkSecondary.toComposeColor()
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    deleteConfirmOpen = false
                    onDeletePlaylist()
                }) {
                    Text("Supprimer", color = palette.error.toComposeColor())
                }
            },
            dismissButton = {
                TextButton(onClick = { deleteConfirmOpen = false }) {
                    Text("Annuler", color = palette.inkSecondary.toComposeColor())
                }
            }
        )
    }
}
