package com.seaow.music.ui.navigation

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiLyricsLine
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowNativePlayerController
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.TrackCoverTile
import com.seaow.music.ui.screens.DevicesSheet
import com.seaow.music.ui.screens.ExploreScreen
import com.seaow.music.ui.screens.HomeScreen
import com.seaow.music.ui.screens.LibraryScreen
import com.seaow.music.ui.screens.NowPlayingScreen
import com.seaow.music.ui.screens.SeaowPlaylistSummary
import com.seaow.music.ui.screens.SeaowRecentCardItem
import com.seaow.music.ui.screens.SettingsScreen

/**
 * Root Jetpack Compose mobile shell for Seaow Music Tier B (`MobileNav.svelte` + `MobilePlayerBar.svelte`).
 *
 * Hosts the three primary mobile tabs (`Accueil`, `Explorer`, `Bibliothèque`), the floating
 * mini-player capsule with live `PixelWave` progress, the floating bottom navigation capsule with
 * safe-area clearance, and modal overlays ([NowPlayingScreen], [DevicesSheet], [SettingsScreen]).
 */
enum class SeaowMobileTab(val label: String) {
    HOME("Accueil"),
    EXPLORE("Explorer"),
    LIBRARY("Bibliothèque")
}

@Composable
fun SeaowMobileShell(
    snapshot: SeaowPlayerSnapshot,
    controller: SeaowNativePlayerController,
    themeMode: SeaowThemeMode,
    accountName: String,
    accountEmail: String,
    offlineDirectoryPath: String,
    appVersionName: String,
    distributionFlavor: String,
    isStoreManaged: Boolean,
    storeDisplayName: String,
    recentCards: List<SeaowRecentCardItem>,
    playlists: List<SeaowPlaylistSummary>,
    lyricsLines: List<FfiLyricsLine>,
    logsEntries: List<String>,
    onSelectThemeMode: (SeaowThemeMode) -> Unit,
    onSelectLocalAudioOutput: (String) -> Unit,
    onClearOfflineStorage: () -> Unit,
    onSignOut: () -> Unit,
    modifier: Modifier = Modifier
) {
    var activeTab by rememberSaveable { mutableStateOf(SeaowMobileTab.HOME) }
    var nowPlayingExpanded by rememberSaveable { mutableStateOf(false) }
    var devicesSheetOpen by rememberSaveable { mutableStateOf(false) }
    var settingsSheetOpen by rememberSaveable { mutableStateOf(false) }

    val hasOverlay = devicesSheetOpen || settingsSheetOpen || nowPlayingExpanded || activeTab != SeaowMobileTab.HOME
    BackHandler(enabled = hasOverlay) {
        when {
            devicesSheetOpen -> devicesSheetOpen = false
            settingsSheetOpen -> settingsSheetOpen = false
            nowPlayingExpanded -> nowPlayingExpanded = false
            activeTab != SeaowMobileTab.HOME -> activeTab = SeaowMobileTab.HOME
        }
    }

    val trackRows = snapshot.queue.map { tr ->
        SeaowTrackRowItem(
            id = tr.id,
            title = tr.title,
            artist = tr.artist,
            album = tr.album,
            durationSeconds = tr.durationSeconds,
            coverHue = tr.hue,
            isLiked = tr.isLiked,
            isInPlaylist = tr.isInPlaylist,
            isDownloaded = tr.isDownloadedOffline
        )
    }

    val onPlayTrackRow: (SeaowTrackRowItem) -> Unit = { clicked ->
        val idx = snapshot.queue.indexOfFirst { it.id == clicked.id }
        if (idx >= 0) controller.playTrackAt(idx)
    }

    Box(modifier = modifier.fillMaxSize()) {
        when (activeTab) {
            SeaowMobileTab.HOME -> HomeScreen(
                accountInitial = accountName.take(1).ifBlank { "S" },
                quickPicks = trackRows,
                recentCards = recentCards,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onOpenSearch = { activeTab = SeaowMobileTab.EXPLORE },
                onOpenSettings = { settingsSheetOpen = true },
                onPlayHeroSpotlight = { controller.playTrackAt(0) },
                onPlayTrack = onPlayTrackRow,
                onToggleLike = { controller.toggleLikeTrack(it.id) },
                onAddToPlaylist = { controller.toggleTrackInPlaylist(it.id) },
                onOpenTrackOverflow = { devicesSheetOpen = true }
            )
            SeaowMobileTab.EXPLORE -> ExploreScreen(
                trendingTracks = trackRows,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onPlayTrack = onPlayTrackRow,
                onToggleLike = { controller.toggleLikeTrack(it.id) },
                onAddToPlaylist = { controller.toggleTrackInPlaylist(it.id) },
                onOpenTrackOverflow = { devicesSheetOpen = true }
            )
            SeaowMobileTab.LIBRARY -> LibraryScreen(
                playlists = playlists,
                libraryTracks = trackRows,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onPlayTrack = onPlayTrackRow,
                onToggleLike = { controller.toggleLikeTrack(it.id) },
                onAddToPlaylist = { controller.toggleTrackInPlaylist(it.id) },
                onOpenTrackOverflow = { devicesSheetOpen = true },
                onOpenSettings = { settingsSheetOpen = true }
            )
        }

        // Floating Mini-Player + Floating Pill Bottom Navigation Stack
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 14.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            val activeTrack = snapshot.currentTrack
            if (activeTrack != null) {
                FloatingMiniPlayerCapsule(
                    snapshot = snapshot,
                    onExpand = { nowPlayingExpanded = true },
                    onToggleLike = { controller.toggleLikeTrack(activeTrack.id) },
                    onTogglePlayPause = { controller.togglePlayPause() },
                    onSkipNext = { controller.next(autoTriggered = false) }
                )
            }

            FloatingBottomNavigationCapsule(
                activeTab = activeTab,
                onSelectTab = { activeTab = it }
            )
        }

        if (nowPlayingExpanded && snapshot.currentTrack != null) {
            NowPlayingScreen(
                snapshot = snapshot,
                lyricsLines = lyricsLines,
                onCollapse = { nowPlayingExpanded = false },
                onTogglePlayPause = { controller.togglePlayPause() },
                onSkipPrevious = { controller.previous() },
                onSkipNext = { controller.next(autoTriggered = false) },
                onSeekSeconds = { controller.seekToSeconds(it) },
                onCycleRepeat = { controller.cycleRepeatMode() },
                onCycleShuffle = { controller.cycleShuffleMode() },
                onToggleFocus = { controller.toggleFocusMode() },
                onToggleLikeCurrent = { snapshot.currentTrack?.let { controller.toggleLikeTrack(it.id) } },
                onTogglePlaylistCurrent = { snapshot.currentTrack?.let { controller.toggleTrackInPlaylist(it.id) } },
                onOpenDevicesSheet = { devicesSheetOpen = true },
                onSelectQueueIndex = { controller.playTrackAt(it) },
                onClearUpcomingQueue = { controller.clearUpcomingQueue() }
            )
        }

        if (settingsSheetOpen) {
            SettingsScreen(
                accountName = accountName,
                accountEmail = accountEmail,
                themeMode = themeMode,
                snapshot = snapshot,
                offlineDirectoryPath = offlineDirectoryPath,
                offlineTrackCount = snapshot.queue.count { it.isDownloadedOffline },
                appVersionName = appVersionName,
                distributionFlavor = distributionFlavor,
                isStoreManaged = isStoreManaged,
                storeDisplayName = storeDisplayName,
                logsEntries = logsEntries,
                onSelectThemeMode = onSelectThemeMode,
                onSelectEqPreset = { preset: FfiEqPresetId -> controller.applyEqPreset(preset) },
                onChangeEqBandGain = { idx, db -> controller.setEqBandGain(idx, db) },
                onToggleNormalization = { controller.setLoudnessNormalization(it) },
                onToggleCrossfade = { controller.setCrossfade(it) },
                onSelectStreamQuality = { q: FfiStreamQuality -> controller.setStreamQuality(q) },
                onClearOfflineStorage = onClearOfflineStorage,
                onSignOut = onSignOut,
                onDismiss = { settingsSheetOpen = false }
            )
        }

        if (devicesSheetOpen) {
            DevicesSheet(
                snapshot = snapshot,
                onSelectLocalOutput = { id ->
                    onSelectLocalAudioOutput(id)
                },
                onSelectRemoteDevice = { deviceId ->
                    controller.transferToRemoteDevice(deviceId)
                    devicesSheetOpen = false
                },
                onDismiss = { devicesSheetOpen = false }
            )
        }
    }
}

@Composable
private fun FloatingMiniPlayerCapsule(
    snapshot: SeaowPlayerSnapshot,
    onExpand: () -> Unit,
    onToggleLike: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipNext: () -> Unit
) {
    val palette = SeaowTheme.palette
    val track = snapshot.currentTrack ?: return
    val shape = RoundedCornerShape(22.dp)

    Column(
        modifier = Modifier
            .widthIn(max = 460.dp)
            .fillMaxWidth()
            .clip(shape)
            .background(palette.surfaceCard.toComposeColor())
            .border(1.dp, palette.borderHairline.toComposeColor(), shape)
            .clickable(role = Role.Button, onClick = onExpand)
            .padding(start = 10.dp, end = 6.dp, top = 8.dp, bottom = 6.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically
        ) {
            TrackCoverTile(
                hue = track.hue,
                isCurrentTrack = true,
                isPlaying = snapshot.playing,
                tileSizeDp = 44,
                cornerRadiusDp = 11
            )

            Spacer(modifier = Modifier.width(10.dp))

            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = track.title,
                    style = MaterialTheme.typography.titleSmall,
                    color = palette.inkPrimary.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp)
                ) {
                    if (track.isDownloadedOffline) {
                        SeaowIcons.DownloadDone(size = 14.dp)
                    }
                    val subtitle = if (snapshot.isRemoteConnectActive) {
                        "${track.artist} · ${snapshot.activeOutputLabel}"
                    } else {
                        track.artist
                    }
                    Text(
                        text = subtitle,
                        style = MaterialTheme.typography.bodyMedium,
                        color = if (snapshot.isRemoteConnectActive) {
                            palette.accentCrimson.toComposeColor()
                        } else {
                            palette.inkSecondary.toComposeColor()
                        },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            // >= 48dp touch targets matching MobilePlayerBar.svelte
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onToggleLike),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Heart(liked = track.isLiked, size = 20.dp)
            }

            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onTogglePlayPause),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.PlayPause(playing = snapshot.playing, size = 22.dp)
            }

            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onSkipNext),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Skip(forward = true, size = 20.dp)
            }
        }

        PixelWaveScrubber(
            positionSeconds = snapshot.positionSeconds,
            durationSeconds = snapshot.durationSeconds,
            playing = snapshot.playing,
            onSeekSeconds = {},
            mini = true,
            modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp)
        )
    }
}

@Composable
private fun FloatingBottomNavigationCapsule(
    activeTab: SeaowMobileTab,
    onSelectTab: (SeaowMobileTab) -> Unit
) {
    val palette = SeaowTheme.palette
    val capsuleShape = RoundedCornerShape(999.dp)

    Row(
        modifier = Modifier
            .widthIn(max = 360.dp)
            .fillMaxWidth()
            .height(60.dp)
            .clip(capsuleShape)
            .background(palette.navCapsuleBackground.toComposeColor())
            .border(1.dp, palette.navCapsuleRim.toComposeColor(), capsuleShape)
            .padding(4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        SeaowMobileTab.entries.forEach { tab ->
            val selected = tab == activeTab
            val ink = if (selected) palette.inkPrimary.toComposeColor() else palette.inkMuted.toComposeColor()

            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .clip(capsuleShape)
                    .background(
                        if (selected) palette.navActivePill.toComposeColor()
                        else Color.Transparent
                    )
                    .clickable(role = Role.Tab) { onSelectTab(tab) },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically)
            ) {
                NavTabGlyph(tab = tab, tint = ink)
                Text(
                    text = tab.label,
                    fontFamily = SeaowInterFontFamily,
                    fontSize = 10.sp,
                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                    color = ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
    }
}

@Composable
private fun NavTabGlyph(tab: SeaowMobileTab, tint: Color) {
    Canvas(modifier = Modifier.size(19.dp)) {
        val s = size.minDimension / 24f
        val stroke = Stroke(width = 2.0f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        when (tab) {
            SeaowMobileTab.HOME -> {
                val house = Path().apply {
                    moveTo(4f * s, 10.5f * s)
                    lineTo(12f * s, 3.8f * s)
                    lineTo(20f * s, 10.5f * s)
                    lineTo(20f * s, 20f * s)
                    lineTo(4f * s, 20f * s)
                    close()
                }
                drawPath(house, tint, style = stroke)
            }
            SeaowMobileTab.EXPLORE -> {
                drawCircle(tint, radius = 8.5f * s, center = Offset(12f * s, 12f * s), style = stroke)
                val needle = Path().apply {
                    moveTo(15.6f * s, 8.4f * s)
                    lineTo(13.4f * s, 13.4f * s)
                    lineTo(8.4f * s, 15.6f * s)
                    lineTo(10.6f * s, 10.6f * s)
                    close()
                }
                drawPath(needle, tint, style = stroke)
            }
            SeaowMobileTab.LIBRARY -> {
                drawRoundRect(tint, Offset(4.5f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawRoundRect(tint, Offset(10f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawLine(tint, Offset(16.2f * s, 5.2f * s), Offset(19.8f * s, 19.2f * s), 2.1f * s, StrokeCap.Round)
            }
        }
    }
}
