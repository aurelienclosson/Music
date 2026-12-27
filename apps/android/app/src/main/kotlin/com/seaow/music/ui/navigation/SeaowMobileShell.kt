package com.seaow.music.ui.navigation

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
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
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.SeaowAppViewModel
import com.seaow.music.UpdateUiState
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SleepTimerSheet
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
    val activeTrackHasVideoClip by viewModel.activeTrackHasVideoClip.collectAsState()
    val sleepTimer by viewModel.sleepTimer.collectAsState()
    val appLanguage by viewModel.appLanguage.collectAsState()
    val updateChannel by viewModel.updateChannel.collectAsState()
    val lastFmState by viewModel.lastFmState.collectAsState()
    val tasteResetDone by viewModel.tasteResetDone.collectAsState()
    val connectState by viewModel.connectCoordinator.state.collectAsState()
    val updateState by viewModel.updateUiState.collectAsState()
    val likedIds by viewModel.likedIds.collectAsState()
    val playlistTrackIds by viewModel.playlistTrackIds.collectAsState()
    val context = LocalContext.current

    LaunchedEffect(authState.initialized) {
        if (authState.initialized) {
            viewModel.checkUpdatesOnLaunchOnce(appVersionName, appVersionCode)
        }
    }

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
    var sleepSheetOpen by rememberSaveable { mutableStateOf(false) }
    var updateBannerDismissed by rememberSaveable { mutableStateOf(false) }

    val controller = viewModel.playerController
    val offlineSnap = libraryState.offlineSnapshot
    val offlineIds = offlineSnap.downloadedTrackIds

    val hasBackTarget = playlistPicker != null ||
        overflowTrack != null ||
        sleepSheetOpen ||
        devicesSheetOpen ||
        settingsSheetOpen ||
        nowPlayingExpanded ||
        collectionDetail != null ||
        artistDetail != null ||
        activeTab != SeaowMobileTab.HOME

    BackHandler(enabled = hasBackTarget) {
        when {
            playlistPicker != null -> viewModel.closePlaylistPicker()
            overflowTrack != null -> viewModel.closeTrackOverflow()
            sleepSheetOpen -> sleepSheetOpen = false
            devicesSheetOpen -> devicesSheetOpen = false
            settingsSheetOpen -> settingsSheetOpen = false
            nowPlayingExpanded -> nowPlayingExpanded = false
            collectionDetail != null -> viewModel.closeCollectionDetail()
            artistDetail != null -> viewModel.closeArtistDetail()
            activeTab != SeaowMobileTab.HOME -> activeTab = SeaowMobileTab.HOME
        }
    }

    val accountName = authState.snapshot.fullName.ifBlank { if (appLanguage == "en") "My account" else "Mon compte" }
    val accountSubtitle = authState.snapshot.handle?.takeIf { it.isNotBlank() }
        ?: if (authState.snapshot.plan.name == "PREMIUM") "Premium" else if (appLanguage == "en") "Signed in" else "Compte connecté"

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
                activeChannel = updateChannel,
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
                appLanguage = appLanguage,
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

        val showUpdateBanner = !updateBannerDismissed &&
            !updateState.isStoreManaged &&
            !nowPlayingExpanded &&
            (updateState.availableUpdate != null || updateState.stage in setOf("preparing", "downloading", "ready", "permission", "installing"))

        if (showUpdateBanner) {
            DiscreetUpdateBanner(
                updateState = updateState,
                isEn = appLanguage == "en",
                onAction = {
                    if (updateState.stage in setOf("ready", "permission")) {
                        viewModel.installPreparedUpdate()
                    } else {
                        viewModel.downloadAvailableUpdate()
                    }
                },
                onDismiss = { updateBannerDismissed = true },
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .statusBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 10.dp)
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

        if (nowPlayingExpanded && snapshot.currentTrack != null) {
            NowPlayingScreen(
                snapshot = snapshot,
                lyricsState = lyricsState,
                clipState = videoClipState,
                hasVideoClip = activeTrackHasVideoClip,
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
                onOpenArtist = { id, name, cov -> viewModel.openArtist(id, name, cov) }
            )
        }

        if (settingsSheetOpen) {
            SettingsScreen(
                accountName = accountName,
                accountSubtitle = accountSubtitle,
                accountAvatarUrl = authState.snapshot.avatarUrl,
                appLanguage = appLanguage,
                themeMode = themeMode,
                snapshot = snapshot,
                offlineTrackCount = offlineSnap.tracks.size,
                offlineTotalBytes = offlineSnap.totalBytes,
                appVersionName = appVersionName,
                updateChannel = updateChannel,
                updateState = updateState,
                lastFmState = lastFmState,
                tasteResetDone = tasteResetDone,
                onSelectLanguage = { viewModel.selectLanguage(it) },
                onSelectThemeMode = { viewModel.selectThemeMode(it) },
                onSelectUpdateChannel = { ch ->
                    viewModel.selectUpdateChannel(ch, appVersionName, appVersionCode)
                },
                onSelectEqPreset = { preset: FfiEqPresetId -> controller.applyEqPreset(preset) },
                onChangeEqBandGain = { idx, db -> controller.setEqBandGain(idx, db) },
                onToggleNormalization = { controller.setLoudnessNormalization(it) },
                onToggleCrossfade = { controller.setCrossfade(it) },
                onSelectStreamQuality = { q: FfiStreamQuality -> controller.setStreamQuality(q) },
                onResetTasteProfile = { viewModel.resetTasteProfile() },
                onSignInLastFm = { u, p -> viewModel.signInLastFm(u, p) },
                onSignOutLastFm = { viewModel.signOutLastFm() },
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
                sleepTimer = sleepTimer,
                onPlayNext = { viewModel.playNextTrack(it) },
                onAddToQueue = { viewModel.enqueueTrack(it) },
                onAddToPlaylist = { viewModel.openPlaylistPicker(it) },
                onToggleLike = { viewModel.toggleLikeTrack(it) },
                onToggleDownload = { viewModel.toggleDownloadTrack(it) },
                onOpenSleepTimer = { sleepSheetOpen = true },
                onShareTrack = { item ->
                    val shareText = "${item.title} — ${item.artist}\nhttps://music.youtube.com/watch?v=${item.id}"
                    val sendIntent = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(Intent.EXTRA_TEXT, shareText)
                    }
                    runCatching { context.startActivity(Intent.createChooser(sendIntent, null)) }
                },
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

        if (sleepSheetOpen) {
            SleepTimerSheet(
                sleepTimer = sleepTimer,
                onSelectMinutes = { viewModel.setSleepTimerMinutes(it) },
                onSelectEndOfTrack = { viewModel.setSleepTimerEndOfTrack() },
                onCancelTimer = { viewModel.cancelSleepTimer() },
                onDismiss = { sleepSheetOpen = false }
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
