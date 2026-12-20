package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRowItem

/**
 * Native Compose track overflow action sheet (`⋮`) replacing legacy DevicesSheet misrouting.
 *
 * Actions: Play Next, Add to Queue, Add to Playlist, Toggle Like, Download / Remove `.seao` v2
 * Offline, Go to Album, and Go to Artist.
 */
@Composable
fun TrackOverflowSheet(
    track: SeaowTrackRowItem,
    onPlayNext: (SeaowTrackRowItem) -> Unit,
    onAddToQueue: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onToggleDownload: (SeaowTrackRowItem) -> Unit,
    onGoToAlbum: ((albumId: String, title: String) -> Unit)?,
    onGoToArtist: ((artistId: String, name: String) -> Unit)?,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val sheetShape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.modalScrim.toComposeColor())
            .clickable(onClick = onDismiss),
        contentAlignment = Alignment.BottomCenter
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 480.dp)
                .fillMaxWidth()
                .clip(sheetShape)
                .background(palette.surfaceElevated.toComposeColor())
                .border(1.dp, palette.borderHairline.toComposeColor(), sheetShape)
                .clickable(enabled = false) {}
                .padding(horizontal = 20.dp, vertical = 14.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .width(40.dp)
                    .height(4.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.inkMuted.toComposeColor().copy(alpha = 0.35f))
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 8.dp),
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
                        color = palette.inkPrimary.toComposeColor(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = track.artist,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(palette.borderHairline.toComposeColor())
            )

            OverflowActionRow(
                label = "Lire ensuite",
                onClick = { onPlayNext(track); onDismiss() }
            ) { SeaowIcons.Skip(forward = true, size = 18.dp) }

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
                label = if (track.isDownloaded) "Supprimer du stockage hors ligne" else "Télécharger hors ligne (.seao v2)",
                onClick = { onToggleDownload(track); onDismiss() }
            ) {
                if (track.isDownloaded) SeaowIcons.DownloadDone(size = 18.dp)
                else SeaowIcons.DownloadIdle(size = 18.dp)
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
                    Text("◎", style = MaterialTheme.typography.titleMedium, color = palette.inkSecondary.toComposeColor())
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
                    Text("♪", style = MaterialTheme.typography.titleMedium, color = palette.inkSecondary.toComposeColor())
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
    val palette = SeaowTheme.palette
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 50.dp)
            .clip(RoundedCornerShape(14.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp)
    ) {
        Box(modifier = Modifier.size(24.dp), contentAlignment = Alignment.Center) {
            leadingIcon()
        }
        Text(
            text = label,
            style = MaterialTheme.typography.bodyLarge,
            color = palette.inkPrimary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis
        )
    }
}
