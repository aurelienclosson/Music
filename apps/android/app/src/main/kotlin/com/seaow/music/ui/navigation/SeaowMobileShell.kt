package com.seaow.music.ui.navigation

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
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
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.media3.common.util.UnstableApi
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowExpressiveMotion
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

/**
 * Root Jetpack Compose mobile shell for 22h "Le Sanctuaire Sonore" Native Android:
 * hosts [SignInScreen], 3 tabs (`Accueil`, `Recherche`, `Bibliothèque`), full-bleed detail views,
 * `24.dp` Floating Mini-Player capsule (ROUND `CircleShape` Play/Pause + wavy [PixelWaveScrubber]),
 * `28.dp` 3-tab bottom nav capsule, and M3 modal sheets.
 */
enum class SeaowMobileTab(val label: String) {
    HOME("Accueil"),
    EXPLORE("Recherche"),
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

    val colorScheme = MaterialTheme.colorScheme

    if (!authState.initialized) {
        Box(
            modifier = modifier.fillMaxSize().background(colorScheme.background),
            contentAlignment = Alignment.Center
        ) {
            CircularProgressIndicator(color = colorScheme.primary)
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

    Box(modifier = modifier.fillMaxSize().background(colorScheme.background)) {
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
                downloadedCollectionIds = offlineSnap.downloadedCollectionIds,
                currentTrackId = snapshot.currentTrack?.id,
                isPlaying = snapshot.playing,
                onBack = { viewModel.closeArtistDetail() },
                onToggleSubscribe = { viewModel.toggleArtistSubscribe() },
                onPlayTracks = { tracks, idx, smart -> viewModel.playTracks(tracks, idx, false, smart) },
                onPlayCollectionById = { k, id, smart -> viewModel.playCollectionById(k, id, smart) },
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
                likedTracks = libraryState.likedTracks,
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
                onPlayCollectionById = { k, id, smart -> viewModel.playCollectionById(k, id, smart) },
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

        // 24.dp Floating Mini-Player Capsule + 28.dp 3-Tab Bottom Navigation Capsule Stack
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 14.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (snapshot.currentTrack != null) {
                FloatingMiniPlayerCapsule(
                    snapshot = snapshot,
                    onExpand = { nowPlayingExpanded = true },
                    onOpenDevices = {
                        viewModel.connectCoordinator.refreshDevices()
                        devicesSheetOpen = true
                    },
                    onTogglePlayPause = { controller.togglePlayPause() },
                    onSkipPrevious = { controller.previous() },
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
                onSetCarMode = { viewModel.setCarMode(it) },
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) }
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
    onOpenDevices: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val track = snapshot.currentTrack ?: return
    val dockShape = RoundedCornerShape(24.dp)
    val density = LocalDensity.current
    val swipeThresholdPx = with(density) { 52.dp.toPx() }
    var dragX by remember(track.id) { mutableFloatStateOf(0f) }

    val playContainer by animateColorAsState(
        targetValue = if (snapshot.playing) colorScheme.primary else colorScheme.primaryContainer,
        animationSpec = SeaowExpressiveMotion.effectsSpring(),
        label = "miniPlayContainer"
    )
    val playContent by animateColorAsState(
        targetValue = if (snapshot.playing) colorScheme.onPrimary else colorScheme.onPrimaryContainer,
        animationSpec = SeaowExpressiveMotion.effectsSpring(),
        label = "miniPlayContent"
    )
    val hasExternalOutput = snapshot.isRemoteConnectActive || snapshot.activeOutputKind == "bluetooth"

    Surface(
        modifier = Modifier
            .widthIn(max = 460.dp)
            .fillMaxWidth()
            .pointerInput(track.id) {
                detectHorizontalDragGestures(
                    onDragEnd = {
                        when {
                            dragX <= -swipeThresholdPx -> onSkipNext()
                            dragX >= swipeThresholdPx -> onSkipPrevious()
                        }
                        dragX = 0f
                    },
                    onDragCancel = { dragX = 0f },
                    onHorizontalDrag = { change, amount ->
                        change.consume()
                        dragX += amount
                    }
                )
            },
        shape = dockShape,
        color = colorScheme.surfaceContainerHigh.copy(alpha = 0.94f),
        border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.55f)),
        shadowElevation = 6.dp
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClick = onExpand)
                .padding(start = 10.dp, end = 8.dp, top = 8.dp, bottom = 6.dp)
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
                    cornerRadiusDp = 12
                )

                Spacer(modifier = Modifier.width(10.dp))

                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.titleSmall,
                        color = colorScheme.onSurface,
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
                            snapshot.activeOutputLabel
                        } else {
                            track.artist
                        }
                        Text(
                            text = subtitle,
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (snapshot.isRemoteConnectActive) {
                                colorScheme.primary
                            } else {
                                colorScheme.onSurfaceVariant
                            },
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }

                IconButton(onClick = onOpenDevices, modifier = Modifier.size(42.dp)) {
                    SeaowIcons.DeviceGlyph(
                        kind = snapshot.activeOutputKind,
                        size = 18.dp,
                        tint = if (hasExternalOutput) colorScheme.primary else colorScheme.onSurfaceVariant
                    )
                }

                Spacer(modifier = Modifier.width(2.dp))

                // Permanently ROUND CircleShape Play/Pause button (never morphs into a square!)
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .clip(CircleShape)
                        .background(playContainer)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(
                        playing = snapshot.playing,
                        size = 19.dp,
                        tint = playContent
                    )
                }

                Spacer(modifier = Modifier.width(2.dp))

                IconButton(onClick = onSkipNext, modifier = Modifier.size(42.dp)) {
                    SeaowIcons.Skip(forward = true, size = 18.dp, tint = colorScheme.onSurface)
                }
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing && !snapshot.buffering,
                onSeekSeconds = {},
                mini = true,
                modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp)
            )
        }
    }
}

@Composable
private fun FloatingBottomNavigationCapsule(
    activeTab: SeaowMobileTab,
    onSelectTab: (SeaowMobileTab) -> Unit
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val outerCapsuleShape = RoundedCornerShape(28.dp)
    val activePillShape = CircleShape

    Surface(
        modifier = Modifier
            .widthIn(max = 324.dp)
            .fillMaxWidth()
            .height(58.dp),
        shape = outerCapsuleShape,
        color = palette.navCapsuleBackground.toComposeColor(),
        border = BorderStroke(1.dp, palette.navCapsuleRim.toComposeColor()),
        shadowElevation = 8.dp
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            SeaowMobileTab.entries.forEach { tab ->
                val selected = tab == activeTab
                val pillBg by animateColorAsState(
                    targetValue = if (selected) colorScheme.secondaryContainer else Color.Transparent,
                    animationSpec = SeaowExpressiveMotion.effectsSpring(),
                    label = "navPillBg"
                )
                val ink by animateColorAsState(
                    targetValue = if (selected) colorScheme.onSecondaryContainer else colorScheme.onSurfaceVariant,
                    animationSpec = SeaowExpressiveMotion.effectsSpring(),
                    label = "navPillInk"
                )

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(activePillShape)
                        .background(pillBg)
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
}

@Composable
private fun NavTabGlyph(tab: SeaowMobileTab, tint: Color) {
    Canvas(modifier = Modifier.size(19.dp)) {
        val s = size.minDimension / 24f
        val stroke = Stroke(width = 2.05f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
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
                drawCircle(tint, radius = 6.8f * s, center = Offset(10.6f * s, 10.6f * s), style = stroke)
                drawLine(tint, Offset(15.6f * s, 15.6f * s), Offset(20.2f * s, 20.2f * s), 2.2f * s, StrokeCap.Round)
            }
            SeaowMobileTab.LIBRARY -> {
                drawRoundRect(tint, Offset(4.5f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawRoundRect(tint, Offset(10f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawLine(tint, Offset(16.2f * s, 5.2f * s), Offset(19.8f * s, 19.2f * s), 2.1f * s, StrokeCap.Round)
            }
        }
    }
}
