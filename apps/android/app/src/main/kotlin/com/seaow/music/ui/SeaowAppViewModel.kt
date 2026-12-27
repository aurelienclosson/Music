package com.seaow.music.ui

import android.app.Application
import android.content.Context
import androidx.annotation.OptIn
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import androidx.media3.common.util.UnstableApi
import com.seaow.music.AndroidMediaDispatch
import com.seaow.music.AndroidStoragePaths
import com.seaow.music.AndroidUpdateController
import com.seaow.music.AndroidUpdateManifest
import com.seaow.music.AuthFlowResult
import com.seaow.music.BuildConfig
import com.seaow.music.SeaowMediaService
import com.seaow.music.UpdateUiState
import com.seaow.music.bridge.FfiHomeShelf
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiLyrics
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.bridge.RuntimeErrorKind
import com.seaow.music.bridge.RuntimeTasteSignalKind
import com.seaow.music.bridge.SeaowRuntimeException
import com.seaow.music.bridge.SeaowRuntimeGateway
import com.seaow.music.bridge.SeaowRuntimeHost
import com.seaow.music.bridge.SeaowRuntimeJson
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.media.NativeShuffleMode
import com.seaow.music.media.SeaowExoPlayerEngine
import com.seaow.music.media.SeaowNativePlayerController
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.ui.components.SeaowImageLoader
import com.seaow.music.ui.components.SeaowTrackRowItem
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.util.Locale

/**
 * Root Jetpack Compose ViewModel for Seaow Music Pure Native Android.
 *
 * Orchestrates live [FfiSeaowRuntime] authentication, Home/Explore/Library/Offline catalog
 * flows, lyrics, video clips, theme, Car Mode, and updates while delegating:
 * - Seaow Connect & Listen Together E2E to [SeaowConnectCoordinator]
 * - On-device `TasteEngine` (`Smart Flow`) & Sleep Timer to [SeaowTasteCoordinator]
 * - Collection / Artist / Overflow / Playlist Picker flows to [SeaowDetailCoordinator]
 */
@OptIn(UnstableApi::class)
class SeaowAppViewModel(application: Application) : AndroidViewModel(application) {

    private val appPrefs = application.getSharedPreferences("seaow_app_prefs", Context.MODE_PRIVATE)
    @Volatile private var runtimeRef: SeaowRuntimeGateway? = SeaowRuntimeHost.getOrNull()
    private val runtime: SeaowRuntimeGateway
        get() = runtimeRef ?: SeaowRuntimeHost.getOrOpen(getApplication()).also { runtimeRef = it }

    val playerEngine: SeaowExoPlayerEngine = SeaowMediaService.ensureEngine(application)
    val playerController: SeaowNativePlayerController = playerEngine.controller
    private val updateController: AndroidUpdateController = AndroidUpdateController.get(application)

    val connectCoordinator = SeaowConnectCoordinator(
        appContext = application,
        scope = viewModelScope,
        runtimeProvider = { runtime },
        playerController = playerController,
        onLog = {}
    )

    private val tasteCoordinator = SeaowTasteCoordinator(
        scope = viewModelScope,
        runtimeProvider = { runtime },
        playerController = playerController
    )

    private val _libraryState = MutableStateFlow(LibraryUiState())
    val libraryState: StateFlow<LibraryUiState> = _libraryState.asStateFlow()

    private val _likedIds = MutableStateFlow<Set<String>>(emptySet())
    val likedIds: StateFlow<Set<String>> = _likedIds.asStateFlow()

    private val _playlistTrackIds = MutableStateFlow<Set<String>>(emptySet())
    val playlistTrackIds: StateFlow<Set<String>> = _playlistTrackIds.asStateFlow()

    private val detailCoordinator = SeaowDetailCoordinator(
        scope = viewModelScope,
        runtimeProvider = { runtime },
        langProvider = { appLang },
        qualityProvider = { playerSnapshot.value.audioSettings.quality },
        isCollectionDownloaded = { id -> id in _libraryState.value.offlineSnapshot.downloadedCollectionIds },
        onRefreshLibrary = ::refreshLibraryAndOffline,
        onRefreshOffline = ::refreshOfflineSnapshotOnly,
        onTrackPlaylistStateChanged = { trackId, inAny ->
            _playlistTrackIds.update { if (inAny) it + trackId else it - trackId }
            playerController.setTrackInPlaylist(trackId, inAny)
        },
        onLog = {}
    )

    val playerSnapshot: StateFlow<SeaowPlayerSnapshot> = playerEngine.stateFlow
    val playbackError: StateFlow<String?> = playerEngine.playbackError
    val updateUiState: StateFlow<UpdateUiState> = updateController.uiState
    val sleepTimer: StateFlow<SleepTimerUiState> = tasteCoordinator.sleepTimer
    val collectionDetail: StateFlow<CollectionDetailUiState?> = detailCoordinator.collectionDetail
    val artistDetail: StateFlow<ArtistDetailUiState?> = detailCoordinator.artistDetail
    val overflowTrack: StateFlow<SeaowTrackRowItem?> = detailCoordinator.overflowTrack
    val playlistPicker: StateFlow<PlaylistPickerUiState?> = detailCoordinator.playlistPicker

    private val _themeMode = MutableStateFlow(
        SeaowThemeMode.fromId(appPrefs.getString("theme_mode", SeaowThemeMode.NOCTURNE.id))
    )
    val themeMode: StateFlow<SeaowThemeMode> = _themeMode.asStateFlow()

    private val _authState = MutableStateFlow(AuthUiState())
    val authState: StateFlow<AuthUiState> = _authState.asStateFlow()

    private val _homeState = MutableStateFlow(HomeUiState())
    val homeState: StateFlow<HomeUiState> = _homeState.asStateFlow()

    private val _exploreState = MutableStateFlow(ExploreUiState())
    val exploreState: StateFlow<ExploreUiState> = _exploreState.asStateFlow()

    private val _lyricsState = MutableStateFlow(LyricsUiState())
    val lyricsState: StateFlow<LyricsUiState> = _lyricsState.asStateFlow()

    private val _videoClipState = MutableStateFlow(VideoClipUiState())
    val videoClipState: StateFlow<VideoClipUiState> = _videoClipState.asStateFlow()

    private val _appLanguage = MutableStateFlow(
        appPrefs.getString("app_lang", null)?.takeIf { it == "fr" || it == "en" }
            ?: if (Locale.getDefault().language.lowercase(Locale.ROOT) == "en") "en" else "fr"
    )
    val appLanguage: StateFlow<String> = _appLanguage.asStateFlow()

    private val _updateChannel = MutableStateFlow(
        AndroidUpdateManifest.normalizeChannel(
            appPrefs.getString("update_channel", null) ?: BuildConfig.SEAOW_CHANNEL
        )
    )
    val updateChannel: StateFlow<String> = _updateChannel.asStateFlow()

    private val _activeTrackHasVideoClip = MutableStateFlow(false)
    val activeTrackHasVideoClip: StateFlow<Boolean> = _activeTrackHasVideoClip.asStateFlow()

    private val _lastFmState = MutableStateFlow(LastFmUiState())
    val lastFmState: StateFlow<LastFmUiState> = _lastFmState.asStateFlow()

    private val _tasteResetDone = MutableStateFlow(false)
    val tasteResetDone: StateFlow<Boolean> = _tasteResetDone.asStateFlow()

    private var searchDebounceJob: Job? = null
    private var lastLyricsTrackId: String? = null
    private var autoUpdateChecked = false

    val offlineDirectoryPath: String = AndroidStoragePaths.offlineDir(application.filesDir).absolutePath
    private val offlineTracksDirPath: String = File(offlineDirectoryPath, "tracks").absolutePath

    private val appLang: String
        get() = _appLanguage.value

    init {
        SeaowImageLoader.bindRuntimeProvider { runtime }
        SeaowMediaService.startServiceIfNeeded(application)

        playerController.onTrackTransition = { prev, listenedSec, completedNaturally, isReplay ->
            tasteCoordinator.onTrackTransition(prev, listenedSec, completedNaturally, isReplay)
        }

        viewModelScope.launch {
            playerSnapshot.collect { snap ->
                val activeTrack = snap.currentTrack
                if (activeTrack != null && activeTrack.id != lastLyricsTrackId) {
                    lastLyricsTrackId = activeTrack.id
                    tasteCoordinator.rememberRecentTrack(activeTrack.id)
                    loadLyricsForTrack(activeTrack)
                    probeVideoClipAvailability(activeTrack)
                    if (_videoClipState.value.trackId != null && _videoClipState.value.trackId != activeTrack.id) {
                        clearVideoClip()
                    }
                } else if (activeTrack == null) {
                    _activeTrackHasVideoClip.value = false
                }
                connectCoordinator.publishLocalPlaybackState(claimActive = false)
            }
        }

        bootstrapAuthAndCatalog()
    }

    fun bootstrapAuthAndCatalog() {
        viewModelScope.launch {
            val initial = withContext(Dispatchers.IO) {
                val rt = SeaowRuntimeHost.getOrOpen(getApplication())
                runtimeRef = rt
                runCatching { rt.authSnapshot() }.getOrDefault(com.seaow.music.bridge.RuntimeAuthSnapshot())
            }
            _authState.value = AuthUiState(initialized = true, snapshot = initial)
            refreshLastFmStatus()

            viewModelScope.launch {
                AndroidMediaDispatch.deepLinkEvents.collect { uri ->
                    connectCoordinator.claimPairingCode(uri)
                }
            }
            AndroidMediaDispatch.consumePendingDeepLink()?.let { uri ->
                connectCoordinator.claimPairingCode(uri)
            }
            connectCoordinator.initialize()

            if (initial.signedIn) {
                loadAllSignedInData()
                viewModelScope.launch(Dispatchers.IO) {
                    runCatching { runtime.refreshSession() }.onSuccess { refreshed ->
                        _authState.update { it.copy(snapshot = refreshed) }
                    }
                    runCatching { runtime.warmResolver() }
                }
            }
        }
    }

    private fun probeVideoClipAvailability(track: NativePlayerTrack) {
        _activeTrackHasVideoClip.value = track.hasVideoClip
        viewModelScope.launch {
            val hasClip = withContext(Dispatchers.IO) {
                runCatching { runtime.hasVideoClip(track.id) }.getOrDefault(track.hasVideoClip)
            }
            if (playerSnapshot.value.currentTrack?.id == track.id) {
                _activeTrackHasVideoClip.value = hasClip
            }
        }
    }

    fun handleAuthFlowResult(result: AuthFlowResult) {
        when (result) {
            AuthFlowResult.Cancelled -> _authState.update { it.copy(busy = false) }
            is AuthFlowResult.Failed -> _authState.update {
                it.copy(
                    busy = false,
                    errorMessage = if (appLang == "en") "Sign-in didn't finish. Please try again." else "La connexion n'a pas abouti. Réessayez."
                )
            }
            is AuthFlowResult.Captured -> {
                viewModelScope.launch {
                    _authState.update { it.copy(busy = true, errorMessage = null) }
                    val committed = withContext(Dispatchers.IO) {
                        runCatching {
                            runtime.verifyAndCommitCookies(
                                cookieHeader = result.cookieHeader,
                                authuser = result.authUser,
                                pageId = result.pageId,
                                cookieScopeVersion = result.cookieScopeVersion
                            )
                        }
                    }
                    committed.onSuccess { snap ->
                        _authState.value = AuthUiState(initialized = true, busy = false, snapshot = snap)
                        loadAllSignedInData()
                        viewModelScope.launch(Dispatchers.IO) { runCatching { runtime.warmResolver() } }
                    }.onFailure { err ->
                        val msg = when ((err as? SeaowRuntimeException)?.kind) {
                            RuntimeErrorKind.PREMIUM_REQUIRED ->
                                if (appLang == "en") "A Premium account is required." else "Un abonnement Premium est requis."
                            else ->
                                if (appLang == "en") "Sign-in didn't finish. Please try again." else "La connexion n'a pas abouti. Réessayez."
                        }
                        _authState.update { it.copy(busy = false, errorMessage = msg) }
                    }
                }
            }
        }
    }

    fun signOut() {
        viewModelScope.launch {
            playerController.pause()
            playerController.setQueue(emptyList(), 0, autoPlay = false)
            withContext(Dispatchers.IO) { runCatching { runtime.signOut() } }
            _likedIds.value = emptySet()
            _playlistTrackIds.value = emptySet()
            _homeState.value = HomeUiState()
            _exploreState.value = ExploreUiState()
            _libraryState.value = LibraryUiState()
            detailCoordinator.clearAll()
            _authState.value = AuthUiState(initialized = true)
        }
    }

    fun loadAllSignedInData() {
        refreshHome()
        refreshExplore(_exploreState.value.section)
        refreshLibraryAndOffline()
    }

    fun refreshHome() {
        viewModelScope.launch {
            _homeState.update { it.copy(loading = true, error = null) }
            val (forYouNow, homeRes) = withContext(Dispatchers.IO) {
                val forYou = runCatching {
                    val raw = runtime.tasteForYouNowJson(
                        12,
                        tasteCoordinator.currentLocalHour()
                    )
                    SeaowRuntimeJson.parseTasteCandidatesJson(raw).map { it.toFfiTrack() }
                }.getOrDefault(emptyList())
                val home = runCatching { SeaowRuntimeJson.parsePageJson(runtime.homeJson(appLang)) }
                Pair(forYou, home)
            }
            homeRes.onSuccess { page ->
                val shelves = buildList {
                    if (page.tracks.isNotEmpty()) {
                        add(FfiHomeShelf(title = page.header?.title?.ifBlank { "En rotation" } ?: "En rotation", items = page.tracks))
                    }
                    addAll(page.shelves)
                }
                _homeState.update { it.copy(loading = false, forYouNow = forYouNow, shelves = shelves, error = null) }
            }.onFailure { err ->
                _homeState.update {
                    it.copy(loading = false, forYouNow = forYouNow, error = err.message ?: "Erreur de chargement de l'accueil")
                }
            }
        }
    }

    fun selectHomeMood(mood: String) {
        _homeState.update { it.copy(selectedMood = mood) }
        if (mood == "Nouveautés") {
            viewModelScope.launch {
                val res = withContext(Dispatchers.IO) { runCatching { SeaowRuntimeJson.parsePageJson(runtime.browseJson("new", appLang)) } }
                res.onSuccess { page ->
                    val shelves = buildList {
                        if (page.tracks.isNotEmpty()) add(FfiHomeShelf(page.header?.title?.ifBlank { "Nouveautés" } ?: "Nouveautés", page.tracks))
                        addAll(page.shelves)
                    }
                    if (shelves.isNotEmpty() && _homeState.value.selectedMood == "Nouveautés") _homeState.update { it.copy(shelves = shelves) }
                }
            }
        } else if (mood == "Pour vous") {
            refreshHome()
        }
    }

    fun refreshExplore(section: String) {
        viewModelScope.launch {
            _exploreState.update { it.copy(loading = true, section = section, error = null) }
            val result = withContext(Dispatchers.IO) {
                runCatching { SeaowRuntimeJson.parsePageJson(runtime.browseJson(section, appLang)) }
            }
            result.onSuccess { page -> _exploreState.update { it.copy(loading = false, browsePage = page, error = null) } }
                .onFailure { err -> _exploreState.update { it.copy(loading = false, error = err.message) } }
        }
    }

    fun updateSearchQuery(query: String) {
        _exploreState.update { it.copy(query = query) }
        searchDebounceJob?.cancel()
        if (query.isBlank()) {
            _exploreState.update { it.copy(suggestions = emptyList(), searchResults = null, searching = false) }
            return
        }
        searchDebounceJob = viewModelScope.launch {
            delay(260L)
            _exploreState.update { it.copy(searching = true) }
            val (suggs, searchRes) = withContext(Dispatchers.IO) {
                val s = runCatching { runtime.suggest(query.trim(), appLang) }.getOrDefault(emptyList())
                val res = runCatching {
                    val rawSearch = runtime.searchJson(query.trim(), appLang)
                    val reranked = runCatching {
                        runtime.tasteRerankSearchJson(
                            rawSearch,
                            tasteCoordinator.currentLocalHour()
                        )
                    }.getOrDefault(rawSearch)
                    SeaowRuntimeJson.parseSearchResultsJson(reranked)
                }
                Pair(s, res)
            }
            _exploreState.update { st ->
                st.copy(
                    searching = false,
                    suggestions = suggs.take(6),
                    searchResults = searchRes.getOrNull(),
                    error = searchRes.exceptionOrNull()?.message
                )
            }
        }
    }

    fun refreshLibraryAndOffline() {
        viewModelScope.launch {
            _libraryState.update { it.copy(loading = true, error = null) }
            val (entriesRes, likedRes, offlineRes) = withContext(Dispatchers.IO) {
                val entries = runCatching { SeaowRuntimeJson.parseEntriesJson(runtime.libraryJson(appLang)) }
                val liked = runCatching { SeaowRuntimeJson.parseEntriesJson(runtime.playlistTracksJson("LM", appLang)) }
                val offline = runCatching { SeaowRuntimeJson.parseOfflineSnapshotJson(runtime.offlineSnapshotJson()) }
                Triple(entries, liked, offline)
            }
            val likedTracks = likedRes.getOrDefault(_libraryState.value.likedTracks)
            val offlineSnap = offlineRes.getOrDefault(_libraryState.value.offlineSnapshot)
            _likedIds.value = likedTracks.mapTo(HashSet()) { it.id }
            _libraryState.update {
                it.copy(
                    loading = false,
                    entries = entriesRes.getOrDefault(it.entries),
                    likedTracks = likedTracks,
                    offlineSnapshot = offlineSnap,
                    error = entriesRes.exceptionOrNull()?.message
                )
            }
            syncOfflinePathsIntoActiveQueue(offlineSnap.downloadedTrackIds)
        }
    }

    // --- Detail, Playlist & Overflow Delegations ---

    fun openCollection(kind: String, id: String, title: String, subtitle: String = "", coverUrl: String? = null) =
        detailCoordinator.openCollection(kind, id, title, subtitle, coverUrl)
    fun loadMoreCollectionTracks() = detailCoordinator.loadMoreCollectionTracks()
    fun closeCollectionDetail() = detailCoordinator.closeCollectionDetail()
    fun openArtist(artistId: String, name: String, coverUrl: String? = null) = detailCoordinator.openArtist(artistId, name, coverUrl)
    fun closeArtistDetail() = detailCoordinator.closeArtistDetail()
    fun toggleArtistSubscribe() = detailCoordinator.toggleArtistSubscribe()
    fun toggleCollectionSavedToLibrary() = detailCoordinator.toggleCollectionSavedToLibrary()
    fun toggleDownloadCurrentCollection() = detailCoordinator.toggleDownloadCurrentCollection()
    fun createPlaylist(title: String, description: String = "", onCreated: ((String) -> Unit)? = null) =
        detailCoordinator.createPlaylist(title, description, onCreated)
    fun renameCurrentPlaylist(newTitle: String) = detailCoordinator.renameCurrentPlaylist(newTitle)
    fun deleteCurrentPlaylist() = detailCoordinator.deleteCurrentPlaylist()
    fun openTrackOverflow(track: SeaowTrackRowItem) = detailCoordinator.openTrackOverflow(track)
    fun closeTrackOverflow() = detailCoordinator.closeTrackOverflow()
    fun openPlaylistPicker(track: SeaowTrackRowItem) = detailCoordinator.openPlaylistPicker(track)
    fun closePlaylistPicker() = detailCoordinator.closePlaylistPicker()
    fun toggleTrackInPlaylistChoice(playlistId: String, currentlyContains: Boolean) =
        detailCoordinator.toggleTrackInPlaylistChoice(playlistId, currentlyContains)

    // --- Playback, Taste & Offline Track Operations ---

    fun playTracks(
        tracks: List<FfiTrack>,
        startIndex: Int = 0,
        fromManualSearch: Boolean = false,
        smartShuffle: Boolean = false
    ) {
        val playable = tracks.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
        if (playable.isEmpty()) return
        val offlineIds = _libraryState.value.offlineSnapshot.downloadedTrackIds
        val nativeTracks = playable.map {
            it.toNativeTrack(offlineTracksDirPath, _likedIds.value, _playlistTrackIds.value, offlineIds)
        }
        val safeIdx = startIndex.coerceIn(0, nativeTracks.lastIndex)
        val picked = nativeTracks[safeIdx]

        if (fromManualSearch) tasteCoordinator.recordSignal(RuntimeTasteSignalKind.MANUAL_SEARCH_PICK, picked)
        if (smartShuffle) {
            playerController.setShuffleMode(NativeShuffleMode.SMART)
            viewModelScope.launch {
                val ranked = tasteCoordinator.rankTracks(nativeTracks, currentTrackId = null)
                playerController.setQueue(ranked, 0, autoPlay = true)
            }
        } else {
            playerController.setQueue(nativeTracks, safeIdx, autoPlay = true)
            if (playerSnapshot.value.shuffleMode == NativeShuffleMode.SMART && nativeTracks.size > 2) {
                tasteCoordinator.reRankUpcomingQueue(picked.id)
            }
        }
    }

    fun playCollectionById(kind: String, id: String, smartShuffle: Boolean = false) {
        val cleanId = id.removePrefix("VL")
        if (cleanId.isBlank()) return
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { SeaowRuntimeJson.parsePageJson(runtime.pageJson(kind, cleanId, appLang)) }
            }
            result.onSuccess { page ->
                if (page.tracks.isNotEmpty()) {
                    playTracks(page.tracks, startIndex = 0, fromManualSearch = false, smartShuffle = smartShuffle)
                }
            }
        }
    }

    fun playNextTrack(item: SeaowTrackRowItem) {
        val offlineIds = _libraryState.value.offlineSnapshot.downloadedTrackIds
        playerController.playNextInQueue(
            item.toFfiTrack().toNativeTrack(offlineTracksDirPath, _likedIds.value, _playlistTrackIds.value, offlineIds)
        )
    }

    fun enqueueTrack(item: SeaowTrackRowItem) {
        val offlineIds = _libraryState.value.offlineSnapshot.downloadedTrackIds
        playerController.enqueueTrack(
            item.toFfiTrack().toNativeTrack(offlineTracksDirPath, _likedIds.value, _playlistTrackIds.value, offlineIds)
        )
    }

    fun cycleShuffleMode() {
        playerController.cycleShuffleMode()
        if (playerSnapshot.value.shuffleMode == NativeShuffleMode.SMART) {
            playerSnapshot.value.currentTrack?.let { tasteCoordinator.reRankUpcomingQueue(it.id) }
        }
    }

    fun toggleLikeTrack(track: SeaowTrackRowItem) {
        val nextLiked = track.id !in _likedIds.value
        _likedIds.update { if (nextLiked) it + track.id else it - track.id }
        playerController.setTrackLiked(track.id, nextLiked)
        if (nextLiked) {
            val offlineIds = _libraryState.value.offlineSnapshot.downloadedTrackIds
            tasteCoordinator.recordSignal(
                RuntimeTasteSignalKind.LIKED,
                track.toFfiTrack().toNativeTrack(offlineTracksDirPath, _likedIds.value, _playlistTrackIds.value, offlineIds)
            )
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { runtime.setLike(track.id, if (nextLiked) "like" else "removelike", appLang) }
                .onFailure {
                    _likedIds.update { if (nextLiked) it - track.id else it + track.id }
                    playerController.setTrackLiked(track.id, !nextLiked)
                }
        }
    }

    fun toggleDownloadTrack(track: SeaowTrackRowItem) {
        val downloaded = track.id in _libraryState.value.offlineSnapshot.downloadedTrackIds
        viewModelScope.launch(Dispatchers.IO) {
            if (downloaded) {
                runtime.removeOfflineTrack(track.id)
            } else {
                val entryJson = SeaowRuntimeJson.serializeEntryJson(track.toFfiTrack())
                runCatching { runtime.downloadTrackJson(entryJson, playerSnapshot.value.audioSettings.quality) }
            }
            refreshOfflineSnapshotOnly()
        }
    }

    fun purgeOfflineVault() {
        viewModelScope.launch(Dispatchers.IO) {
            runtime.purgeOffline()
            refreshOfflineSnapshotOnly()
        }
    }

    fun resolveVideoClipForTrack(trackId: String) {
        _videoClipState.value = VideoClipUiState(trackId = trackId, loading = true)
        viewModelScope.launch {
            val res = withContext(Dispatchers.IO) { runCatching { runtime.resolveVideoStream(trackId, 720L) } }
            res.onSuccess { stream -> _videoClipState.value = VideoClipUiState(trackId = trackId, loading = false, stream = stream) }
                .onFailure { err -> _videoClipState.value = VideoClipUiState(trackId = trackId, loading = false, error = err.message ?: "Clip indisponible") }
        }
    }

    fun clearVideoClip() { _videoClipState.value = VideoClipUiState() }

    fun setSleepTimerMinutes(minutes: Int) = tasteCoordinator.setSleepTimerMinutes(minutes)
    fun setSleepTimerEndOfTrack() = tasteCoordinator.setSleepTimerEndOfTrack()
    fun cancelSleepTimer() = tasteCoordinator.cancelSleepTimer()

    fun selectLanguage(lang: String) {
        val normalized = if (lang == "en") "en" else "fr"
        _appLanguage.value = normalized
        appPrefs.edit().putString("app_lang", normalized).apply()
    }

    fun checkUpdatesOnLaunchOnce(versionName: String, versionCode: Long) {
        if (autoUpdateChecked) return
        autoUpdateChecked = true
        if (!updateController.distributionDecision().allowsDirectApkSideload) return
        updateController.checkForUpdates(versionName, versionCode, _updateChannel.value)
    }

    fun selectUpdateChannel(channel: String, versionName: String, versionCode: Long) {
        val normalized = AndroidUpdateManifest.normalizeChannel(channel)
        _updateChannel.value = normalized
        appPrefs.edit().putString("update_channel", normalized).apply()
        updateController.checkForUpdates(versionName, versionCode, normalized)
    }

    fun refreshLastFmStatus() {
        viewModelScope.launch {
            val parsed = withContext(Dispatchers.IO) {
                runCatching {
                    val obj = JSONObject(runtime.lastfmStatusJson())
                    LastFmUiState(
                        configured = obj.optBoolean("configured", false),
                        connected = obj.optBoolean("connected", false),
                        username = obj.optString("username", "").takeIf { it.isNotBlank() && it != "null" }
                    )
                }.getOrDefault(LastFmUiState())
            }
            _lastFmState.value = parsed
        }
    }

    fun signInLastFm(username: String, password: String) {
        _lastFmState.update { it.copy(busy = true, error = null) }
        viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { runtime.lastfmLogin(username, password) }
            }
            res.onSuccess {
                refreshLastFmStatus()
            }.onFailure {
                _lastFmState.update {
                    it.copy(
                        busy = false,
                        error = if (appLang == "en") "Wrong username or password." else "Nom d'utilisateur ou mot de passe incorrect."
                    )
                }
            }
        }
    }

    fun signOutLastFm() {
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { runtime.lastfmLogout() }
            refreshLastFmStatus()
        }
    }

    fun updateDiscoveredAudioOutputs(outputs: List<AudioOutputDevice>) {
        playerController.updateLocalAudioOutputs(outputs)
    }

    fun selectThemeMode(mode: SeaowThemeMode) {
        _themeMode.value = mode
        appPrefs.edit().putString("theme_mode", mode.id).apply()
    }

    fun checkForAppUpdates(versionName: String, versionCode: Long) =
        updateController.checkForUpdates(versionName, versionCode, _updateChannel.value)
    fun downloadAvailableUpdate() = updateController.downloadAvailableUpdate()
    fun installPreparedUpdate() = updateController.installPrepared()
    fun cancelUpdate() = updateController.cancel()

    fun resetTasteProfile() {
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                runCatching { runtime.tasteReset() }
            }
            _tasteResetDone.value = true
            refreshHome()
        }
    }

    private fun loadLyricsForTrack(track: NativePlayerTrack) {
        _lyricsState.value = LyricsUiState(trackId = track.id, loading = true)
        viewModelScope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    runtime.lyrics(
                        id = track.id,
                        lang = appLang,
                        title = track.title,
                        artist = track.artist,
                        album = track.album.takeIf { it.isNotBlank() },
                        durationSecs = track.durationSeconds.takeIf { it > 0 }
                    )
                }
            }
            if (playerSnapshot.value.currentTrack?.id == track.id) {
                _lyricsState.value = LyricsUiState(trackId = track.id, loading = false, lyrics = res.getOrDefault(FfiLyrics()))
            }
        }
    }

    private suspend fun refreshOfflineSnapshotOnly() {
        val snap = runCatching { SeaowRuntimeJson.parseOfflineSnapshotJson(runtime.offlineSnapshotJson()) }.getOrNull() ?: return
        _libraryState.update { it.copy(offlineSnapshot = snap) }
        syncOfflinePathsIntoActiveQueue(snap.downloadedTrackIds)
    }

    private fun syncOfflinePathsIntoActiveQueue(offlineIds: Set<String>) {
        playerSnapshot.value.queue.forEach { tr ->
            val expectedPath = if (tr.id in offlineIds) "$offlineTracksDirPath/${tr.id}.seao" else null
            if (tr.offlineSeaoPath != expectedPath) {
                playerController.updateTrackOfflinePath(tr.id, expectedPath)
            }
        }
    }

    // No user-facing log store in production UI.

    override fun onCleared() {
        connectCoordinator.stopAll()
        tasteCoordinator.dispose()
        searchDebounceJob?.cancel()
        super.onCleared()
    }
}
