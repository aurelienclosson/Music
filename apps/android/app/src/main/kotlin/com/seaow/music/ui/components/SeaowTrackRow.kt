package com.seaow.music.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor

/**
 * Canonical track row for Seaow Music Native Android (Jetpack Compose).
 *
 * Enforces the validated `Seaow Music · Mobile UI` Penpot track-row invariants:
 * - Rounded `48dp` artwork tile with active crimson equalizer indicator when playing.
 * - Inline green **`download-done`** (`↓✓` `$accent-success`) badge immediately before artist metadata
 *   when the track is encrypted offline in `.seao` v2 storage.
 * - Uniform right action cluster **`[ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ]`** on every single track row, with
 *   every action button guaranteeing **`>= 40dp`** (`42dp`) touch targets.
 */
data class SeaowTrackRowItem(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val durationSeconds: Int = 0,
    val coverHue: Float = 345f,
    val isLiked: Boolean = false,
    val isInPlaylist: Boolean = false,
    val isDownloaded: Boolean = false,
    val isExplicit: Boolean = false
)

@Composable
fun SeaowTrackRow(
    track: SeaowTrackRowItem,
    isCurrentTrack: Boolean,
    isPlaying: Boolean,
    onPlayTrack: (SeaowTrackRowItem) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    rankNumber: Int? = null
) {
    val palette = SeaowTheme.palette
    val rowShape = RoundedCornerShape(16.dp)
    val rowBg = if (isCurrentTrack) {
        palette.accentCrimsonSoft.toComposeColor()
    } else {
        Color.Transparent
    }
    val titleColor = if (isCurrentTrack) {
        palette.accentCrimson.toComposeColor()
    } else {
        palette.inkPrimary.toComposeColor()
    }

    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp)
            .clip(rowShape)
            .background(rowBg)
            .clickable(role = Role.Button) { onPlayTrack(track) }
            .padding(start = 10.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        if (rankNumber != null) {
            Box(
                modifier = Modifier.width(24.dp),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = rankNumber.toString(),
                    style = MaterialTheme.typography.titleSmall,
                    color = if (isCurrentTrack) {
                        palette.accentCrimson.toComposeColor()
                    } else {
                        palette.inkMuted.toComposeColor()
                    }
                )
            }
            Spacer(modifier = Modifier.width(6.dp))
        }

        TrackCoverTile(
            hue = track.coverHue,
            isCurrentTrack = isCurrentTrack,
            isPlaying = isPlaying
        )

        Spacer(modifier = Modifier.width(12.dp))

        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.Center
        ) {
            Text(
                text = track.title,
                style = MaterialTheme.typography.titleSmall,
                color = titleColor,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp)
            ) {
                if (track.isDownloaded) {
                    SeaowIcons.DownloadDone(size = 15.dp)
                }
                val subtitleText = if (track.album.isNotBlank()) {
                    "${track.artist} · ${track.album}"
                } else {
                    track.artist
                }
                Text(
                    text = subtitleText,
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.inkSecondary.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }

        Spacer(modifier = Modifier.width(4.dp))

        // Uniform action cluster: [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ ⋮ ] (>= 40dp touch targets)
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(0.dp)
        ) {
            TrackActionIconButton(
                label = if (track.isLiked) "Retirer des titres likés" else "Aimer ce titre",
                onClick = { onToggleLike(track) }
            ) {
                SeaowIcons.Heart(liked = track.isLiked, size = 19.dp)
            }

            TrackActionIconButton(
                label = if (track.isInPlaylist) "Déjà dans une playlist" else "Ajouter à une playlist",
                onClick = { onAddToPlaylist(track) }
            ) {
                if (track.isInPlaylist) {
                    SeaowIcons.PlaylistDone(size = 19.dp)
                } else {
                    SeaowIcons.ListPlus(size = 19.dp)
                }
            }

            TrackActionIconButton(
                label = "Plus d'options pour ${track.title}",
                onClick = { onOpenOverflow(track) }
            ) {
                SeaowIcons.MoreVertical(size = 19.dp)
            }
        }
    }
}

@Composable
private fun TrackActionIconButton(
    label: String,
    onClick: () -> Unit,
    content: @Composable () -> Unit
) {
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp
    Box(
        modifier = Modifier
            .sizeIn(minWidth = minTouch, minHeight = minTouch)
            .size(42.dp)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center
    ) {
        content()
    }
}

@Composable
fun TrackCoverTile(
    hue: Float,
    isCurrentTrack: Boolean,
    isPlaying: Boolean,
    modifier: Modifier = Modifier,
    tileSizeDp: Int = 48,
    cornerRadiusDp: Int = 11
) {
    val palette = SeaowTheme.palette
    val normalizedHue = ((hue % 360f) + 360f) % 360f
    val c1 = Color.hsv(normalizedHue, 0.58f, if (palette.isDark) 0.42f else 0.78f)
    val c2 = Color.hsv((normalizedHue + 38f) % 360f, 0.66f, if (palette.isDark) 0.22f else 0.56f)

    Box(
        modifier = modifier
            .size(tileSizeDp.dp)
            .clip(RoundedCornerShape(cornerRadiusDp.dp))
            .background(Brush.linearGradient(listOf(c1, c2))),
        contentAlignment = Alignment.Center
    ) {
        if (isCurrentTrack) {
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .background(Color.Black.copy(alpha = 0.42f)),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.EqualizerBars(playing = isPlaying)
            }
        }
    }
}
