part of 'catalog_controller.dart';

/// Collection detail, artist profile, and locale-reload operations for
/// [CatalogController].
extension CatalogControllerDetail on CatalogController {
  /// Opens an album, playlist, or podcast detail view while strictly preserving
  /// human titles and covers (never displaying raw `PL...`/`VL...`/`OLAK...` IDs).
  Future<void> openCollection({
    required String id,
    required String kind,
    String? seedTitle,
    String? seedSubtitle,
    String? seedCover,
  }) async {
    if (_isInactive) {
      return;
    }
    final cleanId = normalizeCollectionId(id);
    final cached = _collectionIndex[cleanId] ?? _collectionIndex[id];
    final strings = _stringsProvider();

    final initialTitle = resolveSafeCollectionTitle(
      headerTitle: null,
      knownTitle: seedTitle,
      cachedTitle: cached?.title,
      kind: kind,
      targetId: cleanId,
      fallbackPlaylist: strings.fallbackPlaylistTitle,
      fallbackAlbum: strings.fallbackAlbumTitle,
      fallbackPodcast: strings.fallbackPodcastTitle,
    );
    final initialSubtitle = _firstNonEmpty(<String?>[
      seedSubtitle,
      cached?.subtitle,
    ]);
    final initialCover = _firstNonEmptyNullable(<String?>[
      seedCover,
      cached?.cover,
    ]);

    final seq = ++_collectionRequestSeq;
    _activeCollection = CollectionDetailState(
      id: cleanId,
      kind: kind,
      title: initialTitle,
      subtitle: initialSubtitle,
      cover: initialCover,
      loading: true,
    );
    _safeNotify();

    try {
      final page = await _bridge.page(kind: kind, id: cleanId);
      if (_isInactive || seq != _collectionRequestSeq) {
        return;
      }
      var tracks = page.tracks;
      if (tracks.isEmpty &&
          (kind == 'playlist' ||
              isRawCollectionId(cleanId, targetId: cleanId))) {
        try {
          tracks = await _bridge.playlistTracks(cleanId);
        } catch (_) {
          // Keep page tracks if fallback fails.
        }
      }
      if (_isInactive || seq != _collectionRequestSeq) {
        return;
      }
      _indexPage(page);

      final header = page.header;
      final latestStrings = _stringsProvider();
      final resolvedTitle = resolveSafeCollectionTitle(
        headerTitle: header?.title,
        knownTitle: seedTitle,
        cachedTitle: cached?.title,
        kind: kind,
        targetId: cleanId,
        fallbackPlaylist: latestStrings.fallbackPlaylistTitle,
        fallbackAlbum: latestStrings.fallbackAlbumTitle,
        fallbackPodcast: latestStrings.fallbackPodcastTitle,
      );
      final resolvedSubtitle = _firstNonEmpty(<String?>[
        header?.subtitle,
        seedSubtitle,
        cached?.subtitle,
      ]);
      final resolvedCover = _firstNonEmptyNullable(<String?>[
        header?.cover,
        seedCover,
        cached?.cover,
        tracks.isNotEmpty ? tracks.first.cover : null,
      ]);

      _activeCollection = CollectionDetailState(
        id: cleanId,
        kind: kind,
        title: resolvedTitle,
        subtitle: resolvedSubtitle,
        description: header?.description ?? '',
        artist: header?.artist ?? '',
        artistId: header?.artistId,
        cover: resolvedCover,
        stats: header?.stats ?? '',
        audioPlaylistId: header?.audioPlaylistId,
        inLibrary: header?.inLibrary ?? false,
        tracks: tracks,
        shelves: page.shelves,
        continuation: page.continuation,
        loading: false,
      );
    } catch (error) {
      if (!_isInactive && seq == _collectionRequestSeq) {
        _activeCollection = _activeCollection?.copyWith(
          loading: false,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
      }
    } finally {
      if (!_isInactive && seq == _collectionRequestSeq) {
        _safeNotify();
      }
    }
  }

  /// Loads the next pagination batch for [activeCollection].
  Future<void> continueCollection() async {
    final current = _activeCollection;
    if (_isInactive ||
        current == null ||
        current.loadingMore ||
        current.continuation == null) {
      return;
    }
    final token = current.continuation!;
    final seq = _collectionRequestSeq;
    _activeCollection = current.copyWith(loadingMore: true, clearError: true);
    _safeNotify();

    try {
      final next = await _bridge.continuePage(token);
      final latest = _activeCollection;
      if (_isInactive ||
          seq != _collectionRequestSeq ||
          latest == null ||
          latest.id != current.id) {
        return;
      }
      _indexPage(next);
      final existingIds = latest.tracks.map((t) => t.id).toSet();
      final appendedTracks = <TrackItem>[
        ...latest.tracks,
        ...next.tracks.where((t) => !existingIds.contains(t.id)),
      ];
      _activeCollection = latest.copyWith(
        tracks: List<TrackItem>.unmodifiable(appendedTracks),
        shelves: List<CatalogShelf>.unmodifiable(<CatalogShelf>[
          ...latest.shelves,
          ...next.shelves,
        ]),
        continuation: next.continuation,
        clearContinuation: next.continuation == null,
        loadingMore: false,
      );
    } catch (error) {
      final latest = _activeCollection;
      if (!_isInactive &&
          seq == _collectionRequestSeq &&
          latest != null &&
          latest.id == current.id) {
        _activeCollection = latest.copyWith(
          loadingMore: false,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
      }
    } finally {
      if (!_isInactive && seq == _collectionRequestSeq) {
        _safeNotify();
      }
    }
  }

  /// Toggles saving the active album or playlist in the user's library.
  Future<bool> toggleSaveActiveCollection() async {
    final current = _activeCollection;
    if (_isInactive || current == null) {
      return false;
    }
    final targetPlaylistId = current.audioPlaylistId ?? current.id;
    final desired = !current.inLibrary;
    _activeCollection = current.copyWith(inLibrary: desired);
    _safeNotify();
    try {
      await _bridge.saveToLibrary(playlistId: targetPlaylistId, save: desired);
      return !_isInactive;
    } catch (error) {
      if (!_isInactive && _activeCollection?.id == current.id) {
        _activeCollection = _activeCollection!.copyWith(
          inLibrary: !desired,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
        _safeNotify();
      }
      return false;
    }
  }

  /// Opens an artist profile page with optimistic seed metadata.
  Future<void> openArtist({
    required String id,
    String? seedName,
    String? seedCover,
  }) async {
    if (_isInactive) {
      return;
    }
    final cleanId = id.trim();
    final seq = ++_artistRequestSeq;
    _activeArtist = ArtistDetailState(
      id: cleanId,
      name: sanitizeDisplayText(seedName ?? '').trim().isNotEmpty
          ? sanitizeDisplayText(seedName!).trim()
          : _stringsProvider().fallbackArtistTitle,
      cover: seedCover,
      loading: true,
    );
    _safeNotify();

    try {
      final page = await _bridge.page(kind: 'artist', id: cleanId);
      if (_isInactive || seq != _artistRequestSeq) {
        return;
      }
      _indexPage(page);
      final header = page.header;
      final resolvedName = _firstNonEmpty(<String?>[
        header?.title,
        seedName,
        _stringsProvider().fallbackArtistTitle,
      ]);
      _activeArtist = ArtistDetailState(
        id: cleanId,
        name: resolvedName,
        subtitle: header?.subtitle ?? '',
        description: header?.description ?? '',
        cover: _firstNonEmptyNullable(<String?>[header?.cover, seedCover]),
        subscribed: header?.subscribed ?? false,
        songsPlaylistId: page.songsPlaylistId,
        tracks: page.tracks,
        shelves: page.shelves,
        loading: false,
      );
    } catch (error) {
      if (!_isInactive && seq == _artistRequestSeq) {
        _activeArtist = _activeArtist?.copyWith(
          loading: false,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
      }
    } finally {
      if (!_isInactive && seq == _artistRequestSeq) {
        _safeNotify();
      }
    }
  }

  /// Toggles subscription on [activeArtist] with optimistic UI and rollback.
  Future<bool> toggleArtistSubscribe() async {
    final current = _activeArtist;
    if (_isInactive || current == null) {
      return false;
    }
    final desired = !current.subscribed;
    _activeArtist = current.copyWith(subscribed: desired);
    _safeNotify();
    try {
      await _bridge.toggleSubscribe(channelId: current.id, subscribe: desired);
      return !_isInactive;
    } catch (error) {
      if (!_isInactive && _activeArtist?.id == current.id) {
        _activeArtist = _activeArtist!.copyWith(
          subscribed: !desired,
          error: ProtocolConstants.mapErrorToConsumerMessage(
            error,
            _stringsProvider(),
          ),
        );
        _safeNotify();
      }
      return false;
    }
  }

  /// Reloads active catalog views immediately after a FR/EN locale change.
  Future<void> reloadForLanguage() async {
    if (_isInactive) {
      return;
    }
    final tasks = <Future<void>>[loadHome()];
    if (_explorePages.isNotEmpty) {
      tasks.add(loadExplore(_exploreSection));
    }
    final col = _activeCollection;
    if (col != null) {
      tasks.add(
        openCollection(
          id: col.id,
          kind: col.kind,
          seedTitle: _stripGenericFallbackSeed(col.title),
          seedSubtitle: col.subtitle,
          seedCover: col.cover,
        ),
      );
    }
    final artist = _activeArtist;
    if (artist != null) {
      tasks.add(
        openArtist(
          id: artist.id,
          seedName: _stripGenericFallbackSeed(artist.name),
          seedCover: artist.cover,
        ),
      );
    }
    await Future.wait<void>(tasks);
  }

  String? _stripGenericFallbackSeed(String value) {
    final clean = value.trim();
    const genericFallbacks = <String>{
      'Playlist',
      'Album',
      'Podcast',
      'Artiste',
      'Artist',
    };
    if (clean.isEmpty || genericFallbacks.contains(clean)) {
      return null;
    }
    return clean;
  }
}
