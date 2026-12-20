package com.seaow.music.ui.screens

import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.LyricsUiState
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.toTrackRowItem

/**
 * Synced Lyrics (`Paroles`) and Live Queue (`File d'attente`) panels for [NowPlayingScreen].
 */
@Composable
internal fun NowPlayingLyricsBody(
    track: NativePlayerTrack,
    lyricsState: LyricsUiState,
    positionSeconds: Double,
    durationSeconds: Double,
    playing: Boolean,
    onSeekSeconds: (Double) -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit
) {
    val palette = SeaowTheme.palette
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
            .padding(horizontal = 24.dp)
    ) {
        Text(
            text = "${track.title} · ${track.artist}",
            style = MaterialTheme.typography.titleSmall,
            color = palette.inkSecondary.toComposeColor(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(vertical = 6.dp)
        )

        if (lyricsState.loading) {
            Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
            }
        } else if (lines.isEmpty()) {
            Box(modifier = Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                Text(
                    text = "Paroles indisponibles pour ce titre.",
                    style = MaterialTheme.typography.bodyLarge,
                    color = palette.inkSecondary.toComposeColor()
                )
            }
        } else {
            LazyColumn(
                state = listState,
                modifier = Modifier.weight(1f).fillMaxWidth(),
                contentPadding = PaddingValues(vertical = 18.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp)
            ) {
                itemsIndexed(lines) { idx, line ->
                    val isCurrent = !synced || idx == activeIdx
                    Text(
                        text = line.text,
                        fontFamily = SeaowInterFontFamily,
                        fontSize = if (synced && isCurrent) 24.sp else 19.sp,
                        fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.SemiBold,
                        color = if (isCurrent) palette.inkPrimary.toComposeColor()
                        else palette.inkMuted.toComposeColor().copy(alpha = 0.52f),
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = line.startMs != null) {
                                line.startMs?.let { ms -> onSeekSeconds(ms.toDouble() / 1000.0) }
                            }
                    )
                }
                lyricsState.lyrics.source?.takeIf { it.isNotBlank() }?.let { src ->
                    item(key = "lyricsSource") {
                        Text(
                            text = src,
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.inkMuted.toComposeColor(),
                            modifier = Modifier.padding(top = 12.dp)
                        )
                    }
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
            modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(onClick = onSkipPrevious),
                contentAlignment = Alignment.Center
            ) { SeaowIcons.Skip(forward = false, size = 22.dp) }
            Spacer(modifier = Modifier.width(18.dp))
            Box(
                modifier = Modifier.size(54.dp).clip(CircleShape).clickable(onClick = onTogglePlayPause),
                contentAlignment = Alignment.Center
            ) { SeaowIcons.PlayPause(playing = playing, size = 26.dp) }
            Spacer(modifier = Modifier.width(18.dp))
            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(onClick = onSkipNext),
                contentAlignment = Alignment.Center
            ) { SeaowIcons.Skip(forward = true, size = 22.dp) }
        }
    }
}

@Composable
internal fun NowPlayingQueueBody(
    snapshot: SeaowPlayerSnapshot,
    onSelectQueueIndex: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenOverflow: (SeaowTrackRowItem) -> Unit
) {
    val palette = SeaowTheme.palette
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 14.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(
                text = "À suivre (${snapshot.upNextTracks.size})",
                style = MaterialTheme.typography.titleMedium,
                color = palette.inkPrimary.toComposeColor()
            )
            if (snapshot.upNextTracks.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .heightIn(min = 40.dp)
                        .clip(RoundedCornerShape(999.dp))
                        .clickable(role = Role.Button, onClick = onClearUpcomingQueue)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "Vider",
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.accentCrimson.toComposeColor()
                    )
                }
            }
        }

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = 12.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)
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
