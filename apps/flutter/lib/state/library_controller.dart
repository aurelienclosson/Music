import 'package:flutter/foundation.dart';

import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/settings.dart';
import '../models/social.dart';
import '../models/track.dart';

part 'library_controller_offline.dart';

/// Library screen tabs matching Mobile & Desktop shells.
enum LibraryTab { playlists, songs, albums, artists, downloaded }

/// Library sort modes.
enum LibrarySortMode { recentlyAdded, alphabetical, recentlyPlayed }

/// Manages user Library, Liked songs, Playlist CRUD, and Offline downloads
/// (including strict 2-step purge confirmation).
class LibraryController extends ChangeNotifier {
  LibraryController({
    required this._bridge,
    required this._stringsProvider,
    StreamQuality Function()? qualityProvider,
    this._onEntriesLoaded,
    this.onPlaylistOrderChanged,
  }) : _qualityProvider = qualityProvider ?? (() => StreamQuality.high);

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final StreamQuality Function() _qualityProvider;
  final void Function(Iterable<TrackItem>)? _onEntriesLoaded;
  Future<void> Function(List<String> orderedIds)? onPlaylistOrderChanged;

  LibraryTab _activeTab = LibraryTab.playlists;
  LibrarySortMode _sortMode = LibrarySortMode.recentlyAdded;
  List<String> _customPlaylistOrder = const <String>[];
  List<TrackItem> _libraryEntries = const <TrackItem>[];
  List<TrackItem> _likedTracks = const <TrackItem>[];
  Set<String> _likedIds = <String>{};
  OfflineSnapshot _offlineSnapshot = const OfflineSnapshot();
  final Set<String> _downloadingIds = <String>{};

  String? _pickerTrackId;
  List<PlaylistChoice> _pickerChoices = const <PlaylistChoice>[];
  bool _pickerLoading = false;

  bool _loading = false;
  bool _confirmPurgePending = false;
  String? _errorMessage;
  int _sessionEpoch = 0;
  int _refreshSeq = 0;
  int _pickerSeq = 0;
  int _offlineMutationSeq = 0;
  bool _shutdownLocked = false;
  bool _disposed = false;

  LibraryTab get activeTab => _activeTab;
  LibrarySortMode get sortMode => _sortMode;
  List<String> get customPlaylistOrder => _customPlaylistOrder;
  List<TrackItem> get libraryEntries => _libraryEntries;
  List<TrackItem> get likedTracks => _likedTracks;
  Set<String> get likedIds => Set<String>.unmodifiable(_likedIds);
  OfflineSnapshot get offlineSnapshot => _offlineSnapshot;
  Set<String> get downloadingIds => Set<String>.unmodifiable(_downloadingIds);
  String? get pickerTrackId => _pickerTrackId;
  List<PlaylistChoice> get pickerChoices => _pickerChoices;
  bool get pickerLoading => _pickerLoading;
  bool get loading => _loading;
  bool get confirmPurgePending => _confirmPurgePending;
  String? get errorMessage => _errorMessage;
  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Permanently invalidates in-flight library and offline operations during
  /// application shutdown.
  void lockShutdown() {
    _shutdownLocked = true;
    _sessionEpoch++;
    _refreshSeq++;
    _pickerSeq++;
  }

  bool isLiked(String videoId) => _likedIds.contains(videoId);
  bool isDownloaded(String videoId) =>
      _offlineSnapshot.downloadedTrackIds.contains(videoId);
  bool isDownloading(String id) =>
      _downloadingIds.contains(id) || _offlineSnapshot.queue.contains(id);

  List<TrackItem> get playlists {
    final raw = _libraryEntries
        .where((e) => e.kind == CatalogItemKind.playlist)
        .toList();
    if (_sortMode == LibrarySortMode.alphabetical) {
      raw.sort(
        (a, b) => a.title.toLowerCase().compareTo(b.title.toLowerCase()),
      );
      return List<TrackItem>.unmodifiable(raw);
    }
    if (_customPlaylistOrder.isEmpty) {
      return List<TrackItem>.unmodifiable(raw);
    }
    final rankById = <String, int>{};
    for (var i = 0; i < _customPlaylistOrder.length; i++) {
      rankById[_customPlaylistOrder[i]] = i;
    }
    final indexed = raw.asMap().entries.toList()
      ..sort((a, b) {
        final rankA = rankById[normalizeCollectionId(a.value.id)];
        final rankB = rankById[normalizeCollectionId(b.value.id)];
        if (rankA != null && rankB != null) {
          return rankA.compareTo(rankB);
        }
        if (rankA != null) {
          return -1;
        }
        if (rankB != null) {
          return 1;
        }
        return a.key.compareTo(b.key);
      });
    return List<TrackItem>.unmodifiable(indexed.map((e) => e.value));
  }

  List<TrackItem> get albums => _sortedEntries(
    _libraryEntries.where((e) => e.kind == CatalogItemKind.album),
  );

  List<TrackItem> get artists => _sortedEntries(
    _libraryEntries.where(
      (e) =>
          e.kind == CatalogItemKind.artist || e.kind == CatalogItemKind.profile,
    ),
  );

  List<TrackItem> get downloadedTracks => _sortedEntries(
    _offlineSnapshot.tracks.map((t) => t.entry),
  );

  List<TrackItem> _sortedEntries(Iterable<TrackItem> items) {
    final list = items.toList();
    if (_sortMode == LibrarySortMode.alphabetical) {
      list.sort(
        (a, b) => a.title.toLowerCase().compareTo(b.title.toLowerCase()),
      );
    }
    return List<TrackItem>.unmodifiable(list);
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  void setActiveTab(LibraryTab tab) {
    if (_activeTab != tab) {
      _activeTab = tab;
      _safeNotify();
    }
  }

  void setSortMode(LibrarySortMode mode) {
    if (_sortMode != mode) {
      _sortMode = mode;
      _safeNotify();
    }
  }

  /// Hydrates a persisted custom playlist order without triggering persistence.
  void setCustomPlaylistOrder(Iterable<String> orderedIds) {
    final cleaned = <String>[];
    final seen = <String>{};
    for (final raw in orderedIds) {
      final norm = normalizeCollectionId(raw);
      if (norm.isNotEmpty && seen.add(norm)) {
        cleaned.add(norm);
      }
    }
    if (!listEquals(_customPlaylistOrder, cleaned)) {
      _customPlaylistOrder = List<String>.unmodifiable(cleaned);
      _safeNotify();
    }
  }

  /// Moves the playlist at [oldIndex] to [newIndex] in the visible playlists
  /// grid and persists the resulting custom order.
  Future<void> reorderPlaylist(int oldIndex, int newIndex) async {
    final current = playlists.toList();
    if (oldIndex < 0 ||
        oldIndex >= current.length ||
        newIndex < 0 ||
        newIndex >= current.length ||
        oldIndex == newIndex) {
      return;
    }
    final moved = current.removeAt(oldIndex);
    current.insert(newIndex, moved);
    if (_sortMode == LibrarySortMode.alphabetical) {
      _sortMode = LibrarySortMode.recentlyAdded;
    }
    _customPlaylistOrder = List<String>.unmodifiable(
      current
          .map((e) => normalizeCollectionId(e.id))
          .where((id) => id.isNotEmpty),
    );
    _safeNotify();
    try {
      await onPlaylistOrderChanged?.call(_customPlaylistOrder);
    } catch (_) {
      // Persistence errors are non-fatal for in-memory UI reordering.
    }
  }

  void Function(List<TrackItem> entries, List<TrackItem> likedTracks)?
  onLibraryRefreshed;

  /// Hydrates cached Library entries and Liked tracks synchronously on cold
  /// start so Library and Sidebar playlists render immediately.
  void hydrateCachedLibrary(
    List<TrackItem> entries,
    List<TrackItem> likedTracks,
  ) {
    if (_disposed || (entries.isEmpty && likedTracks.isEmpty)) {
      return;
    }
    if (_libraryEntries.isEmpty && entries.isNotEmpty) {
      _libraryEntries = List<TrackItem>.unmodifiable(entries);
      _onEntriesLoaded?.call(_libraryEntries);
    }
    if (_likedTracks.isEmpty && likedTracks.isNotEmpty) {
      _likedTracks = List<TrackItem>.unmodifiable(likedTracks);
      _likedIds = _likedTracks.map((t) => t.id).toSet();
    }
    _safeNotify();
  }

  /// Refreshes library items, liked songs (`LM`), and offline downloads in parallel.
  Future<void> refreshAll() async {
    if (_isInactive) {
      return;
    }
    final sessionEpoch = _sessionEpoch;
    final refreshSeq = ++_refreshSeq;
    final offlineSeq = _offlineMutationSeq;
    final hasCachedContent =
        _libraryEntries.isNotEmpty || _likedTracks.isNotEmpty;
    if (!hasCachedContent) {
      _loading = true;
    }
    _errorMessage = null;
    _safeNotify();

    try {
      final results = await Future.wait<Object?>(<Future<Object?>>[
        _bridge.library(),
        _bridge
            .playlistTracks('LM')
            .catchError((_) => const <TrackItem>[]),
        _bridge
            .offlineSnapshot()
            .catchError((_) => const OfflineSnapshot()),
      ]);
      if (_isInactive ||
          sessionEpoch != _sessionEpoch ||
          refreshSeq != _refreshSeq) {
        return;
      }
      _libraryEntries = results[0] as List<TrackItem>;
      _likedTracks = results[1] as List<TrackItem>;
      _likedIds = _likedTracks.map((t) => t.id).toSet();
      if (offlineSeq == _offlineMutationSeq) {
        _offlineSnapshot = results[2] as OfflineSnapshot;
      }
      _onEntriesLoaded?.call(_libraryEntries);
      onLibraryRefreshed?.call(_libraryEntries, _likedTracks);
    } catch (error) {
      if (_isInactive ||
          sessionEpoch != _sessionEpoch ||
          refreshSeq != _refreshSeq) {
        return;
      }
      _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
        error,
        _stringsProvider(),
      );
    } finally {
      if (!_isInactive &&
          sessionEpoch == _sessionEpoch &&
          refreshSeq == _refreshSeq) {
        _loading = false;
        _safeNotify();
      }
    }
  }

  /// Optimistically likes or unlikes [track] with automatic rollback on failure.
  Future<bool> toggleLike(TrackItem track) async {
    if (_isInactive || track.id.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    final wasLiked = _likedIds.contains(track.id);
    final nextLiked = !wasLiked;

    if (nextLiked) {
      _likedIds = <String>{..._likedIds, track.id};
      _likedTracks = List<TrackItem>.unmodifiable(<TrackItem>[
        track.copyWith(isLiked: true),
        ..._likedTracks.where((t) => t.id != track.id),
      ]);
    } else {
      _likedIds = Set<String>.from(_likedIds)..remove(track.id);
      _likedTracks = List<TrackItem>.unmodifiable(
        _likedTracks.where((t) => t.id != track.id),
      );
    }
    _safeNotify();

    try {
      await _bridge.setLike(
        videoId: track.id,
        status: nextLiked ? 'like' : 'remove_like',
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      if (nextLiked) {
        await _bridge
            .tasteRecordSignal(
              ListeningSignalPayload(
                kind: ListeningSignalKind.liked,
                track: track,
                hourOfDay: DateTime.now().hour,
              ),
            )
            .catchError((_) {});
      }
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        if (wasLiked) {
          _likedIds = <String>{..._likedIds, track.id};
          _likedTracks = List<TrackItem>.unmodifiable(<TrackItem>[
            track.copyWith(isLiked: true),
            ..._likedTracks.where((t) => t.id != track.id),
          ]);
        } else {
          _likedIds = Set<String>.from(_likedIds)..remove(track.id);
          _likedTracks = List<TrackItem>.unmodifiable(
            _likedTracks.where((t) => t.id != track.id),
          );
        }
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  /// Creates a new playlist (optionally seeding [initialVideoId]).
  Future<String?> createPlaylist({
    required String title,
    String description = '',
    String privacy = 'PRIVATE',
    String? initialVideoId,
  }) async {
    final trimmed = title.trim();
    if (_isInactive || trimmed.isEmpty) {
      return null;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      final createdId = await _bridge.playlistCreate(
        title: trimmed,
        description: description.trim(),
        privacy: privacy,
        initialVideoId: initialVideoId,
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return null;
      }
      if (createdId.isNotEmpty) {
        final item = TrackItem(
          kind: CatalogItemKind.playlist,
          id: createdId,
          title: trimmed,
          subtitle: description.trim(),
        );
        _libraryEntries = List<TrackItem>.unmodifiable(<TrackItem>[
          item,
          ..._libraryEntries.where((e) => e.id != createdId),
        ]);
        _onEntriesLoaded?.call(<TrackItem>[item]);
        _safeNotify();
      }
      return createdId.isEmpty ? null : createdId;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return null;
    }
  }

  Future<bool> updatePlaylist({
    required String playlistId,
    String? title,
    String? description,
  }) async {
    if (_isInactive || playlistId.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.playlistUpdate(
        playlistId: playlistId,
        title: title,
        description: description,
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      final targetNorm = normalizeCollectionId(playlistId);
      TrackItem? updatedEntry;
      _libraryEntries = List<TrackItem>.unmodifiable(
        _libraryEntries.map((e) {
          if (normalizeCollectionId(e.id) == targetNorm) {
            updatedEntry = e.copyWith(
              title: title ?? e.title,
              subtitle: description ?? e.subtitle,
            );
            return updatedEntry!;
          }
          return e;
        }),
      );
      if (updatedEntry != null) {
        _onEntriesLoaded?.call(<TrackItem>[updatedEntry!]);
      }
      _safeNotify();
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  Future<bool> deletePlaylist(String playlistId) async {
    if (_isInactive || playlistId.isEmpty) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.playlistDelete(playlistId);
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      final targetNorm = normalizeCollectionId(playlistId);
      _libraryEntries = List<TrackItem>.unmodifiable(
        _libraryEntries.where(
          (e) => normalizeCollectionId(e.id) != targetNorm,
        ),
      );
      _safeNotify();
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  Future<void> loadPlaylistsForTrack(String videoId) async {
    if (_isInactive || videoId.isEmpty) {
      return;
    }
    final sessionEpoch = _sessionEpoch;
    final pickerSeq = ++_pickerSeq;
    _pickerTrackId = videoId;
    _pickerLoading = true;
    _safeNotify();
    try {
      final choices = await _bridge.playlistsFor(videoId);
      if (_isInactive ||
          sessionEpoch != _sessionEpoch ||
          pickerSeq != _pickerSeq ||
          _pickerTrackId != videoId) {
        return;
      }
      _pickerChoices = choices;
    } catch (error) {
      if (_isInactive ||
          sessionEpoch != _sessionEpoch ||
          pickerSeq != _pickerSeq) {
        return;
      }
      _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
        error,
        _stringsProvider(),
      );
    } finally {
      if (!_isInactive &&
          sessionEpoch == _sessionEpoch &&
          pickerSeq == _pickerSeq &&
          _pickerTrackId == videoId) {
        _pickerLoading = false;
        _safeNotify();
      }
    }
  }

  Future<bool> toggleTrackInPlaylist({
    required String playlistId,
    required String videoId,
    required bool add,
    String? setVideoId,
  }) async {
    if (_isInactive) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.playlistEdit(
        playlistId: playlistId,
        videoId: videoId,
        add: add,
        setVideoId: setVideoId,
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      if (_pickerTrackId == videoId) {
        _pickerChoices = List<PlaylistChoice>.unmodifiable(
          _pickerChoices.map(
            (c) => c.id == playlistId ? c.copyWith(contains: add) : c,
          ),
        );
        _safeNotify();
      }
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  Future<int> addTracksToPlaylist({
    required String playlistId,
    required List<String> videoIds,
  }) async {
    if (_isInactive || videoIds.isEmpty) {
      return 0;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      final added = await _bridge.playlistAddTracks(
        playlistId: playlistId,
        videoIds: videoIds,
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return 0;
      }
      return added;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return 0;
    }
  }

  Future<bool> setPlaylistCover({
    required String playlistId,
    String? bytesBase64,
    String? mimeType,
  }) async {
    if (_isInactive) {
      return false;
    }
    final sessionEpoch = _sessionEpoch;
    try {
      await _bridge.playlistSetCover(
        playlistId: playlistId,
        bytesBase64: bytesBase64,
        mimeType: mimeType,
      );
      if (_isInactive || sessionEpoch != _sessionEpoch) {
        return false;
      }
      return true;
    } catch (error) {
      if (!_isInactive && sessionEpoch == _sessionEpoch) {
        _errorMessage = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
        _safeNotify();
      }
      return false;
    }
  }

  void clearSessionData() {
    _sessionEpoch++;
    _refreshSeq++;
    _pickerSeq++;
    _offlineMutationSeq++;
    _loading = false;
    _pickerLoading = false;
    _libraryEntries = const <TrackItem>[];
    _customPlaylistOrder = const <String>[];
    _likedTracks = const <TrackItem>[];
    _likedIds = <String>{};
    _offlineSnapshot = const OfflineSnapshot();
    _downloadingIds.clear();
    _pickerTrackId = null;
    _pickerChoices = const <PlaylistChoice>[];
    _confirmPurgePending = false;
    _errorMessage = null;
    _safeNotify();
  }

  @override
  void dispose() {
    _disposed = true;
    lockShutdown();
    super.dispose();
  }
}
