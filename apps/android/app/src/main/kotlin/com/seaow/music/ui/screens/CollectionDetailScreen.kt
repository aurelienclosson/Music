package com.seaow.music.ui.screens

import androidx.compose.foundation.background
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
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.ui.CollectionDetailUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Native Compose Album / Playlist / Podcast detail screen (Espresso × Material 3 Expressive).
 *
 * Uses M3 [Button], [FilledTonalButton], [FilledTonalIconButton], and [AlertDialog] with
 * [OutlinedTextField] while supporting Play All, Smart Shuffle (`TasteEngine`), `.seao` v2 offline
 * downloads, Save to Library, continuation pagination, and Rename/Delete for user playlists.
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
    bottomContentPaddingDp: Int = 164
) {
    val colorScheme = MaterialTheme.colorScheme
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
            .background(colorScheme.background)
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

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (isEditableUserPlaylist) {
                        FilledTonalButton(
                            onClick = {
                                renameDraft = title
                                renameDialogOpen = true
                            },
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.surfaceContainerHigh,
                                contentColor = colorScheme.onSurface
                            ),
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                        ) {
                            Text(text = "Renommer", style = MaterialTheme.typography.labelLarge)
                        }
                        FilledTonalButton(
                            onClick = { deleteConfirmOpen = true },
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.errorContainer,
                                contentColor = colorScheme.onErrorContainer
                            ),
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                        ) {
                            Text(text = "Supprimer", style = MaterialTheme.typography.labelLarge)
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
                    cornerRadiusDp = 24,
                    modifier = Modifier.size(216.dp)
                )

                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis
                )

                val artistLabel = header?.artist?.takeIf { it.isNotBlank() }
                if (artistLabel != null) {
                    Text(
                        text = artistLabel,
                        style = MaterialTheme.typography.titleSmall,
                        color = colorScheme.primary,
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
                        color = colorScheme.onSurfaceVariant,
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
                    Button(
                        enabled = trackList.isNotEmpty(),
                        onClick = { onPlayAll(trackList, 0, false) },
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = colorScheme.primary,
                            contentColor = colorScheme.onPrimary
                        ),
                        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 12.dp),
                        modifier = Modifier.heightIn(min = 46.dp)
                    ) {
                        SeaowIcons.PlayPause(playing = false, size = 16.dp, tint = colorScheme.onPrimary)
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(text = "Écouter", style = MaterialTheme.typography.labelLarge)
                    }

                    FilledTonalButton(
                        enabled = trackList.isNotEmpty(),
                        onClick = { onPlayAll(trackList, 0, true) },
                        shape = CircleShape,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = colorScheme.secondaryContainer,
                            contentColor = colorScheme.onSecondaryContainer
                        ),
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                        modifier = Modifier.heightIn(min = 46.dp)
                    ) {
                        Text(text = "⇄ Smart", style = MaterialTheme.typography.labelLarge)
                    }

                    FilledTonalIconButton(
                        enabled = !state.downloading,
                        onClick = onToggleDownloadCollection,
                        colors = IconButtonDefaults.filledTonalIconButtonColors(
                            containerColor = colorScheme.surfaceContainerHigh,
                            contentColor = colorScheme.onSurface
                        ),
                        modifier = Modifier.size(46.dp)
                    ) {
                        if (state.downloading) {
                            CircularProgressIndicator(
                                color = colorScheme.primary,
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
                        FilledTonalIconButton(
                            enabled = !state.mutating,
                            onClick = onToggleSaveLibrary,
                            colors = IconButtonDefaults.filledTonalIconButtonColors(
                                containerColor = colorScheme.surfaceContainerHigh,
                                contentColor = colorScheme.onSurface
                            ),
                            modifier = Modifier.size(46.dp)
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
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            }
        } else if (!state.error.isNullOrBlank() && trackRows.isEmpty()) {
            item(key = "colError") {
                Text(
                    text = state.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.error,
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
                        FilledTonalButton(
                            enabled = !state.loadingMore,
                            onClick = onLoadMore,
                            shape = CircleShape
                        ) {
                            Text(
                                text = if (state.loadingMore) "Chargement…" else "Charger plus",
                                style = MaterialTheme.typography.labelLarge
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
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = { Text("Renommer la playlist", color = colorScheme.onSurface) },
            text = {
                OutlinedTextField(
                    value = renameDraft,
                    onValueChange = { renameDraft = it },
                    singleLine = true,
                    shape = MaterialTheme.shapes.medium,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = colorScheme.surfaceContainerHighest,
                        unfocusedContainerColor = colorScheme.surfaceContainer,
                        focusedBorderColor = colorScheme.primary,
                        unfocusedBorderColor = colorScheme.outlineVariant,
                        cursorColor = colorScheme.primary
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        renameDialogOpen = false
                        onRenamePlaylist(renameDraft)
                    },
                    shape = CircleShape
                ) {
                    Text("Enregistrer")
                }
            },
            dismissButton = {
                TextButton(onClick = { renameDialogOpen = false }) {
                    Text("Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }

    if (deleteConfirmOpen) {
        AlertDialog(
            onDismissRequest = { deleteConfirmOpen = false },
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = { Text("Supprimer la playlist ?", color = colorScheme.onSurface) },
            text = {
                Text(
                    text = "« $title » sera supprimée définitivement de votre compte.",
                    color = colorScheme.onSurfaceVariant
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        deleteConfirmOpen = false
                        onDeletePlaylist()
                    },
                    shape = CircleShape,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colorScheme.error,
                        contentColor = colorScheme.onError
                    )
                ) {
                    Text("Supprimer")
                }
            },
            dismissButton = {
                TextButton(onClick = { deleteConfirmOpen = false }) {
                    Text("Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }
}
