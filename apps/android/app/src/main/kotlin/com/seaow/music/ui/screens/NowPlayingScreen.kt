package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeRepeatMode
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.FusedPillTab
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.ui.LyricsUiState
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.VideoClipUiState
import com.seaow.music.ui.components.CarModeOverlay
import com.seaow.music.ui.components.FusedNowPlayingPill
import com.seaow.music.ui.components.NowPlayingClipStage
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.SleepTimerSheet
import com.seaow.music.ui.components.rememberAdaptiveNowPlayingPalette
import com.seaow.music.ui.toTrackRowItem

/**
 * 22h "Le Sanctuaire Sonore" Immersive Full-Bleed Mobile Now Playing view
 * (1:1 `NowPlayingMobilePortrait.svelte` & `penpot_mobile_n05_now_playing.png`).
 *
 * Composes Plane 0 ([NowPlayingFourZoneCoverAura]), Plane 1 ([NowPlayingFullBleedCoverStage]),
 * Plane 2 ([NowPlayingFloatingHeader]), and Plane 3 ([NowPlayingLowerControlsStage] +
 * 3-tab [FusedNowPlayingPill] with permanently ROUND `64.dp` `CircleShape` Play/Pause FAB).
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
    onOpenArtist: ((String, String, String?) -> Unit)? = null,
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

    val aura = rememberAdaptiveNowPlayingPalette(
        coverUrl = track.cover,
        fallbackHue = track.hue,
        isDarkTheme = palette.isDark
    )

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(aura.lowerStageColor)
    ) {
        NowPlayingFourZoneCoverAura(
            coverUrl = track.cover,
            hue = track.hue,
            aura = aura,
            isDark = palette.isDark
        )

        if (!clipSelected && activeSideTab == null) {
            NowPlayingFullBleedCoverStage(
                track = track,
                aura = aura,
                isDark = palette.isDark,
                onSkipPrevious = onSkipPrevious,
                onSkipNext = onSkipNext,
                modifier = Modifier
                    .fillMaxWidth()
                    .fillMaxHeight(0.62f)
                    .align(Alignment.TopCenter)
            )
        }

        Column(
            modifier = Modifier
                .fillMaxSize()
                .navigationBarsPadding()
        ) {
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
                        onClosePanel = { activeSideTab = null },
                        onToggleLikeCurrent = { onToggleLikeTrack(trackRow) },
                        onOpenPlaylistCurrent = { onOpenPlaylistPicker(trackRow) },
                        onSeekSeconds = onSeekSeconds,
                        onTogglePlayPause = onTogglePlayPause,
                        onSkipPrevious = onSkipPrevious,
                        onSkipNext = onSkipNext
                    )
                    FusedPillTab.QUEUE -> NowPlayingQueueBody(
                        snapshot = snapshot,
                        onClosePanel = { activeSideTab = null },
                        onSelectQueueIndex = onSelectQueueIndex,
                        onClearUpcomingQueue = onClearUpcomingQueue,
                        onToggleLike = onToggleLikeTrack,
                        onAddToPlaylist = onOpenPlaylistPicker,
                        onOpenOverflow = onOpenOverflowTrack
                    )
                    else -> NowPlayingLowerControlsStage(
                        track = track,
                        snapshot = snapshot,
                        lyricsState = lyricsState,
                        clipSelected = clipSelected,
                        clipState = clipState,
                        sleepTimer = sleepTimer,
                        playbackError = playbackError,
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
                        onCycleShuffle = onCycleShuffle,
                        onTapArtist = {
                            val artistId = track.artistId
                            if (!artistId.isNullOrBlank() && onOpenArtist != null) {
                                onCollapse()
                                onOpenArtist(artistId, track.artist, track.cover)
                            }
                        }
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
                modifier = Modifier.padding(horizontal = 24.dp, vertical = 10.dp)
            )
        }

        if (activeSideTab == null) {
            NowPlayingFloatingHeader(
                track = track,
                clipSelected = clipSelected,
                aura = aura,
                isDark = palette.isDark,
                onCollapse = onCollapse,
                onSelectClip = { clipSelected = it },
                onToggleDownload = { onToggleDownloadCurrent(trackRow) },
                onOpenOverflow = { onOpenOverflowTrack(trackRow) },
                modifier = Modifier.align(Alignment.TopCenter)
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
private fun NowPlayingLowerControlsStage(
    track: NativePlayerTrack,
    snapshot: SeaowPlayerSnapshot,
    lyricsState: LyricsUiState,
    clipSelected: Boolean,
    clipState: VideoClipUiState,
    sleepTimer: SleepTimerUiState,
    playbackError: String?,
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
    onCycleShuffle: () -> Unit,
    onTapArtist: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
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
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Spacer(modifier = Modifier.statusBarsPadding().height(56.dp))

        if (!playbackError.isNullOrBlank()) {
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 4.dp),
                shape = MaterialTheme.shapes.medium,
                color = colorScheme.errorContainer
            ) {
                Text(
                    text = playbackError,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onErrorContainer,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 8.dp)
                )
            }
        }

        if (clipSelected) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentAlignment = Alignment.Center
            ) {
                NowPlayingClipStage(
                    clipState = clipState,
                    audioPositionSeconds = snapshot.positionSeconds,
                    audioPlaying = snapshot.playing
                )
            }
        } else {
            Spacer(modifier = Modifier.weight(1f))
        }

        if (snapshot.focusMode && activeLyric != null) {
            Text(
                text = activeLyric.text,
                fontFamily = SeaowInterFontFamily,
                fontSize = 18.sp,
                lineHeight = 24.sp,
                fontWeight = FontWeight.Bold,
                color = colorScheme.onSurface,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(bottom = 10.dp)
            )
        }

        Column(
            modifier = Modifier.fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {
                Text(
                    text = track.title,
                    fontFamily = SeaowInterFontFamily,
                    fontSize = 25.sp,
                    lineHeight = 31.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = (-0.025).em,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center
                )
                Spacer(modifier = Modifier.height(2.dp))
                Text(
                    text = track.artist,
                    fontFamily = SeaowInterFontFamily,
                    fontSize = 14.sp,
                    lineHeight = 19.sp,
                    fontWeight = FontWeight.Medium,
                    color = colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .clip(CircleShape)
                        .clickable(enabled = !track.artistId.isNullOrBlank(), onClick = onTapArtist)
                        .padding(horizontal = 8.dp, vertical = 2.dp)
                )

                Row(
                    modifier = Modifier.padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    IconButton(onClick = onToggleLikeCurrent, modifier = Modifier.size(42.dp)) {
                        SeaowIcons.Heart(liked = track.isLiked, size = 21.dp)
                    }
                    IconButton(onClick = onOpenPlaylistCurrent, modifier = Modifier.size(42.dp)) {
                        if (track.isInPlaylist) SeaowIcons.PlaylistDone(size = 21.dp)
                        else SeaowIcons.ListPlus(size = 21.dp)
                    }
                    IconButton(onClick = onOpenSleepTimer, modifier = Modifier.size(40.dp)) {
                        SeaowIcons.SleepMoon(
                            size = 18.dp,
                            tint = if (sleepTimer.active) colorScheme.primary else colorScheme.onSurfaceVariant
                        )
                    }
                    IconButton(onClick = onEnterCarMode, modifier = Modifier.size(40.dp)) {
                        SeaowIcons.Car(size = 18.dp, tint = colorScheme.onSurfaceVariant)
                    }
                }
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing && !snapshot.buffering,
                onSeekSeconds = onSeekSeconds,
                showTimestamps = true
            )

            Row(
                modifier = Modifier
                    .heightIn(min = 36.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onOpenDevicesSheet)
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                SeaowIcons.DeviceGlyph(
                    kind = snapshot.activeOutputKind,
                    size = 14.dp,
                    tint = colorScheme.primary
                )
                val outputAnnotated = buildAnnotatedString {
                    withStyle(SpanStyle(color = colorScheme.onSurfaceVariant, fontWeight = FontWeight.Normal)) {
                        append("Lecture en cours sur ")
                    }
                    withStyle(
                        SpanStyle(
                            color = if (snapshot.isRemoteConnectActive) colorScheme.primary else colorScheme.onSurface,
                            fontWeight = FontWeight.SemiBold
                        )
                    ) {
                        append(snapshot.activeOutputLabel)
                    }
                }
                Text(
                    text = outputAnnotated,
                    fontFamily = SeaowInterFontFamily,
                    fontSize = 12.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp, vertical = 2.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val repeatTint = if (snapshot.repeatMode != NativeRepeatMode.OFF) {
                    colorScheme.primary
                } else {
                    colorScheme.onSurfaceVariant
                }
                IconButton(onClick = onCycleRepeat, modifier = Modifier.size(44.dp)) {
                    SeaowIcons.Repeat(
                        repeatOne = snapshot.repeatMode == NativeRepeatMode.ONE,
                        size = 20.dp,
                        tint = repeatTint
                    )
                }

                IconButton(onClick = onSkipPrevious, modifier = Modifier.size(48.dp)) {
                    SeaowIcons.Skip(forward = false, size = 24.dp, tint = colorScheme.onSurface)
                }

                Box(
                    modifier = Modifier
                        .size(64.dp)
                        .clip(CircleShape)
                        .background(colorScheme.primary)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    if (snapshot.buffering) {
                        CircularProgressIndicator(
                            color = colorScheme.onPrimary,
                            strokeWidth = 2.4.dp,
                            modifier = Modifier.size(26.dp)
                        )
                    } else {
                        SeaowIcons.PlayPause(
                            playing = snapshot.playing,
                            size = 28.dp,
                            tint = colorScheme.onPrimary
                        )
                    }
                }

                IconButton(onClick = onSkipNext, modifier = Modifier.size(48.dp)) {
                    SeaowIcons.Skip(forward = true, size = 24.dp, tint = colorScheme.onSurface)
                }

                val shuffleTint = if (snapshot.shuffleMode != NativeShuffleMode.OFF) {
                    colorScheme.primary
                } else {
                    colorScheme.onSurfaceVariant
                }
                IconButton(onClick = onCycleShuffle, modifier = Modifier.size(44.dp)) {
                    SeaowIcons.Shuffle(
                        smart = snapshot.shuffleMode == NativeShuffleMode.SMART,
                        size = 20.dp,
                        tint = shuffleTint
                    )
                }
            }
        }
    }
}
