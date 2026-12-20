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
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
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
import androidx.media3.common.util.UnstableApi
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.SeaowAppViewModel
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.TrackCoverTile
import com.seaow.music.ui.screens.ArtistDetailScreen
import com.seaow.music.ui.screens.CollectionDetailScreen
import com.seaow.music.ui.screens.DevicesSheet
import com.seaow.music.ui.screens.ExploreScreen
import com.seaow.music.ui.screens.HomeScreen
import com.seaow.music.ui.screens.LibraryScreen
import com.seaow.music.ui.screens.NowPlayingScreen
import com.seaow.music.ui.screens.PlaylistPickerSheet
import com.seaow.music.ui.screens.SettingsScreen
import com.seaow.music.ui.screens.SignInScreen
import com.seaow.music.ui.screens.TrackOverflowSheet
import com.seaow.music.ui.toTrackRowItem

/**
 * Root Jetpack Compose mobile shell for Seaow Music Pure Native Android.
 *
 * Hosts authentication gating ([SignInScreen]), the three primary tabs (`Accueil`, `Explorer`,
 * `Bibliothèque`), detail views ([CollectionDetailScreen], [ArtistDetailScreen]), the floating
 * mini-player + navigation capsules, and modal overlays ([NowPlayingScreen], [DevicesSheet],
 * [SettingsScreen], [TrackOverflowSheet], [PlaylistPickerSheet]).
 */
enum class SeaowMobileTab(val label: String) {
    HOME("Accueil"),
    EXPLORE("Explorer"),
    LIBRARY("Bibliothèque")
}

@androidx.annotation.OptIn(UnstableApi::class)
@Composable
fun SeaowMobileShell(
    viewModel: SeaowAppViewModel,
    appVersionName: String,
    appVersionCode: Long,
    onRequestSignIn: (switchAccount: Boolean) -> Unit,
    onSelectLocalAudioOutput: (String) -> Unit,
    modifier: Modifier = Modifier
) {
    val authState by viewModel.authState.collectAsState()
    val themeMode by viewModel.themeMode.collectAsState()
    val snapshot by viewModel.playerSnapshot.collectAsState()
    val playbackError by viewModel.playbackError.collectAsState()
    val homeState by viewModel.homeState.collectAsState()
    val exploreState by viewModel.exploreState.collectAsState()
    val libraryState by viewModel.libraryState.collectAsState()
    val collectionDetail by viewModel.collectionDetail.collectAsState()
    val artistDetail by viewModel.artistDetail.collectAsState()
    val overflowTrack by viewModel.overflowTrack.collectAsState()
    val playlistPicker by viewModel.playlistPicker.collectAsState()
    val lyricsState by viewModel.lyricsState.collectAsState()
    val videoClipState by viewModel.videoClipState.collectAsState()
    val sleepTimer by viewModel.sleepTimer.collectAsState()
    val carMode by viewModel.carMode.collectAsState()
    val carModeAutoOffBt by viewModel.carModeAutoOffBt.collectAsState()
    val connectState by viewModel.connectCoordinator.state.collectAsState()
    val updateState by viewModel.updateUiState.collectAsState()
    val logsEntries by viewModel.logs.collectAsState()
    val likedIds by viewModel.likedIds.collectAsState()
    val playlistTrackIds by viewModel.playlistTrackIds.collectAsState()

    val palette = SeaowTheme.palette

    if (!authState.initialized) {
        Box(
            modifier = modifier.fillMaxSize().background(palette.background.toComposeColor()),
            contentAlignment = Alignment.Center
        ) {
            CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
        }
        return
    }

    if (!authState.signedIn) {
        SignInScreen(
            authState = authState,
            onStartSignIn = { onRequestSignIn(false) },
            modifier = modifier
        )
        return
    }

    var activeTab by rememberSaveable { mutableStateOf(SeaowMobileTab.HOME) }
    var nowPlayingExpanded by rememberSaveable { mutableStateOf(false) }
    var devicesSheetOpen by rememberSaveable { mutableStateOf(false) }
    var settingsSheetOpen by rememberSaveable { mutableStateOf(false) }

    val controller = viewModel.playerController
    val offlineSnap = libraryState.offlineSnapshot
    val offlineIds = offlineSnap.downloadedTrackIds

    val hasBackTarget = playlistPicker != null ||
        overflowTrack != null ||
        devicesSheetOpen ||
        settingsSheetOpen ||
        nowPlayingExpanded ||
        carMode ||
        collectionDetail != null ||
        artistDetail != null ||
        activeTab != SeaowMobileTab.HOME

    BackHandler(enabled = hasBackTarget) {
        when {
            playlistPicker != null -> viewModel.closePlaylistPicker()
            overflowTrack != null -> viewModel.closeTrackOverflow()
            devicesSheetOpen -> devicesSheetOpen = false
            settingsSheetOpen -> settingsSheetOpen = false
            carMode -> viewModel.setCarMode(false)
            nowPlayingExpanded -> nowPlayingExpanded = false
            collectionDetail != null -> viewModel.closeCollectionDetail()
            artistDetail != null -> viewModel.closeArtistDetail()
            activeTab != SeaowMobileTab.HOME -> activeTab = SeaowMobileTab.HOME
        }
    }

    val accountName = authState.snapshot.fullName.ifBlank { "Mon compte" }
    val accountSubtitle = authState.snapshot.handle?.takeIf { it.isNotBlank() }
        ?: if (authState.snapshot.plan.name == "PREMIUM") "YouTube Music Premium" else "Compte connecté"

    Box(modifier = modifier.fillMaxSize()) {
        val activeCollection = collectionDetail
        val activeArtist = artistDetail
        when {
            activeCollection != null -> CollectionDetailScreen(
                state = activeCollection,
                likedIds = likedIds,
                playlistTrackIds = playlistTrackIds,
                offlineTrackIds = offlineIds,
                isCollectionDownloaded = activeCollection.destination.id in offlineSnap.downloadedCollectionIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onBack = { viewModel.closeCollectionDetail() },
                onPlayAll = { tracks, startIdx, smart -> viewModel.playTracks(tracks, startIdx, false, smart) },
                onToggleSaveLibrary = { viewModel.toggleCollectionSavedToLibrary() },
                onToggleDownloadCollection = { viewModel.toggleDownloadCurrentCollection() },
                onLoadMore = { viewModel.loadMoreCollectionTracks() },
                onRenamePlaylist = { viewModel.renameCurrentPlaylist(it) },
                onDeletePlaylist = { viewModel.deleteCurrentPlaylist() },
                onOpenArtist = { id, name -> viewModel.openArtist(id, name) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onOpenTrackOverflow = { viewModel.openTrackOverflow(it) }
            )
            activeArtist != null -> ArtistDetailScreen(
                state = activeArtist,
                likedIds = likedIds,
                playlistTrackIds = playlistTrackIds,
                offlineTrackIds = offlineIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onBack = { viewModel.closeArtistDetail() },
                onToggleSubscribe = { viewModel.toggleArtistSubscribe() },
                onPlayTracks = { tracks, idx, smart -> viewModel.playTracks(tracks, idx, false, smart) },
                onOpenCollection = { k, id, t, sub, cov -> viewModel.openCollection(k, id, t, sub, cov) },
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onOpenTrackOverflow = { viewModel.openTrackOverflow(it) }
            )
            activeTab == SeaowMobileTab.HOME -> HomeScreen(
                accountInitial = accountName.take(1).ifBlank { "M" },
                accountAvatarUrl = authState.snapshot.avatarUrl,
                homeState = homeState,
                likedIds = likedIds,
                playlistTrackIds = playlistTrackIds,
                offlineTrackIds = offlineIds,
                downloadedCollectionIds = offlineSnap.downloadedCollectionIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onSelectMood = { viewModel.selectHomeMood(it) },
                onRefresh = { viewModel.refreshHome() },
                onOpenSearch = { activeTab = SeaowMobileTab.EXPLORE },
                onOpenSettings = { settingsSheetOpen = true },
                onPlayTracks = { tracks, idx, smart -> viewModel.playTracks(tracks, idx, false, smart) },
                onOpenCollection = { k, id, t, sub, cov -> viewModel.openCollection(k, id, t, sub, cov) },
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onOpenTrackOverflow = { viewModel.openTrackOverflow(it) }
            )
            activeTab == SeaowMobileTab.EXPLORE -> ExploreScreen(
                exploreState = exploreState,
                likedIds = likedIds,
                playlistTrackIds = playlistTrackIds,
                offlineTrackIds = offlineIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onSelectSection = { viewModel.refreshExplore(it) },
                onQueryChange = { viewModel.updateSearchQuery(it) },
                onPlayTracks = { tracks, idx, fromSearch -> viewModel.playTracks(tracks, idx, fromSearch, false) },
                onOpenCollection = { k, id, t, sub, cov -> viewModel.openCollection(k, id, t, sub, cov) },
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onOpenTrackOverflow = { viewModel.openTrackOverflow(it) }
            )
            else -> LibraryScreen(
                libraryState = libraryState,
                likedIds = likedIds,
                playlistTrackIds = playlistTrackIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onCreatePlaylist = { title -> viewModel.createPlaylist(title) },
                onPlayTracks = { tracks, idx, smart -> viewModel.playTracks(tracks, idx, false, smart) },
                onOpenCollection = { k, id, t, sub, cov -> viewModel.openCollection(k, id, t, sub, cov) },
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onOpenTrackOverflow = { viewModel.openTrackOverflow(it) },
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
                    onToggleLike = { viewModel.toggleLikeTrack(activeTrack.toTrackRowItem()) },
                    onTogglePlayPause = { controller.togglePlayPause() },
                    onSkipNext = { controller.next(autoTriggered = false) }
                )
            }

            FloatingBottomNavigationCapsule(
                activeTab = activeTab,
                onSelectTab = { nextTab ->
                    viewModel.closeCollectionDetail()
                    viewModel.closeArtistDetail()
                    activeTab = nextTab
                }
            )
        }

        if ((nowPlayingExpanded || carMode) && snapshot.currentTrack != null) {
            NowPlayingScreen(
                snapshot = snapshot,
                lyricsState = lyricsState,
                clipState = videoClipState,
                sleepTimer = sleepTimer,
                carMode = carMode,
                playbackError = playbackError,
                onCollapse = { nowPlayingExpanded = false },
                onTogglePlayPause = { controller.togglePlayPause() },
                onSkipPrevious = { controller.previous() },
                onSkipNext = { controller.next(autoTriggered = false) },
                onSeekSeconds = { controller.seekToSeconds(it) },
                onCycleRepeat = { controller.cycleRepeatMode() },
                onCycleShuffle = { viewModel.cycleShuffleMode() },
                onToggleFocus = { controller.toggleFocusMode() },
                onToggleLikeTrack = { viewModel.toggleLikeTrack(it) },
                onOpenPlaylistPicker = { viewModel.openPlaylistPicker(it) },
                onToggleDownloadCurrent = { viewModel.toggleDownloadTrack(it) },
                onOpenOverflowTrack = { viewModel.openTrackOverflow(it) },
                onOpenDevicesSheet = {
                    viewModel.connectCoordinator.refreshDevices()
                    devicesSheetOpen = true
                },
                onSelectQueueIndex = { controller.playTrackAt(it) },
                onClearUpcomingQueue = { controller.clearUpcomingQueue() },
                onRequestVideoClip = { viewModel.resolveVideoClipForTrack(it) },
                onClearVideoClip = { viewModel.clearVideoClip() },
                onSetSleepTimerMinutes = { viewModel.setSleepTimerMinutes(it) },
                onSetSleepTimerEndOfTrack = { viewModel.setSleepTimerEndOfTrack() },
                onCancelSleepTimer = { viewModel.cancelSleepTimer() },
                onSetCarMode = { viewModel.setCarMode(it) }
            )
        }

        if (settingsSheetOpen) {
            SettingsScreen(
                accountName = accountName,
                accountSubtitle = accountSubtitle,
                accountAvatarUrl = authState.snapshot.avatarUrl,
                themeMode = themeMode,
                snapshot = snapshot,
                carModeAutoOffBt = carModeAutoOffBt,
                offlineDirectoryPath = viewModel.offlineDirectoryPath,
                offlineTrackCount = offlineSnap.tracks.size,
                offlineTotalBytes = offlineSnap.totalBytes,
                appVersionName = appVersionName,
                updateState = updateState,
                logsEntries = logsEntries,
                onSelectThemeMode = { viewModel.selectThemeMode(it) },
                onSelectEqPreset = { preset: FfiEqPresetId -> controller.applyEqPreset(preset) },
                onChangeEqBandGain = { idx, db -> controller.setEqBandGain(idx, db) },
                onToggleNormalization = { controller.setLoudnessNormalization(it) },
                onToggleCrossfade = { controller.setCrossfade(it) },
                onSelectStreamQuality = { q: FfiStreamQuality -> controller.setStreamQuality(q) },
                onToggleCarModeAutoOffBt = { viewModel.setCarModeAutoOffBluetooth(it) },
                onResetTasteProfile = { viewModel.resetTasteProfile() },
                onClearOfflineStorage = { viewModel.purgeOfflineVault() },
                onCheckUpdates = { viewModel.checkForAppUpdates(appVersionName, appVersionCode) },
                onDownloadUpdate = { viewModel.downloadAvailableUpdate() },
                onInstallUpdate = { viewModel.installPreparedUpdate() },
                onCancelUpdate = { viewModel.cancelUpdate() },
                onSwitchAccount = {
                    settingsSheetOpen = false
                    onRequestSignIn(true)
                },
                onSignOut = {
                    settingsSheetOpen = false
                    viewModel.signOut()
                },
                onDismiss = { settingsSheetOpen = false }
            )
        }

        if (devicesSheetOpen) {
            DevicesSheet(
                snapshot = snapshot,
                connectState = connectState,
                onSelectLocalOutput = { id -> onSelectLocalAudioOutput(id) },
                onSelectRemoteDevice = { deviceId ->
                    controller.transferToRemoteDevice(deviceId)
                    devicesSheetOpen = false
                },
                onCreatePairingCode = { viewModel.connectCoordinator.createPairingCode() },
                onClaimPairingCode = { code -> viewModel.connectCoordinator.claimPairingCode(code) },
                onStartTogetherRoom = { code, asLeader ->
                    viewModel.connectCoordinator.startTogetherRoom(code, asLeader, accountName)
                },
                onLeaveTogetherRoom = { viewModel.connectCoordinator.leaveTogetherRoom() },
                onDismiss = { devicesSheetOpen = false }
            )
        }

        overflowTrack?.let { tr ->
            TrackOverflowSheet(
                track = tr,
                onPlayNext = { viewModel.playNextTrack(it) },
                onAddToQueue = { viewModel.enqueueTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onToggleDownload = { viewModel.toggleDownloadTrack(it) },
                onGoToAlbum = tr.albumId?.let {
                    { aid, title ->
                        nowPlayingExpanded = false
                        viewModel.openCollection("album", aid, title, tr.artist, tr.coverUrl)
                    }
                },
                onGoToArtist = tr.artistId?.let {
                    { artistId, name ->
                        nowPlayingExpanded = false
                        viewModel.openArtist(artistId, name, tr.coverUrl)
                    }
                },
                onDismiss = { viewModel.closeTrackOverflow() }
            )
        }

        playlistPicker?.let { picker ->
            PlaylistPickerSheet(
                state = picker,
                onToggleChoice = { pid, contains -> viewModel.toggleTrackInPlaylistChoice(pid, contains) },
                onCreatePlaylistAndAdd = { title ->
                    viewModel.createPlaylist(title) { newId ->
                        viewModel.toggleTrackInPlaylistChoice(newId, currentlyContains = false)
                        viewModel.closePlaylistPicker()
                    }
                },
                onDismiss = { viewModel.closePlaylistPicker() }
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
                coverUrl = track.cover,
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
                        color = if (snapshot.isRemoteConnectActive) palette.accentCrimson.toComposeColor()
                        else palette.inkSecondary.toComposeColor(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }

            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onToggleLike),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.Heart(liked = track.isLiked, size = 20.dp)
            }

            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onTogglePlayPause),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.PlayPause(playing = snapshot.playing, size = 22.dp)
            }

            Box(
                modifier = Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onSkipNext),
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
                    .background(if (selected) palette.navActivePill.toComposeColor() else Color.Transparent)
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
