package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.bridge.FfiLyricsLine
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeRepeatMode
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.FusedPillTab
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.FusedNowPlayingPill
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.TrackCoverTile

/**
 * Full-screen Mobile NowPlaying view (`Penpot Screens 05 Now Playing, 07 Paroles, 08 File d'attente`).
 *
 * Invariants:
 * - Symmetrical 3-column header (`[ ⌄ ]` left, `[ Titre | Clip ]` center, `[ ↓✓ / ↓ ] [ ⋮ ]` right).
 * - Whisper-thin centered audio output indicator directly above the transport controls opening [DevicesSheet].
 * - `Pause` / `Play` button sits on the exact vertical axis above the centered `Focus` tab in
 *   [FusedNowPlayingPill] (`Paroles · Focus · File d'attente`).
 */
@Composable
fun NowPlayingScreen(
    snapshot: SeaowPlayerSnapshot,
    lyricsLines: List<FfiLyricsLine>,
    onCollapse: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onSeekSeconds: (Double) -> Unit,
    onCycleRepeat: () -> Unit,
    onCycleShuffle: () -> Unit,
    onToggleFocus: () -> Unit,
    onToggleLikeCurrent: () -> Unit,
    onTogglePlaylistCurrent: () -> Unit,
    onOpenDevicesSheet: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val track = snapshot.currentTrack ?: return
    var activeSideTab by rememberSaveable { mutableStateOf<FusedPillTab?>(null) }
    var clipSelected by rememberSaveable { mutableStateOf(false) }

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
            .statusBarsPadding()
            .navigationBarsPadding()
    ) {
        NowPlayingSymmetricalHeader(
            track = track,
            clipSelected = clipSelected,
            focusMode = snapshot.focusMode,
            onCollapse = onCollapse,
            onSelectClip = { clipSelected = it }
        )

        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
        ) {
            when (activeSideTab) {
                FusedPillTab.LYRICS -> NowPlayingLyricsBody(
                    track = track,
                    lyricsLines = lyricsLines,
                    positionSeconds = snapshot.positionSeconds,
                    durationSeconds = snapshot.durationSeconds,
                    playing = snapshot.playing,
                    onSeekSeconds = onSeekSeconds,
                    onTogglePlayPause = onTogglePlayPause,
                    onSkipPrevious = onSkipPrevious,
                    onSkipNext = onSkipNext
                )
                FusedPillTab.QUEUE -> NowPlayingQueueBody(
                    snapshot = snapshot,
                    onSelectQueueIndex = onSelectQueueIndex,
                    onClearUpcomingQueue = onClearUpcomingQueue
                )
                else -> NowPlayingStageBody(
                    track = track,
                    snapshot = snapshot,
                    lyricsLines = lyricsLines,
                    onToggleLikeCurrent = onToggleLikeCurrent,
                    onTogglePlaylistCurrent = onTogglePlaylistCurrent,
                    onSeekSeconds = onSeekSeconds,
                    onOpenDevicesSheet = onOpenDevicesSheet,
                    onTogglePlayPause = onTogglePlayPause,
                    onSkipPrevious = onSkipPrevious,
                    onSkipNext = onSkipNext,
                    onCycleRepeat = onCycleRepeat,
                    onCycleShuffle = onCycleShuffle
                )
            }
        }

        FusedNowPlayingPill(
            activeSideTab = activeSideTab,
            focusActive = snapshot.focusMode,
            onToggleLyrics = {
                activeSideTab = if (activeSideTab == FusedPillTab.LYRICS) null else FusedPillTab.LYRICS
            },
            onToggleFocus = onToggleFocus,
            onToggleQueue = {
                activeSideTab = if (activeSideTab == FusedPillTab.QUEUE) null else FusedPillTab.QUEUE
            },
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 12.dp)
        )
    }
}

@Composable
private fun NowPlayingSymmetricalHeader(
    track: NativePlayerTrack,
    clipSelected: Boolean,
    focusMode: Boolean,
    onCollapse: () -> Unit,
    onSelectClip: (Boolean) -> Unit
) {
    val palette = SeaowTheme.palette
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(54.dp)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(modifier = Modifier.width(88.dp), contentAlignment = Alignment.CenterStart) {
            Box(
                modifier = Modifier
                    .sizeIn(minWidth = minTouch, minHeight = minTouch)
                    .size(44.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onCollapse),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.ChevronDown(size = 22.dp)
            }
        }

        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.Center) {
            if (focusMode) {
                Text(
                    text = "MODE FOCUS",
                    style = MaterialTheme.typography.labelMedium,
                    color = palette.accentCrimson.toComposeColor()
                )
            } else {
                Row(
                    modifier = Modifier
                        .height(38.dp)
                        .clip(RoundedCornerShape(999.dp))
                        .background(palette.surfaceContainer.toComposeColor())
                        .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(999.dp))
                        .padding(2.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    listOf(false to "Titre", true to "Clip").forEach { (isClip, label) ->
                        val active = clipSelected == isClip
                        Box(
                            modifier = Modifier
                                .clip(RoundedCornerShape(999.dp))
                                .background(
                                    if (active) palette.surfaceElevated.toComposeColor()
                                    else palette.background.toComposeColor().copy(alpha = 0f)
                                )
                                .clickable(role = Role.Tab) { onSelectClip(isClip) }
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge,
                                color = if (active) palette.inkPrimary.toComposeColor()
                                else palette.inkSecondary.toComposeColor()
                            )
                        }
                    }
                }
            }
        }

        Row(
            modifier = Modifier.width(88.dp),
            horizontalArrangement = Arrangement.End,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center
            ) {
                if (track.isDownloadedOffline) {
                    SeaowIcons.DownloadDone(size = 21.dp)
                } else {
                    SeaowIcons.DownloadIdle(size = 21.dp)
                }
            }
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(CircleShape),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.MoreVertical(size = 20.dp)
            }
        }
    }
}

@Composable
private fun NowPlayingStageBody(
    track: NativePlayerTrack,
    snapshot: SeaowPlayerSnapshot,
    lyricsLines: List<FfiLyricsLine>,
    onToggleLikeCurrent: () -> Unit,
    onTogglePlaylistCurrent: () -> Unit,
    onSeekSeconds: (Double) -> Unit,
    onOpenDevicesSheet: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onCycleRepeat: () -> Unit,
    onCycleShuffle: () -> Unit
) {
    val palette = SeaowTheme.palette
    val nowMs = (snapshot.positionSeconds * 1000.0).toLong().coerceAtLeast(0L).toULong()
    val activeLyric = lyricsLines.lastOrNull { (it.startMs ?: 0uL) <= nowMs } ?: lyricsLines.firstOrNull()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.SpaceBetween
    ) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(vertical = 12.dp),
            contentAlignment = Alignment.Center
        ) {
            TrackCoverTile(
                hue = track.hue,
                isCurrentTrack = false,
                isPlaying = snapshot.playing,
                modifier = Modifier
                    .fillMaxWidth(if (snapshot.focusMode) 0.72f else 0.88f)
                    .aspectRatio(1f),
                tileSizeDp = 320,
                cornerRadiusDp = 24
            )
        }

        if (snapshot.focusMode && activeLyric != null) {
            Text(
                text = activeLyric.text,
                fontFamily = SeaowInterFontFamily,
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
                color = palette.inkPrimary.toComposeColor(),
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(bottom = 10.dp)
            )
        }

        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Text(
                text = track.title,
                style = MaterialTheme.typography.headlineMedium,
                color = palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )
            Text(
                text = track.artist,
                style = MaterialTheme.typography.bodyLarge,
                color = palette.inkSecondary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )

            // Quick Actions: [ ♥ / ♡ ] [ ≣✓ / ≣+ ]
            Row(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onToggleLikeCurrent),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Heart(liked = track.isLiked, size = 21.dp)
                }
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onTogglePlaylistCurrent),
                    contentAlignment = Alignment.Center
                ) {
                    if (track.isInPlaylist) {
                        SeaowIcons.PlaylistDone(size = 21.dp)
                    } else {
                        SeaowIcons.ListPlus(size = 21.dp)
                    }
                }
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing,
                onSeekSeconds = onSeekSeconds,
                showTimestamps = true
            )

            // Centered audio output indicator directly above Play/Pause controls (Penpot Screen 05)
            Row(
                modifier = Modifier
                    .heightIn(min = 40.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .clickable(role = Role.Button, onClick = onOpenDevicesSheet)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                SeaowIcons.DeviceGlyph(
                    kind = snapshot.activeOutputKind,
                    size = 15.dp,
                    tint = palette.accentCrimson.toComposeColor()
                )
                Text(
                    text = snapshot.activeOutputLabel,
                    style = MaterialTheme.typography.labelLarge,
                    color = if (snapshot.isRemoteConnectActive) {
                        palette.accentCrimson.toComposeColor()
                    } else {
                        palette.inkPrimary.toComposeColor()
                    },
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }

            // Symmetric 5-button Transport Row (Pause strictly centered above Focus)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val repeatTint = if (snapshot.repeatMode != NativeRepeatMode.OFF) {
                    palette.accentCrimson.toComposeColor()
                } else {
                    palette.inkSecondary.toComposeColor()
                }
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onCycleRepeat),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = if (snapshot.repeatMode == NativeRepeatMode.ONE) "1⟳" else "⟳",
                        style = MaterialTheme.typography.titleMedium,
                        color = repeatTint
                    )
                }

                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onSkipPrevious),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Skip(forward = false, size = 25.dp)
                }

                Box(
                    modifier = Modifier
                        .size(72.dp)
                        .clip(CircleShape)
                        .background(palette.playCtaBackground.toComposeColor())
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(
                        playing = snapshot.playing,
                        size = 30.dp,
                        tint = palette.playCtaInk.toComposeColor()
                    )
                }

                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onSkipNext),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Skip(forward = true, size = 25.dp)
                }

                val shuffleTint = if (snapshot.shuffleMode != NativeShuffleMode.OFF) {
                    palette.accentCrimson.toComposeColor()
                } else {
                    palette.inkSecondary.toComposeColor()
                }
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onCycleShuffle),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = if (snapshot.shuffleMode == NativeShuffleMode.SMART) "⇄✦" else "⇄",
                        style = MaterialTheme.typography.titleMedium,
                        color = shuffleTint
                    )
                }
            }
        }
    }
}

@Composable
private fun NowPlayingLyricsBody(
    track: NativePlayerTrack,
    lyricsLines: List<FfiLyricsLine>,
    positionSeconds: Double,
    durationSeconds: Double,
    playing: Boolean,
    onSeekSeconds: (Double) -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit
) {
    val palette = SeaowTheme.palette
    val nowMs = (positionSeconds * 1000.0).toLong().coerceAtLeast(0L).toULong()
    val activeIdx = lyricsLines.indexOfLast { (it.startMs ?: 0uL) <= nowMs }.coerceAtLeast(0)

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

        LazyColumn(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentPadding = PaddingValues(vertical = 18.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            itemsIndexed(lyricsLines) { idx, line ->
                val isCurrent = idx == activeIdx
                Text(
                    text = line.text,
                    fontFamily = SeaowInterFontFamily,
                    fontSize = if (isCurrent) 24.sp else 19.sp,
                    fontWeight = if (isCurrent) FontWeight.Bold else FontWeight.SemiBold,
                    color = if (isCurrent) {
                        palette.inkPrimary.toComposeColor()
                    } else {
                        palette.inkMuted.toComposeColor().copy(alpha = 0.52f)
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            line.startMs?.let { ms -> onSeekSeconds(ms.toDouble() / 1000.0) }
                        }
                )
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
                .padding(top = 6.dp),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(onClick = onSkipPrevious),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Skip(forward = false, size = 22.dp)
            }
            Spacer(modifier = Modifier.width(18.dp))
            Box(
                modifier = Modifier.size(54.dp).clip(CircleShape).clickable(onClick = onTogglePlayPause),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.PlayPause(playing = playing, size = 26.dp)
            }
            Spacer(modifier = Modifier.width(18.dp))
            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(onClick = onSkipNext),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Skip(forward = true, size = 22.dp)
            }
        }
    }
}

@Composable
private fun NowPlayingQueueBody(
    snapshot: SeaowPlayerSnapshot,
    onSelectQueueIndex: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit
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
                    track = SeaowTrackRowItem(
                        id = tr.id,
                        title = tr.title,
                        artist = tr.artist,
                        album = tr.album,
                        durationSeconds = tr.durationSeconds,
                        coverHue = tr.hue,
                        isLiked = tr.isLiked,
                        isInPlaylist = tr.isInPlaylist,
                        isDownloaded = tr.isDownloadedOffline
                    ),
                    isCurrentTrack = idx == snapshot.currentIndex,
                    isPlaying = snapshot.playing,
                    onPlayTrack = { onSelectQueueIndex(idx) },
                    onToggleLike = {},
                    onAddToPlaylist = {},
                    onOpenOverflow = {}
                )
            }
        }
    }
}
