package com.seaow.music.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRowItem

/**
 * Native Compose track overflow M3 [ModalBottomSheet] (`⋮`) with M3 [ListItem] actions.
 *
 * Actions: Play Next, Add to Queue, Add to Playlist, Toggle Like, Download / Remove `.seao` v2
 * Offline, Go to Album, and Go to Artist.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TrackOverflowSheet(
    track: SeaowTrackRowItem,
    sleepTimer: SleepTimerUiState,
    onPlayNext: (SeaowTrackRowItem) -> Unit,
    onAddToQueue: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onToggleDownload: (SeaowTrackRowItem) -> Unit,
    onOpenSleepTimer: () -> Unit,
    onShareTrack: (SeaowTrackRowItem) -> Unit,
    onGoToAlbum: ((albumId: String, title: String) -> Unit)?,
    onGoToArtist: ((artistId: String, name: String) -> Unit)?,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        modifier = modifier,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        containerColor = colorScheme.surfaceContainerHigh,
        scrimColor = palette.modalScrim.toComposeColor()
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                SeaowArtworkImage(
                    coverUrl = track.coverUrl,
                    hue = track.coverHue,
                    contentDescription = track.title,
                    cornerRadiusDp = 12,
                    modifier = Modifier.size(52.dp)
                )
                Spacer(modifier = Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.titleMedium,
                        color = colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = track.artist,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            HorizontalDivider(
                color = colorScheme.outlineVariant,
                modifier = Modifier.padding(vertical = 6.dp)
            )

            OverflowActionRow(
                label = "Lire ensuite",
                onClick = { onPlayNext(track); onDismiss() }
            ) { SeaowIcons.Skip(forward = true, size = 18.dp, tint = colorScheme.onSurfaceVariant) }

            OverflowActionRow(
                label = "Ajouter à la file d'attente",
                onClick = { onAddToQueue(track); onDismiss() }
            ) { SeaowIcons.ListPlus(size = 18.dp) }

            OverflowActionRow(
                label = if (track.isInPlaylist) "Gérer dans les playlists" else "Ajouter à une playlist",
                onClick = { onAddToPlaylist(track) }
            ) {
                if (track.isInPlaylist) SeaowIcons.PlaylistDone(size = 18.dp)
                else SeaowIcons.ListPlus(size = 18.dp)
            }

            OverflowActionRow(
                label = if (track.isLiked) "Retirer des titres likés" else "Ajouter aux titres likés",
                onClick = { onToggleLike(track); onDismiss() }
            ) { SeaowIcons.Heart(liked = track.isLiked, size = 18.dp) }

            OverflowActionRow(
                label = if (track.isDownloaded) "Supprimer le téléchargement" else "Télécharger",
                onClick = { onToggleDownload(track); onDismiss() }
            ) {
                if (track.isDownloaded) SeaowIcons.DownloadDone(size = 18.dp)
                else SeaowIcons.DownloadIdle(size = 18.dp)
            }

            val timerLabel = if (sleepTimer.active) {
                if (sleepTimer.endOfTrack) "Minuteur de veille · Fin du titre"
                else "Minuteur de veille · %d:%02d".format(sleepTimer.remainingSeconds / 60, sleepTimer.remainingSeconds % 60)
            } else {
                "Minuteur de veille"
            }
            OverflowActionRow(
                label = timerLabel,
                onClick = { onDismiss(); onOpenSleepTimer() }
            ) {
                SeaowIcons.SleepMoon(
                    size = 18.dp,
                    tint = if (sleepTimer.active) colorScheme.primary else colorScheme.onSurfaceVariant
                )
            }

            OverflowActionRow(
                label = "Partager",
                onClick = { onDismiss(); onShareTrack(track) }
            ) {
                SeaowIcons.Share(size = 18.dp, tint = colorScheme.onSurfaceVariant)
            }

            if (!track.albumId.isNullOrBlank() && onGoToAlbum != null) {
                val aid = track.albumId
                val albumTitle = track.album.ifBlank { "Album" }
                OverflowActionRow(
                    label = "Aller à l'album",
                    onClick = {
                        onDismiss()
                        onGoToAlbum(aid, albumTitle)
                    }
                ) {
                    SeaowIcons.AlbumDisc(size = 18.dp, tint = colorScheme.onSurfaceVariant)
                }
            }

            if (!track.artistId.isNullOrBlank() && onGoToArtist != null) {
                val artistId = track.artistId
                val artistName = track.artist.ifBlank { "Artiste" }
                OverflowActionRow(
                    label = "Aller à l'artiste",
                    onClick = {
                        onDismiss()
                        onGoToArtist(artistId, artistName)
                    }
                ) {
                    SeaowIcons.ArtistPerson(size = 18.dp, tint = colorScheme.onSurfaceVariant)
                }
            }
        }
    }
}

@Composable
private fun OverflowActionRow(
    label: String,
    onClick: () -> Unit,
    leadingIcon: @Composable () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    ListItem(
        headlineContent = {
            Text(
                text = label,
                style = MaterialTheme.typography.bodyLarge,
                color = colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        },
        leadingContent = {
            Box(modifier = Modifier.size(24.dp), contentAlignment = Alignment.Center) {
                leadingIcon()
            }
        },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier
            .fillMaxWidth()
            .clip(MaterialTheme.shapes.medium)
            .clickable(role = Role.Button, onClick = onClick)
    )
}
