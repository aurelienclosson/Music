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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeRepeatMode
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.FusedPillTab
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.LyricsUiState
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.VideoClipUiState
import com.seaow.music.ui.components.CarModeOverlay
import com.seaow.music.ui.components.FusedNowPlayingPill
import com.seaow.music.ui.components.NowPlayingClipStage
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.SleepTimerSheet
import com.seaow.music.ui.components.rememberAdaptiveBackdropStyle
import com.seaow.music.ui.toTrackRowItem

/**
 * Full-screen Mobile NowPlaying view (`Penpot Screens 05 Now Playing, 07 Paroles, 08 File d'attente`).
 *
 * Invariants:
 * - Symmetrical 3-column header (`[ ⌄ ]` left, `[ Titre | Clip ]` center, `[ ↓✓ / ↓ ] [ ⋮ ]` right).
 * - Smooth blurred Coil 3 artwork backdrop with `androidx.palette` WCAG AA (`>= 4.5:1`) scrim adaptation.
 * - Real clickable Download & Overflow header actions, Media3 `PlayerView` Clip mode, synced lyrics
 *   auto-scroll, Sleep Timer, Car Mode, and 3-tab [FusedNowPlayingPill] (`Paroles · Focus · File d'attente`).
 */
@Composable
fun NowPlayingScreen(
    snapshot: SeaowPlayerSnapshot,
    lyricsState: LyricsUiState,
    clipState: VideoClipUiState,
    sleepTimer: SleepTimerUiState,
    carMode: Boolean,
    playbackError: String?,
    onCollapse: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onSeekSeconds: (Double) -> Unit,
    onCycleRepeat: () -> Unit,
    onCycleShuffle: () -> Unit,
    onToggleFocus: () -> Unit,
    onToggleLikeTrack: (SeaowTrackRowItem) -> Unit,
    onOpenPlaylistPicker: (SeaowTrackRowItem) -> Unit,
    onToggleDownloadCurrent: (SeaowTrackRowItem) -> Unit,
    onOpenOverflowTrack: (SeaowTrackRowItem) -> Unit,
    onOpenDevicesSheet: () -> Unit,
    onSelectQueueIndex: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit,
    onRequestVideoClip: (String) -> Unit,
    onClearVideoClip: () -> Unit,
    onSetSleepTimerMinutes: (Int) -> Unit,
    onSetSleepTimerEndOfTrack: () -> Unit,
    onCancelSleepTimer: () -> Unit,
    onSetCarMode: (Boolean) -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val track = snapshot.currentTrack ?: return
    val trackRow = track.toTrackRowItem()
    var activeSideTab by rememberSaveable { mutableStateOf<FusedPillTab?>(null) }
    var clipSelected by rememberSaveable { mutableStateOf(false) }
    var sleepSheetOpen by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(clipSelected, track.id) {
        if (clipSelected) {
            onRequestVideoClip(track.id)
        } else {
            onClearVideoClip()
        }
    }

    if (carMode) {
        CarModeOverlay(
            snapshot = snapshot,
            onTogglePlayPause = onTogglePlayPause,
            onSkipPrevious = onSkipPrevious,
            onSkipNext = onSkipNext,
            onToggleLike = { onToggleLikeTrack(trackRow) },
            onExitCarMode = { onSetCarMode(false) },
            modifier = modifier
        )
        return
    }

    val backdrop = rememberAdaptiveBackdropStyle(
        coverUrl = track.cover,
        fallbackHue = track.hue,
        isDarkTheme = palette.isDark
    )

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
    ) {
        // Blurred GPU artwork atmosphere + WCAG AA (>= 4.5:1) protective scrim
        if (!track.cover.isNullOrBlank()) {
            SeaowArtworkImage(
                coverUrl = track.cover,
                hue = track.hue,
                contentDescription = null,
                cornerRadiusDp = 0,
                modifier = Modifier
                    .fillMaxSize()
                    .blur(48.dp)
                    .alpha(if (palette.isDark) 0.34f else 0.24f)
            )
        }
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colors = listOf(
                            backdrop.topGlow,
                            backdrop.midGlow,
                            palette.background.toComposeColor()
                        )
                    )
                )
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
        ) {
            NowPlayingSymmetricalHeader(
                track = track,
                clipSelected = clipSelected,
                focusMode = snapshot.focusMode,
                onCollapse = onCollapse,
                onSelectClip = { clipSelected = it },
                onToggleDownload = { onToggleDownloadCurrent(trackRow) },
                onOpenOverflow = { onOpenOverflowTrack(trackRow) }
            )

            if (!playbackError.isNullOrBlank()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 24.dp, vertical = 4.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(palette.accentCrimsonSoft.toComposeColor())
                        .padding(horizontal = 12.dp, vertical = 8.dp)
                ) {
                    Text(
                        text = playbackError,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkPrimary.toComposeColor(),
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            }

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
            ) {
                when (activeSideTab) {
                    FusedPillTab.LYRICS -> NowPlayingLyricsBody(
                        track = track,
                        lyricsState = lyricsState,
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
                        onClearUpcomingQueue = onClearUpcomingQueue,
                        onToggleLike = onToggleLikeTrack,
                        onAddToPlaylist = onOpenPlaylistPicker,
                        onOpenOverflow = onOpenOverflowTrack
                    )
                    else -> NowPlayingStageBody(
                        track = track,
                        snapshot = snapshot,
                        lyricsState = lyricsState,
                        clipSelected = clipSelected,
                        clipState = clipState,
                        sleepTimer = sleepTimer,
                        onToggleLikeCurrent = { onToggleLikeTrack(trackRow) },
                        onOpenPlaylistCurrent = { onOpenPlaylistPicker(trackRow) },
                        onOpenSleepTimer = { sleepSheetOpen = true },
                        onEnterCarMode = { onSetCarMode(true) },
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

        if (sleepSheetOpen) {
            SleepTimerSheet(
                sleepTimer = sleepTimer,
                onSelectMinutes = onSetSleepTimerMinutes,
                onSelectEndOfTrack = onSetSleepTimerEndOfTrack,
                onCancelTimer = onCancelSleepTimer,
                onDismiss = { sleepSheetOpen = false }
            )
        }
    }
}

@Composable
private fun NowPlayingSymmetricalHeader(
    track: NativePlayerTrack,
    clipSelected: Boolean,
    focusMode: Boolean,
    onCollapse: () -> Unit,
    onSelectClip: (Boolean) -> Unit,
    onToggleDownload: () -> Unit,
    onOpenOverflow: () -> Unit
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
                                    else Color.Transparent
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
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onToggleDownload),
                contentAlignment = Alignment.Center
            ) {
                if (track.isDownloadedOffline) SeaowIcons.DownloadDone(size = 21.dp)
                else SeaowIcons.DownloadIdle(size = 21.dp)
            }
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onOpenOverflow),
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
    lyricsState: LyricsUiState,
    clipSelected: Boolean,
    clipState: VideoClipUiState,
    sleepTimer: SleepTimerUiState,
    onToggleLikeCurrent: () -> Unit,
    onOpenPlaylistCurrent: () -> Unit,
    onOpenSleepTimer: () -> Unit,
    onEnterCarMode: () -> Unit,
    onSeekSeconds: (Double) -> Unit,
    onOpenDevicesSheet: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onCycleRepeat: () -> Unit,
    onCycleShuffle: () -> Unit
) {
    val palette = SeaowTheme.palette
    val lyricsLines = lyricsState.lyrics.lines
    val nowMs = (snapshot.positionSeconds * 1000.0).toLong().coerceAtLeast(0L).toULong()
    val activeLyric = if (lyricsState.lyrics.synced) {
        lyricsLines.lastOrNull { (it.startMs ?: 0uL) <= nowMs } ?: lyricsLines.firstOrNull()
    } else {
        lyricsLines.firstOrNull()
    }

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
                .padding(vertical = 10.dp),
            contentAlignment = Alignment.Center
        ) {
            if (clipSelected) {
                NowPlayingClipStage(
                    clipState = clipState,
                    audioPositionSeconds = snapshot.positionSeconds,
                    audioPlaying = snapshot.playing
                )
            } else {
                SeaowArtworkImage(
                    coverUrl = track.cover,
                    hue = track.hue,
                    contentDescription = track.title,
                    cornerRadiusDp = 24,
                    modifier = Modifier
                        .fillMaxWidth(if (snapshot.focusMode) 0.72f else 0.88f)
                        .aspectRatio(1f)
                )
            }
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
                modifier = Modifier.padding(bottom = 8.dp)
            )
        }

        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp)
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

            // Quick Actions: [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ Minuteur ] [ Voiture ]
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onToggleLikeCurrent),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Heart(liked = track.isLiked, size = 21.dp)
                }
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .clip(CircleShape)
                        .clickable(role = Role.Button, onClick = onOpenPlaylistCurrent),
                    contentAlignment = Alignment.Center
                ) {
                    if (track.isInPlaylist) SeaowIcons.PlaylistDone(size = 21.dp)
                    else SeaowIcons.ListPlus(size = 21.dp)
                }
                Box(
                    modifier = Modifier
                        .heightIn(min = 38.dp)
                        .clip(RoundedCornerShape(999.dp))
                        .background(
                            if (sleepTimer.active) palette.accentCrimsonSoft.toComposeColor()
                            else palette.surfaceContainer.toComposeColor()
                        )
                        .clickable(role = Role.Button, onClick = onOpenSleepTimer)
                        .padding(horizontal = 12.dp, vertical = 7.dp),
                    contentAlignment = Alignment.Center
                ) {
                    val timerLabel = when {
                        sleepTimer.active && sleepTimer.endOfTrack -> "Fin titre"
                        sleepTimer.active -> "%d min".format((sleepTimer.remainingSeconds + 59) / 60)
                        else -> "Veille"
                    }
                    Text(
                        text = timerLabel,
                        style = MaterialTheme.typography.labelLarge,
                        color = if (sleepTimer.active) palette.accentCrimson.toComposeColor()
                        else palette.inkSecondary.toComposeColor()
                    )
                }
                Box(
                    modifier = Modifier
                        .heightIn(min = 38.dp)
                        .clip(RoundedCornerShape(999.dp))
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onEnterCarMode)
                        .padding(horizontal = 12.dp, vertical = 7.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "Voiture",
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.inkSecondary.toComposeColor()
                    )
                }
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing,
                onSeekSeconds = onSeekSeconds,
                showTimestamps = true
            )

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
                    color = if (snapshot.isRemoteConnectActive) palette.accentCrimson.toComposeColor()
                    else palette.inkPrimary.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }

            // Symmetric 5-button Transport Row (Pause optically centered above Focus)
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
                    modifier = Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onCycleRepeat),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = if (snapshot.repeatMode == NativeRepeatMode.ONE) "1⟳" else "⟳",
                        style = MaterialTheme.typography.titleMedium,
                        color = repeatTint
                    )
                }

                Box(
                    modifier = Modifier.size(52.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onSkipPrevious),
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
                    if (snapshot.buffering) {
                        CircularProgressIndicator(
                            color = palette.playCtaInk.toComposeColor(),
                            strokeWidth = 2.5.dp,
                            modifier = Modifier.size(28.dp)
                        )
                    } else {
                        SeaowIcons.PlayPause(playing = snapshot.playing, size = 30.dp, tint = palette.playCtaInk.toComposeColor())
                    }
                }

                Box(
                    modifier = Modifier.size(52.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onSkipNext),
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
                    modifier = Modifier.size(44.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onCycleShuffle),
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

