package com.seaow.music.ui

import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.bridge.SeaowRuntimeGateway
import com.seaow.music.bridge.SeaowRuntimeJson
import com.seaow.music.ui.components.SeaowTrackRowItem
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Coordinates collection detail, artist detail, track overflow, and playlist picker flows via
 * [SeaowRuntimeGateway] so [SeaowAppViewModel] stays concise and modular.
 */
class SeaowDetailCoordinator(
    private val scope: CoroutineScope,
    private val runtimeProvider: () -> SeaowRuntimeGateway,
    private val langProvider: () -> String,
    private val qualityProvider: () -> FfiStreamQuality,
    private val isCollectionDownloaded: (String) -> Boolean,
    private val onRefreshLibrary: () -> Unit,
    private val onRefreshOffline: suspend () -> Unit,
    private val onTrackPlaylistStateChanged: (trackId: String, inAnyPlaylist: Boolean) -> Unit,
    private val onLog: (String) -> Unit
) {
    private val _collectionDetail = MutableStateFlow<CollectionDetailUiState?>(null)
    val collectionDetail: StateFlow<CollectionDetailUiState?> = _collectionDetail.asStateFlow()

    private val _artistDetail = MutableStateFlow<ArtistDetailUiState?>(null)
    val artistDetail: StateFlow<ArtistDetailUiState?> = _artistDetail.asStateFlow()

    private val _overflowTrack = MutableStateFlow<SeaowTrackRowItem?>(null)
    val overflowTrack: StateFlow<SeaowTrackRowItem?> = _overflowTrack.asStateFlow()

    private val _playlistPicker = MutableStateFlow<PlaylistPickerUiState?>(null)
    val playlistPicker: StateFlow<PlaylistPickerUiState?> = _playlistPicker.asStateFlow()

    fun openCollection(kind: String, id: String, title: String, subtitle: String = "", coverUrl: String? = null) {
        val cleanId = id.removePrefix("VL")
        val dest = SeaowDetailDestination.Collection(kind, cleanId, title, subtitle, coverUrl)
        _artistDetail.value = null
        _collectionDetail.value = CollectionDetailUiState(destination = dest, loading = true)
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { SeaowRuntimeJson.parsePageJson(runtimeProvider().pageJson(kind, cleanId, langProvider())) }
            }
            result.onSuccess { page ->
                _collectionDetail.update { cur ->
                    if (cur?.destination?.id == cleanId) cur.copy(loading = false, page = page, error = null) else cur
                }
            }.onFailure { err ->
                _collectionDetail.update { cur ->
                    if (cur?.destination?.id == cleanId) cur.copy(loading = false, error = err.message) else cur
                }
            }
        }
    }

    fun loadMoreCollectionTracks() {
        val current = _collectionDetail.value ?: return
        val token = current.page.continuation?.takeIf { it.isNotBlank() } ?: return
        if (current.loadingMore) return
        _collectionDetail.update { it?.copy(loadingMore = true) }
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { SeaowRuntimeJson.parsePageJson(runtimeProvider().continuePageJson(token, langProvider())) }
            }
            res.onSuccess { extra ->
                _collectionDetail.update { st ->
                    st?.copy(
                        loadingMore = false,
                        page = st.page.copy(
                            tracks = st.page.tracks + extra.tracks,
                            shelves = st.page.shelves + extra.shelves,
                            continuation = extra.continuation
                        )
                    )
                }
            }.onFailure {
                _collectionDetail.update { it?.copy(loadingMore = false) }
            }
        }
    }

    fun closeCollectionDetail() { _collectionDetail.value = null }

    fun openArtist(artistId: String, name: String, coverUrl: String? = null) {
        val dest = SeaowDetailDestination.Artist(artistId, name, coverUrl)
        _collectionDetail.value = null
        _artistDetail.value = ArtistDetailUiState(destination = dest, loading = true)
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { SeaowRuntimeJson.parsePageJson(runtimeProvider().pageJson("artist", artistId, langProvider())) }
            }
            result.onSuccess { page ->
                _artistDetail.update { cur ->
                    if (cur?.destination?.artistId == artistId) cur.copy(loading = false, page = page, error = null) else cur
                }
            }.onFailure { err ->
                _artistDetail.update { cur ->
                    if (cur?.destination?.artistId == artistId) cur.copy(loading = false, error = err.message) else cur
                }
            }
        }
    }

    fun closeArtistDetail() { _artistDetail.value = null }

    fun toggleArtistSubscribe() {
        val st = _artistDetail.value ?: return
        val currentlySub = st.page.header?.subscribed == true
        _artistDetail.update { it?.copy(togglingSubscribe = true) }
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { runtimeProvider().toggleSubscribe(st.destination.artistId, !currentlySub, langProvider()) }
            }
            _artistDetail.update { cur ->
                if (cur == null) null
                else if (res.isSuccess) cur.copy(
                    togglingSubscribe = false,
                    page = cur.page.copy(header = cur.page.header?.copy(subscribed = !currentlySub))
                ) else cur.copy(togglingSubscribe = false)
            }
        }
    }

    fun toggleCollectionSavedToLibrary() {
        val st = _collectionDetail.value ?: return
        val targetId = st.page.header?.audioPlaylistId ?: st.destination.id
        val currentlySaved = st.page.header?.inLibrary == true
        _collectionDetail.update { it?.copy(mutating = true) }
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { runtimeProvider().saveToLibrary(targetId, !currentlySaved, langProvider()) }
            }
            _collectionDetail.update { cur ->
                if (cur == null) null
                else if (res.isSuccess) cur.copy(
                    mutating = false,
                    page = cur.page.copy(header = cur.page.header?.copy(inLibrary = !currentlySaved))
                ) else cur.copy(mutating = false)
            }
            if (res.isSuccess) onRefreshLibrary()
        }
    }

    fun toggleDownloadCurrentCollection() {
        val st = _collectionDetail.value ?: return
        val downloaded = isCollectionDownloaded(st.destination.id)
        _collectionDetail.update { it?.copy(downloading = true) }
        scope.launch(Dispatchers.IO) {
            if (downloaded) {
                runtimeProvider().removeOfflineCollection(st.destination.id)
            } else {
                runCatching {
                    runtimeProvider().downloadCollectionJson(
                        st.destination.kind,
                        st.destination.id,
                        langProvider(),
                        qualityProvider()
                    )
                }
            }
            onRefreshOffline()
            _collectionDetail.update { it?.copy(downloading = false) }
        }
    }

    fun createPlaylist(title: String, description: String = "", onCreated: ((String) -> Unit)? = null) {
        val cleanTitle = title.trim()
        if (cleanTitle.isEmpty()) return
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    runtimeProvider().playlistCreate(
                        cleanTitle,
                        description.trim().takeIf { it.isNotEmpty() },
                        "PRIVATE",
                        langProvider()
                    )
                }
            }
            res.onSuccess { newId ->
                onLog("[seaow::library] Playlist créée ($cleanTitle)")
                onRefreshLibrary()
                onCreated?.invoke(newId)
            }
        }
    }

    fun renameCurrentPlaylist(newTitle: String) {
        val st = _collectionDetail.value ?: return
        val clean = newTitle.trim()
        if (clean.isEmpty()) return
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { runtimeProvider().playlistUpdate(st.destination.id, clean, null, langProvider()) }
            }
            if (res.isSuccess) {
                _collectionDetail.update { cur ->
                    cur?.copy(
                        destination = cur.destination.copy(title = clean),
                        page = cur.page.copy(header = cur.page.header?.copy(title = clean))
                    )
                }
                onRefreshLibrary()
            }
        }
    }

    fun deleteCurrentPlaylist() {
        val st = _collectionDetail.value ?: return
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching { runtimeProvider().playlistDelete(st.destination.id, langProvider()) }
            }
            if (res.isSuccess) {
                _collectionDetail.value = null
                onRefreshLibrary()
            }
        }
    }

    fun openTrackOverflow(track: SeaowTrackRowItem) { _overflowTrack.value = track }
    fun closeTrackOverflow() { _overflowTrack.value = null }

    fun openPlaylistPicker(track: SeaowTrackRowItem) {
        _overflowTrack.value = null
        _playlistPicker.value = PlaylistPickerUiState(track = track, loading = true)
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    SeaowRuntimeJson.parsePlaylistChoicesJson(runtimeProvider().playlistsForJson(track.id, langProvider()))
                }
            }
            _playlistPicker.update { cur ->
                if (cur?.track?.id != track.id) cur
                else cur.copy(
                    loading = false,
                    choices = res.getOrDefault(emptyList()),
                    error = res.exceptionOrNull()?.message
                )
            }
        }
    }

    fun closePlaylistPicker() { _playlistPicker.value = null }

    fun toggleTrackInPlaylistChoice(playlistId: String, currentlyContains: Boolean) {
        val picker = _playlistPicker.value ?: return
        _playlistPicker.update { it?.copy(mutatingPlaylistId = playlistId) }
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    runtimeProvider().playlistEdit(
                        playlistId = playlistId,
                        videoId = picker.track.id,
                        add = !currentlyContains,
                        allowDuplicate = false,
                        setVideoId = picker.track.setVideoId,
                        lang = langProvider()
                    )
                }
            }
            if (res.isSuccess) {
                val updatedChoices = picker.choices.map {
                    if (it.id == playlistId) it.copy(contains = !currentlyContains) else it
                }
                onTrackPlaylistStateChanged(picker.track.id, updatedChoices.any { it.contains })
                _playlistPicker.update { it?.copy(choices = updatedChoices, mutatingPlaylistId = null) }
            } else {
                _playlistPicker.update { it?.copy(mutatingPlaylistId = null, error = res.exceptionOrNull()?.message) }
            }
        }
    }

    fun clearAll() {
        _collectionDetail.value = null
        _artistDetail.value = null
        _overflowTrack.value = null
        _playlistPicker.value = null
    }
}
