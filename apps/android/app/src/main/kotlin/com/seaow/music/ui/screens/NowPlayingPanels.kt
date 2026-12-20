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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.ui.LyricsUiState
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.toTrackRowItem

/**
 * 22h Synced Lyrics (`Paroles`, Screen 07) and Live Queue (`File d'attente`, Screen 08) panels
 * for [NowPlayingScreen] (1:1 `NowPlayingMobilePortrait.svelte` + Espresso/Crema M3 tokens).
 */
@Composable
internal fun NowPlayingLyricsBody(
    track: NativePlayerTrack,
    lyricsState: LyricsUiState,
    positionSeconds: Double,
    durationSeconds: Double,
    playing: Boolean,
    onClosePanel: () -> Unit,
    onToggleLikeCurrent: () -> Unit,
    onOpenPlaylistCurrent: () -> Unit,
    onSeekSeconds: (Double) -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val lines = lyricsState.lyrics.lines
    val synced = lyricsState.lyrics.synced
    val nowMs = (positionSeconds * 1000.0).toLong().coerceAtLeast(0L).toULong()
    val activeIdx = if (synced) lines.indexOfLast { (it.startMs ?: 0uL) <= nowMs }.coerceAtLeast(0) else -1
    val listState = rememberLazyListState()

    LaunchedEffect(activeIdx) {
        if (synced && activeIdx >= 0 && activeIdx < lines.size) {
            listState.animateScrollToItem((activeIdx - 2).coerceAtLeast(0))
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
    ) {
        NowPlayingPanelHeader(
            track = track,
            subtitle = track.artist,
            showTrackActions = true,
            onClosePanel = onClosePanel,
            onToggleLikeCurrent = onToggleLikeCurrent,
            onOpenPlaylistCurrent = onOpenPlaylistCurrent
        )

        Column(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
        ) {
            if (lyricsState.loading) {
                Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            } else if (lines.isEmpty()) {
                Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                    Text(
                        text = "Paroles indisponibles pour ce titre.",
                        style = MaterialTheme.typography.bodyLarge,
                        color = colorScheme.onSurfaceVariant
                    )
                }
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    contentPadding = PaddingValues(vertical = 44.dp),
                    verticalArrangement = Arrangement.spacedBy(18.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    itemsIndexed(lines) { idx, line ->
                        val isCurrent = !synced || idx == activeIdx
                        val raw = line.text.trim()
                        val isInstrumental = raw.isEmpty() || raw.all { ch ->
                            ch.isWhitespace() || ch == '♪' || ch == '♫' || ch == '…' || ch == '.' || ch == '*'
                        }
                        val displayText = if (isInstrumental) "• • •" else line.text
                        Text(
                            text = displayText,
                            fontFamily = SeaowFontFamily,
                            fontSize = if (synced && isCurrent) 24.sp else 19.sp,
                            lineHeight = if (synced && isCurrent) 32.sp else 26.sp,
                            fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.SemiBold,
                            textAlign = TextAlign.Center,
                            color = if (isCurrent) {
                                colorScheme.onSurface
                            } else {
                                colorScheme.onSurfaceVariant.copy(alpha = 0.48f)
                            },
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable(enabled = line.startMs != null) {
                                    line.startMs?.let { ms -> onSeekSeconds(ms.toDouble() / 1000.0) }
                                }
                        )
                    }
                }
            }

            PixelWaveScrubber(
                positionSeconds = positionSeconds,
                durationSeconds = durationSeconds,
                playing = playing,
                onSeekSeconds = onSeekSeconds,
                showTimestamps = false
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 8.dp, bottom = 4.dp),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(onClick = onSkipPrevious, modifier = Modifier.size(46.dp)) {
                    SeaowIcons.Skip(forward = false, size = 22.dp, tint = colorScheme.onSurface)
                }
                Spacer(modifier = Modifier.width(18.dp))
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(CircleShape)
                        .background(colorScheme.primary)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(playing = playing, size = 24.dp, tint = colorScheme.onPrimary)
                }
                Spacer(modifier = Modifier.width(18.dp))
                IconButton(onClick = onSkipNext, modifier = Modifier.size(46.dp)) {
                    SeaowIcons.Skip(forward = true, size = 22.dp, tint = colorScheme.onSurface)
                }
            }
        }
    }
}

@Composable
internal fun NowPlayingQueueBody(
    snapshot: SeaowPlayerSnapshot,
    onClosePanel: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenOverflow: (SeaowTrackRowItem) -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val track = snapshot.currentTrack ?: return

    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding()
    ) {
        NowPlayingPanelHeader(
            track = track,
            subtitle = "En lecture · ${track.artist}",
            highlightSubtitle = true,
            showTrackActions = false,
            onClosePanel = onClosePanel,
            onToggleLikeCurrent = {},
            onOpenPlaylistCurrent = {}
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "À suivre (${snapshot.upNextTracks.size})",
                style = MaterialTheme.typography.titleMedium,
                color = colorScheme.onSurface
            )
            if (snapshot.upNextTracks.isNotEmpty()) {
                TextButton(onClick = onClearUpcomingQueue) {
                    Text(
                        text = "Vider",
                        style = MaterialTheme.typography.labelLarge,
                        color = colorScheme.primary
                    )
                }
            }
        }

        LazyColumn(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 12.dp),
            contentPadding = PaddingValues(bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp)
        ) {
            itemsIndexed(items = snapshot.queue, key = { idx, tr -> "q_${idx}_${tr.id}" }) { idx, tr ->
                SeaowTrackRow(
                    track = tr.toTrackRowItem(),
                    isCurrentTrack = idx == snapshot.currentIndex,
                    isPlaying = snapshot.playing,
                    onPlayTrack = { onSelectQueueIndex(idx) },
                    onToggleLike = onToggleLike,
                    onAddToPlaylist = onAddToPlaylist,
                    onOpenOverflow = onOpenOverflow
                )
            }
        }
    }
}

@Composable
private fun NowPlayingPanelHeader(
    track: NativePlayerTrack,
    subtitle: String,
    highlightSubtitle: Boolean = false,
    showTrackActions: Boolean,
    onClosePanel: () -> Unit,
    onToggleLikeCurrent: () -> Unit,
    onOpenPlaylistCurrent: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 16.dp, end = 8.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .clip(RoundedCornerShape(12.dp))
                .clickable(role = Role.Button, onClick = onClosePanel)
                .padding(vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            SeaowArtworkImage(
                coverUrl = track.cover,
                hue = track.hue,
                contentDescription = track.title,
                cornerRadiusDp = 12,
                targetPx = 512,
                modifier = Modifier.size(50.dp)
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = track.title,
                    fontFamily = SeaowFontFamily,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (highlightSubtitle) colorScheme.primary else colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }

        if (showTrackActions) {
            IconButton(onClick = onToggleLikeCurrent, modifier = Modifier.size(42.dp)) {
                SeaowIcons.Heart(liked = track.isLiked, size = 20.dp)
            }
            IconButton(onClick = onOpenPlaylistCurrent, modifier = Modifier.size(42.dp)) {
                if (track.isInPlaylist) SeaowIcons.PlaylistDone(size = 20.dp)
                else SeaowIcons.ListPlus(size = 20.dp)
            }
        }

        IconButton(onClick = onClosePanel, modifier = Modifier.size(42.dp)) {
            SeaowIcons.ChevronDown(size = 22.dp, tint = colorScheme.onSurface)
        }
    }
}
