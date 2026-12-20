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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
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
 * Live Mobile Library screen (`Bibliothèque`, Penpot `Seaow Music · Mobile UI`).
 *
 * Wired directly to `FfiSeaowRuntime.libraryJson(...)`, `playlistTracksJson("LM")`, real `.seao` v2
 * `offlineSnapshotJson()`, and inline `playlistCreate(...)` dialog.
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
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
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
            .background(palette.background.toComposeColor())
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
                    color = palette.inkPrimary.toComposeColor()
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(
                        modifier = Modifier
                            .heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.accentCrimsonSoft.toComposeColor())
                            .clickable(role = Role.Button) {
                                createDraft = ""
                                createDialogOpen = true
                            }
                            .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "+ Playlist",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.accentCrimson.toComposeColor()
                        )
                    }
                    Box(
                        modifier = Modifier
                            .heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .clickable(role = Role.Button, onClick = onOpenSettings)
                            .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Paramètres",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.inkPrimary.toComposeColor()
                        )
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
                    Box(
                        modifier = Modifier
                            .heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(
                                if (active) palette.inkPrimary.toComposeColor()
                                else palette.surfaceContainer.toComposeColor()
                            )
                            .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(999.dp))
                            .clickable(role = Role.Tab) { selectedTab = tab }
                            .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 9f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = tab.label,
                            style = MaterialTheme.typography.labelLarge,
                            color = if (active) palette.background.toComposeColor()
                            else palette.inkPrimary.toComposeColor()
                        )
                    }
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
                    onClick = { selectedTab = LibraryFilterTab.LIKED }
                ) {
                    SeaowIcons.Heart(liked = true, size = 22.dp)
                }

                PinnedLibraryCard(
                    title = "Hors ligne (.seao v2)",
                    subtitle = "${offlineTracks.size} titres · $offlineMb",
                    onClick = { selectedTab = LibraryFilterTab.OFFLINE }
                ) {
                    SeaowIcons.DownloadDone(size = 22.dp)
                }
            }
        }

        if (libraryState.loading && collections.isEmpty() && likedTracks.isEmpty() && offlineTracks.isEmpty()) {
            item(key = "libLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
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
                    color = palette.inkPrimary.toComposeColor(),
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
                        color = palette.inkSecondary.toComposeColor(),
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
            containerColor = palette.surfaceElevated.toComposeColor(),
            title = { Text("Nouvelle playlist", color = palette.inkPrimary.toComposeColor()) },
            text = {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.surfaceContainer.toComposeColor())
                        .padding(horizontal = 14.dp, vertical = 12.dp)
                ) {
                    if (createDraft.isEmpty()) {
                        Text(
                            text = "Titre de la playlist…",
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.inkMuted.toComposeColor()
                        )
                    }
                    BasicTextField(
                        value = createDraft,
                        onValueChange = { createDraft = it },
                        singleLine = true,
                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                        cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = createDraft.isNotBlank(),
                    onClick = {
                        val name = createDraft.trim()
                        createDialogOpen = false
                        onCreatePlaylist(name)
                    }
                ) {
                    Text("Créer", color = palette.accentCrimson.toComposeColor())
                }
            },
            dismissButton = {
                TextButton(onClick = { createDialogOpen = false }) {
                    Text("Annuler", color = palette.inkSecondary.toComposeColor())
                }
            }
        )
    }
}

@Composable
private fun PinnedLibraryCard(
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    leadingIcon: @Composable () -> Unit
) {
    val palette = SeaowTheme.palette
    val shape = RoundedCornerShape(18.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 64.dp)
            .clip(shape)
            .background(palette.surfaceElevated.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(44.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(palette.surfaceContainerHigh.toComposeColor()),
            contentAlignment = Alignment.Center
        ) {
            leadingIcon()
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                color = palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkSecondary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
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
    val palette = SeaowTheme.palette
    val shape = RoundedCornerShape(16.dp)
    val isArtist = entry.kind == FfiItemKind.ARTIST || entry.kind == FfiItemKind.PROFILE
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .clip(shape)
            .background(palette.surfaceContainerLow.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        SeaowArtworkImage(
            coverUrl = entry.cover,
            hue = stableHueForId(entry.id),
            contentDescription = entry.title,
            cornerRadiusDp = if (isArtist) 999 else 11,
            modifier = Modifier.size(46.dp)
        )
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = entry.title,
                style = MaterialTheme.typography.titleSmall,
                color = palette.inkPrimary.toComposeColor(),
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
                    color = palette.inkSecondary.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        Text("›", style = MaterialTheme.typography.headlineSmall, color = palette.inkMuted.toComposeColor())
    }
}
