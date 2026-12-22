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
    bool bumpOpenToken = true,
  }) async {
    if (_isInactive) {
      return;
    }
    final cleanId = normalizeCollectionId(id);
    final cached = _collectionIndex[cleanId] ?? _collectionIndex[id];
    final strings = _stringsProvider();
    final cacheKey = '$kind:$cleanId';
    final cachedPage =
        _collectionPageCache[cacheKey] ??
        readCachedPageDetail?.call(kind, cleanId);

    final initialTitle = resolveSafeCollectionTitle(
      headerTitle: cachedPage?.header?.title,
      knownTitle: seedTitle,
      cachedTitle: cached?.title,
      kind: kind,
      targetId: cleanId,
      fallbackPlaylist: strings.fallbackPlaylistTitle,
      fallbackAlbum: strings.fallbackAlbumTitle,
      fallbackPodcast: strings.fallbackPodcastTitle,
    );
    final initialSubtitle = _firstNonEmpty(<String?>[
      cachedPage?.header?.subtitle,
      seedSubtitle,
      cached?.subtitle,
    ]);
    final initialCover = _firstNonEmptyNullable(<String?>[
      cachedPage?.header?.cover,
      seedCover,
      cached?.cover,
      (cachedPage != null && cachedPage.tracks.isNotEmpty)
          ? cachedPage.tracks.first.cover
          : null,
    ]);

    final hasCachedTracks = cachedPage != null && !cachedPage.isEmpty;
    final seq = ++_collectionRequestSeq;
    final openToken = bumpOpenToken
        ? ++_collectionOpenToken
        : (_activeCollection?.openToken ?? _collectionOpenToken);
    _activeCollection = CollectionDetailState(
      id: cleanId,
      kind: kind,
      title: initialTitle,
      subtitle: initialSubtitle,
      description: sanitizeCollectionDescription(cachedPage?.header?.description),
      artist: cachedPage?.header?.artist ?? '',
      artistId: cachedPage?.header?.artistId,
      cover: initialCover,
      stats: cachedPage?.header?.stats ?? '',
      audioPlaylistId: cachedPage?.header?.audioPlaylistId,
      inLibrary: cachedPage?.header?.inLibrary ?? false,
      tracks: cachedPage?.tracks ?? const <TrackItem>[],
      shelves: cachedPage?.shelves ?? const <CatalogShelf>[],
      continuation: cachedPage?.continuation,
      loading: !hasCachedTracks,
      openToken: openToken,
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
      final enrichedPage = tracks == page.tracks
          ? page
          : page.copyWith(tracks: tracks);
      _storeCollectionPageCache(kind, cleanId, enrichedPage);
      _indexPage(enrichedPage);
      onPrefetchCoverUrls?.call(
        tracks.take(18).map((TrackItem t) => t.cover),
      );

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
        description: sanitizeCollectionDescription(header?.description),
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
        openToken: openToken,
      );
    } catch (error) {
      if (!_isInactive && seq == _collectionRequestSeq) {
        _activeCollection = _activeCollection?.copyWith(
          loading: false,
          error: hasCachedTracks
              ? null
              : ProtocolConstants.mapErrorToConsumerMessage(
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

  /// Opens an artist profile page with 0ms SWR cache hydration and live refresh.
  Future<void> openArtist({
    required String id,
    String? seedName,
    String? seedCover,
    bool bumpOpenToken = true,
  }) async {
    if (_isInactive) {
      return;
    }
    final cleanId = id.trim();
    final cachedPage =
        _artistPageCache[cleanId] ??
        readCachedPageDetail?.call('artist', cleanId);
    final hasCached = cachedPage != null && !cachedPage.isEmpty;
    final seq = ++_artistRequestSeq;
    final openToken = bumpOpenToken
        ? ++_artistOpenToken
        : (_activeArtist?.openToken ?? _artistOpenToken);
    _activeArtist = ArtistDetailState(
      id: cleanId,
      name: _firstNonEmpty(<String?>[
        cachedPage?.header?.title,
        seedName,
        _stringsProvider().fallbackArtistTitle,
      ]),
      subtitle: cachedPage?.header?.subtitle ?? '',
      description: sanitizeCollectionDescription(cachedPage?.header?.description),
      cover: _firstNonEmptyNullable(<String?>[
        cachedPage?.header?.cover,
        seedCover,
      ]),
      subscribed: cachedPage?.header?.subscribed ?? false,
      songsPlaylistId: cachedPage?.songsPlaylistId,
      tracks: cachedPage?.tracks ?? const <TrackItem>[],
      shelves: cachedPage?.shelves ?? const <CatalogShelf>[],
      loading: !hasCached,
      openToken: openToken,
    );
    _safeNotify();

    try {
      final page = await _bridge.page(kind: 'artist', id: cleanId);
      if (_isInactive || seq != _artistRequestSeq) {
        return;
      }
      _storeArtistPageCache(cleanId, page);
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
        description: sanitizeCollectionDescription(header?.description),
        cover: _firstNonEmptyNullable(<String?>[header?.cover, seedCover]),
        subscribed: header?.subscribed ?? false,
        songsPlaylistId: page.songsPlaylistId,
        tracks: page.tracks,
        shelves: page.shelves,
        loading: false,
        openToken: openToken,
      );
    } catch (error) {
      if (!_isInactive && seq == _artistRequestSeq) {
        _activeArtist = _activeArtist?.copyWith(
          loading: false,
          error: hasCached
              ? null
              : ProtocolConstants.mapErrorToConsumerMessage(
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

  /// Politely pre-warms Explore, Home Moods, top user playlists, and covers in
  /// the background so every tap across the app opens with 0ms delay.
  Future<void> warmPrefetch({
    required List<TrackItem> libraryPlaylists,
  }) async {
    if (_isInactive) {
      return;
    }
    final epoch = ++_prefetchEpoch;
    bool cancelled() => _isInactive || epoch != _prefetchEpoch;

    // 1. Warm cover disk cache for already-visible Home & Library items first.
    final initialCovers = <String?>[
      ..._forYouNow.map((t) => t.cover),
      for (final shelf in _homePage.shelves.take(4))
        ...shelf.entries.take(8).map((e) => e.cover),
      ...libraryPlaylists.take(12).map((p) => p.cover),
    ];
    onPrefetchCoverUrls?.call(initialCovers);

    // 2. Warm Explore sections (`explore`, `new`, `charts`) without disturbing UI.
    for (final section in const <ExploreSection>[
      ExploreSection.featured,
      ExploreSection.newReleases,
      ExploreSection.charts,
    ]) {
      if (cancelled()) return;
      if (!_explorePages.containsKey(section)) {
        try {
          final page = await _bridge.browse(section.browseKey);
          if (cancelled()) return;
          if (!page.isEmpty) {
            _explorePages[section] = page;
            _indexPage(page);
            onBrowseSectionLoaded?.call(section.browseKey, page);
          }
        } catch (_) {}
      }
    }

    // 3. Warm Home Moods (`chill`, `focus`, `night`, `podcasts`).
    for (final mood in const <HomeMood>[
      HomeMood.chill,
      HomeMood.focus,
      HomeMood.night,
      HomeMood.podcasts,
    ]) {
      if (cancelled()) return;
      if (pageForMood(mood).isEmpty) {
        await loadMood(mood, silent: true);
      }
    }

    // 4. Warm `LM` (Liked Music) + top 5 user playlists so tapping them is 0ms.
    final playlistIds = <String>{'LM'};
    for (final p in libraryPlaylists.take(5)) {
      final clean = normalizeCollectionId(p.id);
      if (clean.isNotEmpty) {
        playlistIds.add(clean);
      }
    }
    for (final pid in playlistIds) {
      if (cancelled()) return;
      final key = 'playlist:$pid';
      if (_collectionPageCache.containsKey(key)) {
        continue;
      }
      try {
        final page = await _bridge.page(kind: 'playlist', id: pid);
        if (cancelled()) return;
        var tracks = page.tracks;
        if (tracks.isEmpty) {
          try {
            tracks = await _bridge.playlistTracks(pid);
          } catch (_) {}
        }
        if (cancelled()) return;
        final enriched = tracks == page.tracks
            ? page
            : page.copyWith(tracks: tracks);
        if (!enriched.isEmpty) {
          _storeCollectionPageCache('playlist', pid, enriched);
          _indexPage(enriched);
        }
      } catch (_) {}
    }
  }

  void _storeCollectionPageCache(String kind, String id, CatalogPage page) {
    if (page.isEmpty) {
      return;
    }
    final key = '$kind:$id';
    _collectionPageCache.remove(key);
    _collectionPageCache[key] = page;
    while (_collectionPageCache.length >
        CatalogController._maxCollectionCacheEntries) {
      _collectionPageCache.remove(_collectionPageCache.keys.first);
    }
    onPageDetailLoaded?.call(kind, id, page);
  }

  void _storeArtistPageCache(String id, CatalogPage page) {
    if (page.isEmpty) {
      return;
    }
    _artistPageCache.remove(id);
    _artistPageCache[id] = page;
    while (_artistPageCache.length > CatalogController._maxArtistCacheEntries) {
      _artistPageCache.remove(_artistPageCache.keys.first);
    }
    onPageDetailLoaded?.call('artist', id, page);
  }

  /// Reloads active catalog views immediately after a FR/EN locale change.
  Future<void> reloadForLanguage() async {
    if (_isInactive) {
      return;
    }
    _moodPages.clear();
    final tasks = <Future<void>>[loadHome()];
    if (_homeMood != HomeMood.forYou) {
      tasks.add(loadMood(_homeMood));
    }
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
          bumpOpenToken: false,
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
          bumpOpenToken: false,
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
