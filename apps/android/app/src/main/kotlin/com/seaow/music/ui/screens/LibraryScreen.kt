package com.seaow.music.ui.screens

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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.LibraryUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem
import java.util.Locale

/**
 * Live Mobile Library screen (`Bibliothèque`, Espresso × Material 3 Expressive).
 *
 * Uses M3 [FilledTonalButton] header actions, M3 [FilterChip] (`secondaryContainer`),
 * M3 [ElevatedCard] pinned collections, M3 [Card] entries, and M3 [AlertDialog] with
 * [OutlinedTextField] for inline playlist creation.
 */
private enum class LibraryFilterTab(val label: String) {
    ALL("Tout"),
    PLAYLISTS("Playlists"),
    LIKED("Titres likés"),
    OFFLINE("Hors ligne")
}

@Composable
fun LibraryScreen(
    libraryState: LibraryUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onCreatePlaylist: (title: String) -> Unit,
    onPlayTracks: (List<FfiTrack>, Int, Boolean) -> Unit,
    onOpenCollection: (String, String, String, String, String?) -> Unit,
    onOpenArtist: (String, String, String?) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 164
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    var selectedTab by rememberSaveable { mutableStateOf(LibraryFilterTab.ALL) }
    var createDialogOpen by remember { mutableStateOf(false) }
    var createDraft by remember { mutableStateOf("") }

    val offlineSnap = libraryState.offlineSnapshot
    val offlineIds = offlineSnap.downloadedTrackIds
    val offlineTracks = remember(offlineSnap.tracks) { offlineSnap.tracks.map { it.entry } }
    val likedTracks = libraryState.likedTracks
    val collections = remember(libraryState.entries) {
        libraryState.entries.filter { it.kind != FfiItemKind.TRACK && it.kind != FfiItemKind.EPISODE }
    }
    val offlineMb = String.format(Locale.ROOT, "%.1f Mo", offlineSnap.totalBytes / (1024.0 * 1024.0))

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        item(key = "libraryHeader") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "Bibliothèque",
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilledTonalButton(
                        onClick = {
                            createDraft = ""
                            createDialogOpen = true
                        },
                        shape = CircleShape,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = colorScheme.primaryContainer,
                            contentColor = colorScheme.onPrimaryContainer
                        ),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                    ) {
                        Text(text = "+ Playlist", style = MaterialTheme.typography.labelLarge)
                    }
                    FilledTonalButton(
                        onClick = onOpenSettings,
                        shape = CircleShape,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = colorScheme.surfaceContainerHigh,
                            contentColor = colorScheme.onSurface
                        ),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                    ) {
                        Text(text = "Paramètres", style = MaterialTheme.typography.labelLarge)
                    }
                }
            }
        }

        item(key = "libraryFilterRow") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                LibraryFilterTab.entries.forEach { tab ->
                    val active = tab == selectedTab
                    FilterChip(
                        selected = active,
                        onClick = { selectedTab = tab },
                        label = { Text(text = tab.label, style = MaterialTheme.typography.labelLarge) },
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

        item(key = "pinnedCollections") {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                PinnedLibraryCard(
                    title = "Titres likés",
                    subtitle = "${likedTracks.size} titres",
                    iconContainerColor = colorScheme.primaryContainer,
                    onClick = { selectedTab = LibraryFilterTab.LIKED }
                ) {
                    SeaowIcons.Heart(liked = true, size = 22.dp)
                }

                PinnedLibraryCard(
                    title = "Hors ligne (.seao v2)",
                    subtitle = "${offlineTracks.size} titres · $offlineMb",
                    iconContainerColor = palette.accentSuccessSoft.toComposeColor(),
                    onClick = { selectedTab = LibraryFilterTab.OFFLINE }
                ) {
                    SeaowIcons.DownloadDone(size = 22.dp)
                }
            }
        }

        if (libraryState.loading && collections.isEmpty() && likedTracks.isEmpty() && offlineTracks.isEmpty()) {
            item(key = "libLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            }
        }

        if (selectedTab == LibraryFilterTab.ALL || selectedTab == LibraryFilterTab.PLAYLISTS) {
            items(items = collections, key = { "lib_col_${it.kind}_${it.id}" }) { entry ->
                LibraryEntryRow(
                    entry = entry,
                    isDownloaded = entry.id in offlineSnap.downloadedCollectionIds,
                    onClick = {
                        if (entry.kind == FfiItemKind.ARTIST || entry.kind == FfiItemKind.PROFILE) {
                            onOpenArtist(entry.id, entry.title, entry.cover)
                        } else {
                            val kindStr = when (entry.kind) {
                                FfiItemKind.ALBUM -> "album"
                                FfiItemKind.PODCAST -> "podcast"
                                else -> "playlist"
                            }
                            onOpenCollection(kindStr, entry.id, entry.title, entry.subtitle, entry.cover)
                        }
                    },
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }
        }

        if (selectedTab == LibraryFilterTab.OFFLINE && offlineSnap.collections.isNotEmpty()) {
            items(items = offlineSnap.collections, key = { "off_col_${it.id}" }) { col ->
                val synth = FfiTrack(
                    kind = if (col.kind == "album") FfiItemKind.ALBUM else FfiItemKind.PLAYLIST,
                    id = col.id,
                    title = col.title,
                    subtitle = "${col.downloadedCount}/${col.totalCount} titres hors ligne",
                    cover = col.cover
                )
                LibraryEntryRow(
                    entry = synth,
                    isDownloaded = true,
                    onClick = { onOpenCollection(col.kind, col.id, col.title, col.subtitle, col.cover) },
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }
        }

        if (selectedTab != LibraryFilterTab.PLAYLISTS) {
            val shownTracks = when (selectedTab) {
                LibraryFilterTab.LIKED -> likedTracks
                LibraryFilterTab.OFFLINE -> offlineTracks
                else -> likedTracks.take(15)
            }
            item(key = "tracksSectionHeader") {
                Text(
                    text = when (selectedTab) {
                        LibraryFilterTab.LIKED -> "Vos coups de cœur (${likedTracks.size})"
                        LibraryFilterTab.OFFLINE -> "Téléchargés sur cet appareil (${offlineTracks.size})"
                        else -> "Titres récents"
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = colorScheme.onSurface,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)
                )
            }

            if (shownTracks.isEmpty()) {
                item(key = "emptyTracksHint") {
                    Text(
                        text = if (selectedTab == LibraryFilterTab.OFFLINE) {
                            "Aucun titre téléchargé hors ligne pour le moment."
                        } else {
                            "Aucun titre dans cette section."
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp)
                    )
                }
            } else {
                itemsIndexed(
                    items = shownTracks,
                    key = { idx, tr -> "lib_tr_${selectedTab.name}_${idx}_${tr.id}" }
                ) { index, track ->
                    val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineIds)
                    SeaowTrackRow(
                        track = row,
                        isCurrentTrack = row.id == currentTrackId,
                        isPlaying = isPlaying,
                        onPlayTrack = { onPlayTracks(shownTracks, index, false) },
                        onToggleLike = onToggleLike,
                        onAddToPlaylist = onAddToPlaylist,
                        onOpenOverflow = onOpenTrackOverflow,
                        modifier = Modifier.padding(horizontal = 10.dp)
                    )
                }
            }
        }
    }

    if (createDialogOpen) {
        AlertDialog(
            onDismissRequest = { createDialogOpen = false },
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = { Text("Nouvelle playlist", color = colorScheme.onSurface) },
            text = {
                OutlinedTextField(
                    value = createDraft,
                    onValueChange = { createDraft = it },
                    singleLine = true,
                    shape = MaterialTheme.shapes.medium,
                    placeholder = {
                        Text(
                            text = "Titre de la playlist…",
                            style = MaterialTheme.typography.bodyMedium,
                            color = colorScheme.onSurfaceVariant
                        )
                    },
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
                    enabled = createDraft.isNotBlank(),
                    onClick = {
                        val name = createDraft.trim()
                        createDialogOpen = false
                        onCreatePlaylist(name)
                    },
                    shape = CircleShape
                ) {
                    Text("Créer")
                }
            },
            dismissButton = {
                TextButton(onClick = { createDialogOpen = false }) {
                    Text("Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }
}

@Composable
private fun PinnedLibraryCard(
    title: String,
    subtitle: String,
    iconContainerColor: Color,
    onClick: () -> Unit,
    leadingIcon: @Composable () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    ElevatedCard(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.elevatedCardColors(containerColor = colorScheme.surfaceContainer),
        modifier = Modifier.fillMaxWidth()
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 66.dp)
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(MaterialTheme.shapes.medium)
                    .background(iconContainerColor),
                contentAlignment = Alignment.Center
            ) {
                leadingIcon()
            }
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
    }
}

@Composable
private fun LibraryEntryRow(
    entry: FfiTrack,
    isDownloaded: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val isArtist = entry.kind == FfiItemKind.ARTIST || entry.kind == FfiItemKind.PROFILE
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
                coverUrl = entry.cover,
                hue = stableHueForId(entry.id),
                contentDescription = entry.title,
                cornerRadiusDp = if (isArtist) 999 else 12,
                modifier = Modifier.size(46.dp)
            )
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = entry.title,
                    style = MaterialTheme.typography.titleSmall,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp)
                ) {
                    if (isDownloaded) {
                        SeaowIcons.DownloadDone(size = 14.dp)
                    }
                    Text(
                        text = entry.subtitle.ifBlank { entry.artist.ifBlank { "Collection" } },
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            Text("›", style = MaterialTheme.typography.headlineSmall, color = colorScheme.onSurfaceVariant)
        }
    }
}
