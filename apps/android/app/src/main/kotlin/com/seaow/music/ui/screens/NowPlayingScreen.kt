package com.seaow.music.ui.screens

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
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
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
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
import com.seaow.music.theme.SeaowExpressiveMotion
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.ui.LyricsUiState
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.VideoClipUiState
import com.seaow.music.ui.components.AdaptiveNowPlayingPalette
import com.seaow.music.ui.components.CarModeOverlay
import com.seaow.music.ui.components.FusedNowPlayingPill
import com.seaow.music.ui.components.NowPlayingClipStage
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.SleepTimerSheet
import com.seaow.music.ui.components.rememberAdaptiveNowPlayingPalette
import com.seaow.music.ui.toTrackRowItem

/**
 * Full-screen Mobile NowPlaying view (Espresso × Material 3 Expressive).
 *
 * Preserves ALL core Seaow invariants:
 * - **Dynamic 4-zone WCAG 2.1 AA album cover aura** ([rememberAdaptiveNowPlayingPalette]) with
 *   blurred artwork backdrop + multi-zone radial glows + WCAG AA protective scrim.
 * - Symmetrical 3-column header (`[ ⌄ ]` left, M3 [SingleChoiceSegmentedButtonRow] `[ Titre | Clip ]`
 *   center, `[ ↓✓ / ↓ ] [ ⋮ ]` right).
 * - M3 Expressive **morphing circle <-> squircle Play/Pause CTA** (`28.dp` paused <-> `16.dp` playing
 *   with expressive spring physics).
 * - Living wavy [PixelWaveScrubber] and strict Mobile 3-tab [FusedNowPlayingPill]
 *   (`Paroles · Focus · File d'attente`).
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
    val colorScheme = MaterialTheme.colorScheme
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
            .background(colorScheme.background)
    ) {
        // Dynamic 4-zone WCAG 2.1 AA album cover aura
        NowPlayingFourZoneCoverAura(
            coverUrl = track.cover,
            hue = track.hue,
            aura = aura,
            isDark = palette.isDark,
            baseBackground = colorScheme.background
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
                Surface(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 24.dp, vertical = 4.dp),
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
private fun NowPlayingFourZoneCoverAura(
    coverUrl: String?,
    hue: Float,
    aura: AdaptiveNowPlayingPalette,
    isDark: Boolean,
    baseBackground: Color
) {
    if (!coverUrl.isNullOrBlank()) {
        SeaowArtworkImage(
            coverUrl = coverUrl,
            hue = hue,
            contentDescription = null,
            cornerRadiusDp = 0,
            modifier = Modifier
                .fillMaxSize()
                .blur(52.dp)
                .alpha(if (isDark) 0.34f else 0.22f)
        )
    }
    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        // Zone 1: Top-left vibrant/dominant radial aura
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.topLeftGlow, Color.Transparent),
                center = Offset(w * 0.16f, h * 0.14f),
                radius = w * 0.95f
            )
        )
        // Zone 2: Top-right muted harmonic radial aura
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.topRightGlow, Color.Transparent),
                center = Offset(w * 0.86f, h * 0.24f),
                radius = w * 0.90f
            )
        )
        // Zone 3: Lower stage warm ambient aura
        drawRect(
            brush = Brush.radialGradient(
                colors = listOf(aura.bottomGlow, Color.Transparent),
                center = Offset(w * 0.50f, h * 0.68f),
                radius = w * 0.95f
            )
        )
        // Zone 4: WCAG 2.1 AA protective vertical scrim guaranteeing >= 4.5:1 foreground contrast
        drawRect(
            brush = Brush.verticalGradient(
                colors = listOf(
                    baseBackground.copy(alpha = if (isDark) 0.18f else 0.28f),
                    aura.midScrim,
                    baseBackground.copy(alpha = 0.96f)
                )
            )
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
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
    val colorScheme = MaterialTheme.colorScheme
    val minTouch = SeaowTypography.MIN_TOUCH_TARGET_DP.dp

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(56.dp)
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(modifier = Modifier.width(88.dp), contentAlignment = Alignment.CenterStart) {
            IconButton(
                onClick = onCollapse,
                modifier = Modifier
                    .sizeIn(minWidth = minTouch, minHeight = minTouch)
                    .size(44.dp)
            ) {
                SeaowIcons.ChevronDown(size = 22.dp, tint = colorScheme.onSurface)
            }
        }

        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.Center) {
            if (focusMode) {
                Surface(
                    shape = CircleShape,
                    color = colorScheme.primaryContainer
                ) {
                    Text(
                        text = "MODE FOCUS",
                        style = MaterialTheme.typography.labelMedium,
                        color = colorScheme.onPrimaryContainer,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)
                    )
                }
            } else {
                SingleChoiceSegmentedButtonRow(modifier = Modifier.height(38.dp)) {
                    listOf(false to "Titre", true to "Clip").forEachIndexed { idx, (isClip, label) ->
                        SegmentedButton(
                            selected = clipSelected == isClip,
                            onClick = { onSelectClip(isClip) },
                            shape = SegmentedButtonDefaults.itemShape(index = idx, count = 2),
                            icon = {},
                            colors = SegmentedButtonDefaults.colors(
                                activeContainerColor = colorScheme.secondaryContainer,
                                activeContentColor = colorScheme.onSecondaryContainer,
                                inactiveContainerColor = colorScheme.surfaceContainer.copy(alpha = 0.85f),
                                inactiveContentColor = colorScheme.onSurfaceVariant,
                                activeBorderColor = colorScheme.outlineVariant,
                                inactiveBorderColor = colorScheme.outlineVariant
                            )
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge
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
            IconButton(onClick = onToggleDownload, modifier = Modifier.size(44.dp)) {
                if (track.isDownloadedOffline) SeaowIcons.DownloadDone(size = 21.dp)
                else SeaowIcons.DownloadIdle(size = 21.dp, tint = colorScheme.onSurfaceVariant)
            }
            IconButton(onClick = onOpenOverflow, modifier = Modifier.size(44.dp)) {
                SeaowIcons.MoreVertical(size = 20.dp, tint = colorScheme.onSurfaceVariant)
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
    val colorScheme = MaterialTheme.colorScheme
    val lyricsLines = lyricsState.lyrics.lines
    val nowMs = (snapshot.positionSeconds * 1000.0).toLong().coerceAtLeast(0L).toULong()
    val activeLyric = if (lyricsState.lyrics.synced) {
        lyricsLines.lastOrNull { (it.startMs ?: 0uL) <= nowMs } ?: lyricsLines.firstOrNull()
    } else {
        lyricsLines.firstOrNull()
    }

    // M3 Expressive morphing Play/Pause CTA: 28.dp (paused) <-> 16.dp (playing) with spring physics
    val playCornerDp by animateDpAsState(
        targetValue = if (snapshot.playing) 16.dp else 28.dp,
        animationSpec = SeaowExpressiveMotion.spatialSpring(),
        label = "nowPlayingPlayMorph"
    )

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
                    cornerRadiusDp = 28,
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
                color = colorScheme.onSurface,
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
                color = colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )
            Text(
                text = track.artist,
                style = MaterialTheme.typography.bodyLarge,
                color = colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )

            // Quick Actions: [ ♥ / ♡ ] [ ≣✓ / ≣+ ] [ Minuteur ] [ Voiture ]
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                IconButton(onClick = onToggleLikeCurrent, modifier = Modifier.size(42.dp)) {
                    SeaowIcons.Heart(liked = track.isLiked, size = 21.dp)
                }
                IconButton(onClick = onOpenPlaylistCurrent, modifier = Modifier.size(42.dp)) {
                    if (track.isInPlaylist) SeaowIcons.PlaylistDone(size = 21.dp)
                    else SeaowIcons.ListPlus(size = 21.dp)
                }
                val timerLabel = when {
                    sleepTimer.active && sleepTimer.endOfTrack -> "Fin titre"
                    sleepTimer.active -> "%d min".format((sleepTimer.remainingSeconds + 59) / 60)
                    else -> "Veille"
                }
                FilterChip(
                    selected = sleepTimer.active,
                    onClick = onOpenSleepTimer,
                    label = { Text(text = timerLabel, style = MaterialTheme.typography.labelLarge) },
                    shape = CircleShape,
                    colors = FilterChipDefaults.filterChipColors(
                        containerColor = colorScheme.surfaceContainer.copy(alpha = 0.85f),
                        labelColor = colorScheme.onSurfaceVariant,
                        selectedContainerColor = colorScheme.secondaryContainer,
                        selectedLabelColor = colorScheme.onSecondaryContainer
                    ),
                    border = FilterChipDefaults.filterChipBorder(
                        enabled = true,
                        selected = sleepTimer.active,
                        borderColor = colorScheme.outlineVariant,
                        selectedBorderColor = Color.Transparent
                    )
                )
                FilterChip(
                    selected = false,
                    onClick = onEnterCarMode,
                    label = { Text(text = "Voiture", style = MaterialTheme.typography.labelLarge) },
                    shape = CircleShape,
                    colors = FilterChipDefaults.filterChipColors(
                        containerColor = colorScheme.surfaceContainer.copy(alpha = 0.85f),
                        labelColor = colorScheme.onSurfaceVariant
                    ),
                    border = FilterChipDefaults.filterChipBorder(
                        enabled = true,
                        selected = false,
                        borderColor = colorScheme.outlineVariant
                    )
                )
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing,
                onSeekSeconds = onSeekSeconds,
                showTimestamps = true
            )

            Surface(
                onClick = onOpenDevicesSheet,
                shape = CircleShape,
                color = colorScheme.surfaceContainer.copy(alpha = 0.82f),
                border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.6f))
            ) {
                Row(
                    modifier = Modifier
                        .heightIn(min = 38.dp)
                        .padding(horizontal = 14.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    SeaowIcons.DeviceGlyph(
                        kind = snapshot.activeOutputKind,
                        size = 15.dp,
                        tint = colorScheme.primary
                    )
                    Text(
                        text = snapshot.activeOutputLabel,
                        style = MaterialTheme.typography.labelLarge,
                        color = if (snapshot.isRemoteConnectActive) colorScheme.primary else colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            // Symmetric 5-button Transport Row (Morphing Play/Pause CTA optically centered above Focus)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                val repeatTint = if (snapshot.repeatMode != NativeRepeatMode.OFF) {
                    colorScheme.primary
                } else {
                    colorScheme.onSurfaceVariant
                }
                IconButton(onClick = onCycleRepeat, modifier = Modifier.size(44.dp)) {
                    Text(
                        text = if (snapshot.repeatMode == NativeRepeatMode.ONE) "1⟳" else "⟳",
                        style = MaterialTheme.typography.titleMedium,
                        color = repeatTint
                    )
                }

                IconButton(onClick = onSkipPrevious, modifier = Modifier.size(52.dp)) {
                    SeaowIcons.Skip(forward = false, size = 25.dp, tint = colorScheme.onSurface)
                }

                Box(
                    modifier = Modifier
                        .size(72.dp)
                        .clip(RoundedCornerShape(playCornerDp))
                        .background(colorScheme.primary)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    if (snapshot.buffering) {
                        CircularProgressIndicator(
                            color = colorScheme.onPrimary,
                            strokeWidth = 2.5.dp,
                            modifier = Modifier.size(28.dp)
                        )
                    } else {
                        SeaowIcons.PlayPause(
                            playing = snapshot.playing,
                            size = 30.dp,
                            tint = colorScheme.onPrimary
                        )
                    }
                }

                IconButton(onClick = onSkipNext, modifier = Modifier.size(52.dp)) {
                    SeaowIcons.Skip(forward = true, size = 25.dp, tint = colorScheme.onSurface)
                }

                val shuffleTint = if (snapshot.shuffleMode != NativeShuffleMode.OFF) {
                    colorScheme.primary
                } else {
                    colorScheme.onSurfaceVariant
                }
                IconButton(onClick = onCycleShuffle, modifier = Modifier.size(44.dp)) {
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
