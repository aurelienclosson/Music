import 'dart:async';

import 'package:flutter/foundation.dart';

import '../core/protocol_constants.dart';
import '../core/seaow_core_bridge.dart';
import '../core/text_sanitizer.dart';
import '../l10n/seaow_strings.dart';
import '../models/catalog.dart';
import '../models/track.dart';

part 'catalog_controller_detail.dart';

/// Home screen mood filter pills mapped to YouTube Music browse sections.
enum HomeMood {
  forYou(null),
  chill('mood_chill'),
  focus('mood_focus'),
  night('mood_night'),
  podcasts('podcasts');

  const HomeMood(this.browseKey);

  final String? browseKey;
}

/// Explore screen tab sections.
enum ExploreSection {
  featured('explore'),
  newReleases('new'),
  charts('charts'),
  podcasts('podcasts');

  const ExploreSection(this.browseKey);

  final String browseKey;
}

/// Search results type filter pills.
enum SearchFilter { all, songs, albums, artists, playlists }

/// Manages Home, Explore, Search, Collection Detail (with raw ID title
/// preservation), and Artist Profile browsing state with RAM + disk SWR caching.
class CatalogController extends ChangeNotifier {
  CatalogController({
    required this._bridge,
    required this._stringsProvider,
    this._searchDebounce = const Duration(milliseconds: 260),
  });

  static const int _maxCollectionCacheEntries = 32;
  static const int _maxArtistCacheEntries = 16;

  final SeaowCoreBridge _bridge;
  final SeaowStrings Function() _stringsProvider;
  final Duration _searchDebounce;

  HomeMood _homeMood = HomeMood.forYou;
  CatalogPage _homePage = const CatalogPage();
  List<TrackItem> _forYouNow = const <TrackItem>[];
  bool _homeLoading = false;
  String? _homeError;

  final Map<HomeMood, CatalogPage> _moodPages = <HomeMood, CatalogPage>{};
  final Set<HomeMood> _moodLoading = <HomeMood>{};
  final Map<HomeMood, int> _moodRequestSeq = <HomeMood, int>{};

  ExploreSection _exploreSection = ExploreSection.featured;
  final Map<ExploreSection, CatalogPage> _explorePages =
      <ExploreSection, CatalogPage>{};
  bool _exploreLoading = false;
  String? _exploreError;

  String _searchQuery = '';
  List<String> _searchSuggestions = const <String>[];
  SearchResults _searchResults = const SearchResults();
  SearchFilter _searchFilter = SearchFilter.all;
  bool _searchLoading = false;
  String? _searchError;
  final List<String> _recentSearches = <String>[];

  CollectionDetailState? _activeCollection;
  ArtistDetailState? _activeArtist;

  final Map<String, TrackItem> _collectionIndex = <String, TrackItem>{};
  final Map<String, CatalogPage> _collectionPageCache = <String, CatalogPage>{};
  final Map<String, CatalogPage> _artistPageCache = <String, CatalogPage>{};
  int _homeRequestSeq = 0;
  int _exploreRequestSeq = 0;
  int _collectionRequestSeq = 0;
  int _artistRequestSeq = 0;
  int _collectionOpenToken = 0;
  int _artistOpenToken = 0;
  int _searchRequestSeq = 0;
  int _prefetchEpoch = 0;
  Timer? _suggestTimer;
  bool _shutdownLocked = false;
  bool _disposed = false;

  CatalogPage? Function(String section)? readCachedBrowseSection;
  void Function(String section, CatalogPage page)? onBrowseSectionLoaded;
  CatalogPage? Function(String kind, String id)? readCachedPageDetail;
  void Function(String kind, String id, CatalogPage page)? onPageDetailLoaded;
  void Function(SearchResults results)? onSearchLoaded;
  void Function(Iterable<String?> coverUrls)? onPrefetchCoverUrls;

  bool get _isInactive => _disposed || _shutdownLocked || _bridge.isDisposed;

  /// Cancels any pending search debounce timer and optionally locks timer
  /// creation permanently during application shutdown.
  void cancelPendingTimers({bool lockShutdown = false}) {
    if (lockShutdown) {
      _shutdownLocked = true;
      _homeRequestSeq++;
      _exploreRequestSeq++;
      _searchRequestSeq++;
      _collectionRequestSeq++;
      _artistRequestSeq++;
      _prefetchEpoch++;
    }
    _suggestTimer?.cancel();
    _suggestTimer = null;
  }

  HomeMood get homeMood => _homeMood;
  CatalogPage get homePage => _homePage;
  List<TrackItem> get forYouNow => _forYouNow;
  bool get homeLoading => _homeLoading;
  String? get homeError => _homeError;

  /// Returns the catalog page for [mood] (`homePage` for `forYou`, dedicated
  /// mood/podcast feeds for `chill`, `focus`, `night`, and `podcasts`).
  CatalogPage pageForMood(HomeMood mood) {
    if (mood == HomeMood.forYou) {
      return _homePage;
    }
    final cached = _moodPages[mood];
    if (cached != null && !cached.isEmpty) {
      return cached;
    }
    if (mood == HomeMood.podcasts) {
      return _explorePages[ExploreSection.podcasts] ?? const CatalogPage();
    }
    return const CatalogPage();
  }

  /// True while [mood] is actively loading without any cached shelves yet.
  bool isMoodLoading(HomeMood mood) {
    if (mood == HomeMood.forYou) {
      return _homeLoading && _homePage.isEmpty;
    }
    if (!pageForMood(mood).isEmpty) {
      return false;
    }
    if (mood == HomeMood.podcasts && _exploreLoading) {
      return true;
    }
    return _moodLoading.contains(mood);
  }

  ExploreSection get exploreSection => _exploreSection;
  CatalogPage get activeExplorePage =>
      _explorePages[_exploreSection] ?? const CatalogPage();
  bool get exploreLoading => _exploreLoading;
  String? get exploreError => _exploreError;

  String get searchQuery => _searchQuery;
  List<String> get searchSuggestions => _searchSuggestions;
  SearchResults get searchResults => _searchResults;
  SearchFilter get searchFilter => _searchFilter;
  bool get searchLoading => _searchLoading;
  String? get searchError => _searchError;
  List<String> get recentSearches => List<String>.unmodifiable(_recentSearches);

  CollectionDetailState? get activeCollection => _activeCollection;
  ArtistDetailState? get activeArtist => _activeArtist;

  /// Filtered search entries matching the active [searchFilter].
  List<TrackItem> get filteredSearchEntries {
    final entries = _searchResults.entries;
    switch (_searchFilter) {
      case SearchFilter.all:
        return entries;
      case SearchFilter.songs:
        return entries.where((e) => e.isPlayable).toList(growable: false);
      case SearchFilter.albums:
        return entries
            .where((e) => e.kind == CatalogItemKind.album)
            .toList(growable: false);
      case SearchFilter.artists:
        return entries
            .where(
              (e) =>
                  e.kind == CatalogItemKind.artist ||
                  e.kind == CatalogItemKind.profile,
            )
            .toList(growable: false);
      case SearchFilter.playlists:
        return entries
            .where((e) => e.kind == CatalogItemKind.playlist)
            .toList(growable: false);
    }
  }

  /// Registers known collection metadata (e.g. from Library) so raw IDs never
  /// replace human titles when opening a collection detail view.
  void indexEntries(Iterable<TrackItem> entries) {
    for (final entry in entries) {
      if (entry.id.isEmpty) {
        continue;
      }
      final cleanId = normalizeCollectionId(entry.id);
      _collectionIndex[cleanId] = entry;
      _collectionIndex[entry.id] = entry;
    }
  }

  void _indexPage(CatalogPage page) {
    indexEntries(page.tracks);
    for (final shelf in page.shelves) {
      indexEntries(shelf.entries);
    }
  }

  void _safeNotify() {
    if (!_disposed) {
      notifyListeners();
    }
  }

  void Function(CatalogPage page, List<TrackItem> forYouNow)? onHomeLoaded;

  /// Hydrates cached Home shelves and recommendations synchronously on cold
  /// start so the Home view renders immediately while live data revalidates.
  void hydrateCachedHome(CatalogPage page, List<TrackItem> forYouNow) {
    if (_disposed || (page.isEmpty && forYouNow.isEmpty)) {
      return;
    }
    if (_homePage.isEmpty && !page.isEmpty) {
      _homePage = page;
      _indexPage(page);
    }
    if (_forYouNow.isEmpty && forYouNow.isNotEmpty) {
      _forYouNow = List<TrackItem>.unmodifiable(forYouNow);
    }
    _safeNotify();
  }

  /// Loads Home page and personalized "Pour vous" recommendations.
  Future<void> loadHome() async {
    if (_isInactive) {
      return;
    }
    final seq = ++_homeRequestSeq;
    final hasCachedContent = !_homePage.isEmpty || _forYouNow.isNotEmpty;
    if (!hasCachedContent) {
      _homeLoading = true;
    }
    _homeError = null;
    _safeNotify();
    try {
      final results = await Future.wait<Object?>(<Future<Object?>>[
        _bridge.home(),
        _bridge
            .tasteForYouNow(limit: 12, hourOfDay: DateTime.now().hour)
            .catchError((_) => const <TrackItem>[]),
      ]);
      if (_isInactive || seq != _homeRequestSeq) {
        return;
      }
      final nextPage = results[0] as CatalogPage;
      final nextForYou = results[1] as List<TrackItem>;
      if (!nextPage.isEmpty || _homePage.isEmpty) {
        _homePage = nextPage;
      }
      if (nextForYou.isNotEmpty || _forYouNow.isEmpty) {
        _forYouNow = nextForYou;
      }
      _indexPage(_homePage);
      onHomeLoaded?.call(_homePage, _forYouNow);
    } catch (error) {
      if (!_isInactive && seq == _homeRequestSeq && !hasCachedContent) {
        _homeError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
    } finally {
      if (!_isInactive && seq == _homeRequestSeq) {
        _homeLoading = false;
        _safeNotify();
      }
    }
  }

  Future<void> refreshForYouNow() async {
    if (_isInactive) {
      return;
    }
    try {
      final next = await _bridge.tasteForYouNow(
        limit: 12,
        hourOfDay: DateTime.now().hour,
      );
      if (_isInactive) {
        return;
      }
      _forYouNow = next;
      _safeNotify();
    } catch (_) {
      // Non-fatal refresh.
    }
  }

  /// Hydrates a cached browse section (Explore or HomeMood) synchronously on
  /// cold start so switching tabs or moods shows shelves at 0 ms.
  void hydrateCachedBrowseSection(String section, CatalogPage page) {
    if (_disposed || page.isEmpty) {
      return;
    }
    for (final s in ExploreSection.values) {
      if (s.browseKey == section && !_explorePages.containsKey(s)) {
        _explorePages[s] = page;
        _indexPage(page);
      }
    }
    for (final m in HomeMood.values) {
      if (m.browseKey == section && !_moodPages.containsKey(m)) {
        _moodPages[m] = page;
        _indexPage(page);
      }
    }
  }

  Future<void> setHomeMood(HomeMood mood) async {
    if (_homeMood == mood) {
      if (mood == HomeMood.podcasts &&
          _exploreSection != ExploreSection.podcasts) {
        _exploreSection = ExploreSection.podcasts;
        _safeNotify();
        await loadMood(HomeMood.podcasts);
      }
      return;
    }
    _homeMood = mood;
    if (mood == HomeMood.podcasts) {
      _exploreSection = ExploreSection.podcasts;
    }
    final key = mood.browseKey;
    if (key != null && !_moodPages.containsKey(mood)) {
      final diskCached = readCachedBrowseSection?.call(key);
      if (diskCached != null && !diskCached.isEmpty) {
        _moodPages[mood] = diskCached;
        if (mood == HomeMood.podcasts) {
          _explorePages[ExploreSection.podcasts] = diskCached;
        }
        _indexPage(diskCached);
      }
    }
    _safeNotify();
    if (mood != HomeMood.forYou) {
      await loadMood(mood);
    }
  }

  /// Loads a dedicated Home mood feed (`chill`, `focus`, `night`, `podcasts`)
  /// using SWR caching so returning to a mood is instantaneous.
  Future<void> loadMood(HomeMood mood, {bool silent = false}) async {
    final key = mood.browseKey;
    if (_isInactive || key == null) {
      return;
    }
    if (!_moodPages.containsKey(mood)) {
      final diskCached = readCachedBrowseSection?.call(key);
      if (diskCached != null && !diskCached.isEmpty) {
        _moodPages[mood] = diskCached;
        _indexPage(diskCached);
      }
    }
    final hasCached = !pageForMood(mood).isEmpty;
    final seq = (_moodRequestSeq[mood] ?? 0) + 1;
    _moodRequestSeq[mood] = seq;
    if (!hasCached && !silent) {
      _moodLoading.add(mood);
      _safeNotify();
    }
    try {
      final page = await _bridge.browse(key);
      if (_isInactive || _moodRequestSeq[mood] != seq) {
        return;
      }
      if (!page.isEmpty || !hasCached) {
        _moodPages[mood] = page;
        if (mood == HomeMood.podcasts) {
          _explorePages[ExploreSection.podcasts] = page;
        }
        _indexPage(page);
        onBrowseSectionLoaded?.call(key, page);
      }
    } catch (_) {
      // Preserve any cached shelves silently.
    } finally {
      if (!_isInactive && _moodRequestSeq[mood] == seq) {
        _moodLoading.remove(mood);
        if (!silent || _homeMood == mood) {
          _safeNotify();
        }
      }
    }
  }

  /// Loads an Explore section (`explore`, `new`, `charts`, `podcasts`) with
  /// instant RAM/disk SWR hydration and silent live revalidation.
  Future<void> loadExplore(ExploreSection section) async {
    if (_isInactive) {
      return;
    }
    final seq = ++_exploreRequestSeq;
    _exploreSection = section;
    if (!_explorePages.containsKey(section)) {
      final diskCached = readCachedBrowseSection?.call(section.browseKey);
      if (diskCached != null && !diskCached.isEmpty) {
        _explorePages[section] = diskCached;
        _indexPage(diskCached);
      }
    }
    final hasCached = !(_explorePages[section]?.isEmpty ?? true);
    _exploreLoading = !hasCached;
    _exploreError = null;
    _safeNotify();
    try {
      final page = await _bridge.browse(section.browseKey);
      if (_isInactive || seq != _exploreRequestSeq) {
        return;
      }
      if (!page.isEmpty || !hasCached) {
        _explorePages[section] = page;
        if (section == ExploreSection.podcasts) {
          _moodPages[HomeMood.podcasts] = page;
        }
        _indexPage(page);
        onBrowseSectionLoaded?.call(section.browseKey, page);
      }
    } catch (error) {
      if (!_isInactive && seq == _exploreRequestSeq && !hasCached) {
        _exploreError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
    } finally {
      if (!_isInactive && seq == _exploreRequestSeq) {
        _exploreLoading = false;
        _safeNotify();
      }
    }
  }

  /// Updates live search input and schedules debounced autocomplete suggestions.
  void updateSearchQuery(String query) {
    if (_isInactive) {
      return;
    }
    _searchQuery = query;
    _suggestTimer?.cancel();
    _suggestTimer = null;
    final trimmed = query.trim();
    if (trimmed.isEmpty) {
      _searchSuggestions = const <String>[];
      _safeNotify();
      return;
    }
    _safeNotify();
    _suggestTimer = Timer(_searchDebounce, () {
      if (_isInactive) {
        return;
      }
      unawaited(_fetchSuggestions(trimmed));
    });
  }

  Future<void> _fetchSuggestions(String query) async {
    if (_isInactive || _searchQuery.trim() != query) {
      return;
    }
    try {
      final suggestions = await _bridge.suggest(query);
      if (_isInactive || _searchQuery.trim() != query) {
        return;
      }
      _searchSuggestions = suggestions.take(6).toList(growable: false);
      _safeNotify();
    } catch (_) {
      // Suggestions are best-effort.
    }
  }

  void setSearchFilter(SearchFilter filter) {
    if (_searchFilter == filter) {
      return;
    }
    _searchFilter = filter;
    _safeNotify();
  }

  /// Executes search and personalizes ranking with safe fallback to raw results.
  Future<void> submitSearch(String rawQuery) async {
    if (_isInactive) {
      return;
    }
    final query = sanitizeDisplayText(rawQuery).trim();
    _suggestTimer?.cancel();
    _searchQuery = query;
    if (query.isEmpty) {
      _searchResults = const SearchResults();
      _searchSuggestions = const <String>[];
      _searchError = null;
      _safeNotify();
      return;
    }

    _recentSearches.remove(query);
    _recentSearches.insert(0, query);
    if (_recentSearches.length > 8) {
      _recentSearches.removeRange(8, _recentSearches.length);
    }

    final seq = ++_searchRequestSeq;
    _searchLoading = true;
    _searchError = null;
    _safeNotify();

    try {
      final rawResults = await _bridge.search(query);
      if (_isInactive || seq != _searchRequestSeq) {
        return;
      }
      SearchResults finalResults = rawResults;
      try {
        finalResults = await _bridge.tasteRerankSearch(
          rawResults,
          hourOfDay: DateTime.now().hour,
        );
      } catch (_) {
        finalResults = rawResults;
      }
      if (_isInactive || seq != _searchRequestSeq) {
        return;
      }
      _searchResults = finalResults;
      indexEntries(finalResults.entries);
      if (finalResults.top != null) {
        indexEntries(<TrackItem>[finalResults.top!]);
      }
      onSearchLoaded?.call(finalResults);
    } catch (error) {
      if (!_isInactive && seq == _searchRequestSeq) {
        _searchError = ProtocolConstants.mapErrorToConsumerMessage(
          error,
          _stringsProvider(),
        );
      }
    } finally {
      if (!_isInactive && seq == _searchRequestSeq) {
        _searchLoading = false;
        _safeNotify();
      }
    }
  }

  void clearSessionData() {
    _homeRequestSeq++;
    _exploreRequestSeq++;
    _searchRequestSeq++;
    _collectionRequestSeq++;
    _artistRequestSeq++;
    _prefetchEpoch++;
    _suggestTimer?.cancel();
    _suggestTimer = null;
    _homeMood = HomeMood.forYou;
    _homePage = const CatalogPage();
    _forYouNow = const <TrackItem>[];
    _homeLoading = false;
    _homeError = null;
    _moodPages.clear();
    _moodLoading.clear();
    _moodRequestSeq.clear();
    _explorePages.clear();
    _exploreLoading = false;
    _exploreError = null;
    _searchResults = const SearchResults();
    _searchSuggestions = const <String>[];
    _searchLoading = false;
    _searchError = null;
    _activeCollection = null;
    _activeArtist = null;
    _collectionIndex.clear();
    _collectionPageCache.clear();
    _artistPageCache.clear();
    _safeNotify();
  }

  String _firstNonEmpty(List<String?> values) {
    for (final raw in values) {
      final clean = sanitizeDisplayText(raw ?? '').trim();
      if (clean.isNotEmpty) {
        return clean;
      }
    }
    return '';
  }

  String? _firstNonEmptyNullable(List<String?> values) {
    for (final raw in values) {
      final clean = raw?.trim() ?? '';
      if (clean.isNotEmpty) {
        return clean;
      }
    }
    return null;
  }

  @override
  void dispose() {
    _disposed = true;
    cancelPendingTimers(lockShutdown: true);
    super.dispose();
  }
}
