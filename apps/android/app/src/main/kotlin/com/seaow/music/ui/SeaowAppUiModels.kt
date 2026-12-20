package com.seaow.music.ui

import com.seaow.music.bridge.FfiCollection
import com.seaow.music.bridge.FfiHomeShelf
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiLyrics
import com.seaow.music.bridge.FfiSearchResults
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.bridge.RuntimeAuthSnapshot
import com.seaow.music.bridge.RuntimeConnectDevice
import com.seaow.music.bridge.RuntimeOfflineSnapshot
import com.seaow.music.bridge.RuntimePlaylistChoice
import com.seaow.music.bridge.RuntimeResolvedVideoStream
import com.seaow.music.bridge.RuntimeTasteCandidate
import com.seaow.music.media.NativePlayerTrack
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId

/**
 * Immutable Jetpack Compose UI state models and entity mappers for Seaow Music Pure Native Android.
 */
data class AuthUiState(
    val initialized: Boolean = false,
    val busy: Boolean = false,
    val snapshot: RuntimeAuthSnapshot = RuntimeAuthSnapshot(),
    val errorMessage: String? = null
) {
    val signedIn: Boolean get() = snapshot.signedIn
}

data class HomeUiState(
    val loading: Boolean = false,
    val forYouNow: List<FfiTrack> = emptyList(),
    val shelves: List<FfiHomeShelf> = emptyList(),
    val selectedMood: String = "Pour vous",
    val error: String? = null
)

data class ExploreUiState(
    val loading: Boolean = false,
    val section: String = "explore",
    val browsePage: FfiCollection = FfiCollection(),
    val query: String = "",
    val suggestions: List<String> = emptyList(),
    val searching: Boolean = false,
    val searchResults: FfiSearchResults? = null,
    val error: String? = null
)

data class LibraryUiState(
    val loading: Boolean = false,
    val entries: List<FfiTrack> = emptyList(),
    val likedTracks: List<FfiTrack> = emptyList(),
    val offlineSnapshot: RuntimeOfflineSnapshot = RuntimeOfflineSnapshot(),
    val error: String? = null
)

sealed class SeaowDetailDestination {
    data class Collection(
        val kind: String,
        val id: String,
        val title: String,
        val subtitle: String = "",
        val coverUrl: String? = null
    ) : SeaowDetailDestination()

    data class Artist(
        val artistId: String,
        val name: String,
        val coverUrl: String? = null
    ) : SeaowDetailDestination()
}

data class CollectionDetailUiState(
    val destination: SeaowDetailDestination.Collection,
    val loading: Boolean = true,
    val page: FfiCollection = FfiCollection(),
    val loadingMore: Boolean = false,
    val mutating: Boolean = false,
    val downloading: Boolean = false,
    val error: String? = null
)

data class ArtistDetailUiState(
    val destination: SeaowDetailDestination.Artist,
    val loading: Boolean = true,
    val page: FfiCollection = FfiCollection(),
    val togglingSubscribe: Boolean = false,
    val error: String? = null
)

data class PlaylistPickerUiState(
    val track: SeaowTrackRowItem,
    val loading: Boolean = true,
    val choices: List<RuntimePlaylistChoice> = emptyList(),
    val mutatingPlaylistId: String? = null,
    val error: String? = null
)

data class ConnectUiState(
    val paired: Boolean = false,
    val connected: Boolean = false,
    val busy: Boolean = false,
    val pairingCode: String? = null,
    val pairQrUri: String? = null,
    val devices: List<RuntimeConnectDevice> = emptyList(),
    val activeDeviceId: String? = null,
    val error: String? = null,
    val togetherRoomCode: String? = null,
    val togetherConnected: Boolean = false,
    val togetherRole: String? = null,
    val togetherPeers: List<String> = emptyList()
)

data class VideoClipUiState(
    val trackId: String? = null,
    val loading: Boolean = false,
    val stream: RuntimeResolvedVideoStream? = null,
    val error: String? = null
)

data class LyricsUiState(
    val trackId: String? = null,
    val loading: Boolean = false,
    val lyrics: FfiLyrics = FfiLyrics()
)

data class SleepTimerUiState(
    val active: Boolean = false,
    val remainingSeconds: Int = 0,
    val endOfTrack: Boolean = false
)

data class LastFmUiState(
    val configured: Boolean = false,
    val connected: Boolean = false,
    val username: String? = null,
    val busy: Boolean = false,
    val error: String? = null
)

fun FfiTrack.toTrackRowItem(
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>
): SeaowTrackRowItem = SeaowTrackRowItem(
    id = id,
    title = title,
    artist = artist.ifBlank { subtitle },
    album = album,
    coverUrl = cover,
    artistId = artistId ?: artists.firstOrNull()?.id,
    albumId = albumId,
    setVideoId = setVideoId,
    durationSeconds = durationSeconds.toInt(),
    coverHue = stableHueForId(id),
    isLiked = id in likedIds,
    isInPlaylist = id in playlistTrackIds,
    isDownloaded = id in offlineTrackIds,
    isExplicit = explicit
)

fun FfiTrack.toNativeTrack(
    offlineTracksDir: String,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>
): NativePlayerTrack = NativePlayerTrack(
    id = id,
    title = title,
    artist = artist.ifBlank { subtitle },
    album = album,
    cover = cover,
    durationSeconds = durationSeconds.toInt(),
    hue = stableHueForId(id),
    offlineSeaoPath = if (id in offlineTrackIds) "$offlineTracksDir/$id.seao" else null,
    isLiked = id in likedIds,
    isInPlaylist = id in playlistTrackIds,
    artistId = artistId ?: artists.firstOrNull()?.id,
    albumId = albumId,
    setVideoId = setVideoId,
    hasVideoClip = hasVideoClip
)

fun SeaowTrackRowItem.toFfiTrack(): FfiTrack = FfiTrack(
    kind = FfiItemKind.TRACK,
    id = id,
    title = title,
    artist = artist,
    artistId = artistId,
    album = album,
    albumId = albumId,
    cover = coverUrl,
    durationSeconds = durationSeconds.coerceAtLeast(0).toUInt(),
    explicit = isExplicit,
    setVideoId = setVideoId
)

fun NativePlayerTrack.toFfiTrack(): FfiTrack = FfiTrack(
    kind = FfiItemKind.TRACK,
    id = id,
    title = title,
    artist = artist,
    artistId = artistId,
    album = album,
    albumId = albumId,
    cover = cover,
    durationSeconds = durationSeconds.coerceAtLeast(0).toUInt(),
    setVideoId = setVideoId,
    hasVideoClip = hasVideoClip
)

fun NativePlayerTrack.toTrackRowItem(): SeaowTrackRowItem = SeaowTrackRowItem(
    id = id,
    title = title,
    artist = artist,
    album = album,
    coverUrl = cover,
    artistId = artistId,
    albumId = albumId,
    setVideoId = setVideoId,
    durationSeconds = durationSeconds,
    coverHue = hue,
    isLiked = isLiked,
    isInPlaylist = isInPlaylist,
    isDownloaded = isDownloadedOffline
)

fun NativePlayerTrack.toTasteCandidate(): RuntimeTasteCandidate = RuntimeTasteCandidate(
    id = id,
    title = title,
    artist = artist,
    album = album,
    durationSecs = durationSeconds,
    coverUrl = cover
)

fun RuntimeTasteCandidate.toFfiTrack(): FfiTrack = FfiTrack(
    kind = FfiItemKind.TRACK,
    id = id,
    title = title,
    artist = artist,
    album = album,
    cover = coverUrl,
    durationSeconds = durationSecs.coerceAtLeast(0).toUInt()
)
