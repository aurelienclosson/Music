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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem

/**
 * Mobile Library screen (`Bibliothèque`, Penpot `Seaow Music · Mobile UI`).
 *
 * Provides one-tap access to `Titres likés`, encrypted `.seao` v2 offline downloads (`Hors ligne`
 * under `Seaow/Music/offline`), and user playlists while preserving uniform [SeaowTrackRow] actions.
 */
data class SeaowPlaylistSummary(
    val id: String,
    val title: String,
    val trackCount: Int,
    val isDownloaded: Boolean
)

private enum class LibraryFilterTab(val label: String) {
    ALL("Tout"),
    PLAYLISTS("Playlists"),
    LIKED("Titres likés"),
    OFFLINE("Hors ligne")
}

@Composable
fun LibraryScreen(
    playlists: List<SeaowPlaylistSummary>,
    libraryTracks: List<SeaowTrackRowItem>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onPlayTrack: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 156
) {
    val palette = SeaowTheme.palette
    var selectedTab by rememberSaveable { mutableStateOf(LibraryFilterTab.ALL) }

    val likedTracks = libraryTracks.filter { it.isLiked }
    val offlineTracks = libraryTracks.filter { it.isDownloaded }
    val visibleTracks = when (selectedTab) {
        LibraryFilterTab.LIKED -> likedTracks
        LibraryFilterTab.OFFLINE -> offlineTracks
        else -> libraryTracks
    }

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
                    subtitle = "${offlineTracks.size} titres · Seaow/Music/offline",
                    onClick = { selectedTab = LibraryFilterTab.OFFLINE }
                ) {
                    SeaowIcons.DownloadDone(size = 22.dp)
                }
            }
        }

        if (selectedTab == LibraryFilterTab.ALL || selectedTab == LibraryFilterTab.PLAYLISTS) {
            items(items = playlists, key = { "pl_${it.id}" }) { playlist ->
                PlaylistSummaryRow(
                    playlist = playlist,
                    onClick = { visibleTracks.firstOrNull()?.let(onPlayTrack) },
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }
        }

        if (selectedTab != LibraryFilterTab.PLAYLISTS) {
            item(key = "tracksSectionHeader") {
                Text(
                    text = when (selectedTab) {
                        LibraryFilterTab.LIKED -> "Vos coups de cœur"
                        LibraryFilterTab.OFFLINE -> "Téléchargés sur cet appareil"
                        else -> "Titres sauvegardés"
                    },
                    style = MaterialTheme.typography.titleMedium,
                    color = palette.inkPrimary.toComposeColor(),
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)
                )
            }

            items(items = visibleTracks, key = { "lib_${it.id}" }) { track ->
                SeaowTrackRow(
                    track = track,
                    isCurrentTrack = track.id == currentTrackId,
                    isPlaying = isPlaying,
                    onPlayTrack = onPlayTrack,
                    onToggleLike = onToggleLike,
                    onAddToPlaylist = onAddToPlaylist,
                    onOpenOverflow = onOpenTrackOverflow,
                    modifier = Modifier.padding(horizontal = 10.dp)
                )
            }
        }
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
private fun PlaylistSummaryRow(
    playlist: SeaowPlaylistSummary,
    onClick: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val shape = RoundedCornerShape(16.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 58.dp)
            .clip(shape)
            .background(palette.surfaceContainerLow.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(palette.accentCrimsonSoft.toComposeColor()),
            contentAlignment = Alignment.Center
        ) {
            SeaowIcons.PlaylistDone(size = 18.dp)
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = playlist.title,
                style = MaterialTheme.typography.titleSmall,
                color = palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                if (playlist.isDownloaded) {
                    SeaowIcons.DownloadDone(size = 14.dp)
                }
                Text(
                    text = "${playlist.trackCount} titres",
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.inkSecondary.toComposeColor()
                )
            }
        }
    }
}
