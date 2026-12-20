package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.AndroidArtworkPolicy
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.ui.LibraryUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * Mobile Library screen (`Bibliothèque` — Espresso × Material 3 Expressive).
 *
 * Canonical 5-tab layout (`Playlists · Titres · Albums · Artistes · Téléchargés`) with
 * responsive 2-column rounded grids (`16.dp` covers / `CircleShape` artist avatars) and
 * clean track lists.
 */
private enum class LibraryFilterTab(val frLabel: String, val enLabel: String) {
    PLAYLISTS("Playlists", "Playlists"),
    SONGS("Titres", "Songs"),
    ALBUMS("Albums", "Albums"),
    ARTISTS("Artistes", "Artists"),
    DOWNLOADED("Téléchargés", "Downloaded")
}

@Composable
fun LibraryScreen(
    libraryState: LibraryUiState,
    appLanguage: String,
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
    val isEn = appLanguage == "en"
    val colorScheme = MaterialTheme.colorScheme
    var selectedTab by rememberSaveable { mutableStateOf(LibraryFilterTab.PLAYLISTS) }
    var createDialogOpen by remember { mutableStateOf(false) }
    var createDraft by remember { mutableStateOf("") }

    val offlineSnap = libraryState.offlineSnapshot
    val offlineIds = offlineSnap.downloadedTrackIds
    val offlineTracks = remember(offlineSnap.tracks) { offlineSnap.tracks.map { it.entry } }
    val likedTracks = libraryState.likedTracks

    val playlists = remember(libraryState.entries) {
        libraryState.entries.filter { it.kind == FfiItemKind.PLAYLIST || it.kind == FfiItemKind.PODCAST }
    }
    val albums = remember(libraryState.entries) {
        libraryState.entries.filter { it.kind == FfiItemKind.ALBUM }
    }
    val artists = remember(libraryState.entries) {
        libraryState.entries.filter { it.kind == FfiItemKind.ARTIST || it.kind == FfiItemKind.PROFILE }
    }

    val openGridEntry: (FfiTrack) -> Unit = { entry ->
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
    }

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
                    text = if (isEn) "Library" else "Bibliothèque",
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
                        Text(
                            text = if (isEn) "Settings" else "Paramètres",
                            style = MaterialTheme.typography.labelLarge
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
                    FilterChip(
                        selected = active,
                        onClick = { selectedTab = tab },
                        label = {
                            Text(
                                text = if (isEn) tab.enLabel else tab.frLabel,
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

        if (libraryState.loading && libraryState.entries.isEmpty() && likedTracks.isEmpty() && offlineTracks.isEmpty()) {
            item(key = "libLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            }
        } else {
            when (selectedTab) {
                LibraryFilterTab.PLAYLISTS, LibraryFilterTab.ALBUMS, LibraryFilterTab.ARTISTS -> {
                    val gridEntries = when (selectedTab) {
                        LibraryFilterTab.PLAYLISTS -> playlists
                        LibraryFilterTab.ALBUMS -> albums
                        else -> artists
                    }
                    if (gridEntries.isEmpty()) {
                        item(key = "libEmptyGrid_${selectedTab.name}") {
                            Text(
                                text = if (isEn) "Nothing here yet." else "Rien ici pour le moment.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp)
                            )
                        }
                    } else {
                        val rows = gridEntries.chunked(2)
                        itemsIndexed(
                            items = rows,
                            key = { idx, pair -> "lib_grid_${selectedTab.name}_${idx}_${pair.first().id}" }
                        ) { _, pair ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp),
                                horizontalArrangement = Arrangement.spacedBy(14.dp)
                            ) {
                                pair.forEach { entry ->
                                    LibraryGridTile(
                                        entry = entry,
                                        isDownloaded = entry.id in offlineSnap.downloadedCollectionIds,
                                        onClick = { openGridEntry(entry) },
                                        modifier = Modifier.weight(1f)
                                    )
                                }
                                if (pair.size == 1) {
                                    Spacer(modifier = Modifier.weight(1f))
                                }
                            }
                        }
                    }
                }
                LibraryFilterTab.SONGS, LibraryFilterTab.DOWNLOADED -> {
                    val shownTracks = if (selectedTab == LibraryFilterTab.DOWNLOADED) offlineTracks else likedTracks
                    if (selectedTab == LibraryFilterTab.DOWNLOADED && offlineSnap.collections.isNotEmpty()) {
                        val colRows = offlineSnap.collections.chunked(2)
                        itemsIndexed(
                            items = colRows,
                            key = { idx, pair -> "off_grid_${idx}_${pair.first().id}" }
                        ) { _, pair ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp),
                                horizontalArrangement = Arrangement.spacedBy(14.dp)
                            ) {
                                pair.forEach { col ->
                                    val synth = FfiTrack(
                                        kind = if (col.kind == "album") FfiItemKind.ALBUM else FfiItemKind.PLAYLIST,
                                        id = col.id,
                                        title = col.title,
                                        subtitle = "${col.downloadedCount} ${if (isEn) "tracks" else "titres"}",
                                        cover = col.cover
                                    )
                                    LibraryGridTile(
                                        entry = synth,
                                        isDownloaded = true,
                                        onClick = { onOpenCollection(col.kind, col.id, col.title, col.subtitle, col.cover) },
                                        modifier = Modifier.weight(1f)
                                    )
                                }
                                if (pair.size == 1) {
                                    Spacer(modifier = Modifier.weight(1f))
                                }
                            }
                        }
                    }

                    if (shownTracks.isEmpty()) {
                        item(key = "emptyTracksHint_${selectedTab.name}") {
                            Text(
                                text = if (selectedTab == LibraryFilterTab.DOWNLOADED) {
                                    if (isEn) "No downloaded songs yet." else "Aucun titre téléchargé pour le moment."
                                } else {
                                    if (isEn) "No songs in this section yet." else "Aucun titre dans cette section."
                                },
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp)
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
        }
    }

    if (createDialogOpen) {
        AlertDialog(
            onDismissRequest = { createDialogOpen = false },
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = {
                Text(
                    text = if (isEn) "New playlist" else "Nouvelle playlist",
                    color = colorScheme.onSurface
                )
            },
            text = {
                OutlinedTextField(
                    value = createDraft,
                    onValueChange = { createDraft = it },
                    singleLine = true,
                    shape = MaterialTheme.shapes.medium,
                    placeholder = {
                        Text(
                            text = if (isEn) "Playlist title…" else "Titre de la playlist…",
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
                    Text(if (isEn) "Create" else "Créer")
                }
            },
            dismissButton = {
                TextButton(onClick = { createDialogOpen = false }) {
                    Text(if (isEn) "Cancel" else "Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }
}

@Composable
private fun LibraryGridTile(
    entry: FfiTrack,
    isDownloaded: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val isArtist = entry.kind == FfiItemKind.ARTIST || entry.kind == FfiItemKind.PROFILE
    val coverCornerDp = if (isArtist) 999 else 16
    val coverShape = if (isArtist) CircleShape else RoundedCornerShape(16.dp)
    val sub = entry.subtitle.ifBlank { entry.artist }

    Column(
        modifier = modifier
            .clip(RoundedCornerShape(16.dp))
            .clickable(role = Role.Button, onClick = onClick),
        horizontalAlignment = if (isArtist) Alignment.CenterHorizontally else Alignment.Start,
        verticalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(coverShape)
        ) {
            SeaowArtworkImage(
                coverUrl = entry.cover,
                hue = stableHueForId(entry.id),
                contentDescription = entry.title,
                cornerRadiusDp = coverCornerDp,
                targetPx = AndroidArtworkPolicy.HIRES_ARTWORK_DIMENSION,
                modifier = Modifier.fillMaxSize()
            )
            if (isDownloaded && !isArtist) {
                Box(
                    modifier = Modifier
                        .align(Alignment.TopStart)
                        .padding(8.dp)
                        .size(26.dp)
                        .clip(CircleShape)
                        .background(colorScheme.background.copy(alpha = 0.90f)),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.DownloadDone(size = 15.dp)
                }
            }
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 2.dp),
            horizontalAlignment = if (isArtist) Alignment.CenterHorizontally else Alignment.Start,
            verticalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            Text(
                text = entry.title,
                fontFamily = SeaowFontFamily,
                fontSize = 14.sp,
                lineHeight = 18.sp,
                fontWeight = FontWeight.SemiBold,
                color = colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = if (isArtist) TextAlign.Center else TextAlign.Start
            )
            if (sub.isNotBlank()) {
                Text(
                    text = sub,
                    fontFamily = SeaowFontFamily,
                    fontSize = 12.sp,
                    lineHeight = 16.sp,
                    fontWeight = FontWeight.Normal,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = if (isArtist) TextAlign.Center else TextAlign.Start
                )
            }
        }
    }
}
