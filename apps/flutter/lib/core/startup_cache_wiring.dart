import '../models/catalog.dart';
import '../models/track.dart';
import '../state/auth_controller.dart';
import '../state/catalog_controller.dart';
import '../state/library_controller.dart';
import '../state/settings_controller.dart';
import '../widgets/seaow_artwork.dart';
import 'cover_disk_cache.dart';
import 'startup_cache.dart';

void _prefetchCoverUrls(
  Iterable<String?> rawUrls, {
  required int targetPx,
  int maxCount = 24,
  CoverFetchPriority priority = CoverFetchPriority.low,
  bool warmImageCache = false,
  int? decodeWidth,
}) {
  if (!SeaowCoverDiskCache.isConfigured) {
    return;
  }
  final upgraded = rawUrls
      .where((u) => u != null && u.trim().isNotEmpty)
      .map((u) => SeaowArtwork.upgradeCoverUrlHiRes(u!, targetPx: targetPx));
  SeaowCoverDiskCache.prefetchUrls(
    upgraded,
    maxCount: maxCount,
    concurrency: 3,
    priority: priority,
    warmImageCache: warmImageCache,
    decodeWidth: decodeWidth,
  );
}

void _prefetchCatalogPageCovers(
  CatalogPage page, {
  List<TrackItem> extraTracks = const <TrackItem>[],
  bool includeHeaderHiRes = false,
  bool warmTopCards = false,
}) {
  if (!SeaowCoverDiskCache.isConfigured) {
    return;
  }
  if (includeHeaderHiRes) {
    final headerCover = page.header?.cover?.trim() ?? '';
    if (headerCover.isNotEmpty) {
      _prefetchCoverUrls(
        <String>[headerCover],
        targetPx: SeaowArtwork.heroBucketPx,
        maxCount: 1,
        priority: CoverFetchPriority.normal,
      );
    }
  }
  final shelfCovers = <String?>[
    for (final shelf in page.shelves.take(4))
      ...shelf.entries.take(8).map((TrackItem e) => e.cover),
  ];
  if (shelfCovers.isNotEmpty) {
    if (warmTopCards) {
      _prefetchCoverUrls(
        shelfCovers.take(8),
        targetPx: SeaowArtwork.cardBucketPx,
        maxCount: 8,
        warmImageCache: true,
        decodeWidth: SeaowArtwork.cardBucketPx,
      );
    }
    _prefetchCoverUrls(
      shelfCovers,
      targetPx: SeaowArtwork.cardBucketPx,
      maxCount: 28,
    );
  }
  final trackCovers = <String?>[
    ...extraTracks.take(12).map((TrackItem t) => t.cover),
    ...page.tracks.take(20).map((TrackItem t) => t.cover),
  ];
  if (trackCovers.isNotEmpty) {
    _prefetchCoverUrls(
      trackCovers,
      targetPx: SeaowArtwork.thumbBucketPx,
      maxCount: 24,
    );
  }
}

/// Wires [StartupCacheStore] and [SeaowCoverDiskCache] into [CatalogController],
/// [AuthController], and [LibraryController] for 0ms SWR hydration across cold
/// launches, moods, Explore sections, Search, Library, and Detail pages.
void bindStartupCacheToControllers({
  required StartupCacheStore? Function() cacheProvider,
  required AuthController auth,
  required CatalogController catalog,
  required LibraryController library,
  required SettingsController settings,
}) {
  String? activeAccountKey() {
    if (!auth.signedIn) {
      return null;
    }
    return StartupCacheStore.accountKeyFor(auth.snapshot);
  }

  auth.onAuthSnapshotResolved = (snap) {
    cacheProvider()?.writeAuthSync(snap);
    final avatar = snap.avatarUrl?.trim() ?? '';
    if (avatar.isNotEmpty) {
      _prefetchCoverUrls(
        <String>[avatar],
        targetPx: 256,
        maxCount: 1,
        priority: CoverFetchPriority.normal,
        warmImageCache: true,
        decodeWidth: 192,
      );
    }
  };

  catalog.onHomeLoaded = (page, forYou) {
    final key = activeAccountKey();
    if (key != null) {
      cacheProvider()?.writeHomeSync(
        accountKey: key,
        lang: settings.locale.code,
        homePage: page,
        forYouNow: forYou,
      );
    }
    _prefetchCatalogPageCovers(page, extraTracks: forYou, warmTopCards: true);
  };

  catalog.readCachedBrowseSection = (String section) {
    final key = activeAccountKey();
    if (key == null) return null;
    return cacheProvider()?.readBrowseSectionSync(
      accountKey: key,
      lang: settings.locale.code,
      section: section,
    );
  };

  catalog.onBrowseSectionLoaded = (String section, CatalogPage page) {
    final key = activeAccountKey();
    if (key != null) {
      cacheProvider()?.writeBrowseSectionSync(
        accountKey: key,
        lang: settings.locale.code,
        section: section,
        page: page,
      );
    }
    _prefetchCatalogPageCovers(page);
  };

  catalog.readCachedPageDetail = (String kind, String id) {
    final key = activeAccountKey();
    if (key == null) return null;
    return cacheProvider()?.readPageDetailSync(
      accountKey: key,
      kind: kind,
      id: id,
    );
  };

  catalog.onPageDetailLoaded = (String kind, String id, CatalogPage page) {
    final key = activeAccountKey();
    if (key != null) {
      cacheProvider()?.writePageDetailSync(
        accountKey: key,
        kind: kind,
        id: id,
        page: page,
      );
    }
    _prefetchCatalogPageCovers(page, includeHeaderHiRes: true);
  };

  catalog.onSearchLoaded = (SearchResults results) {
    if (!SeaowCoverDiskCache.isConfigured) {
      return;
    }
    final cardCovers = <String?>[
      results.top?.cover,
      for (final item in results.entries.take(14))
        if (!item.isPlayable) item.cover,
    ];
    final trackCovers = <String?>[
      for (final item in results.entries.take(14))
        if (item.isPlayable) item.cover,
    ];
    if (cardCovers.isNotEmpty) {
      _prefetchCoverUrls(
        cardCovers,
        targetPx: SeaowArtwork.cardBucketPx,
        maxCount: 12,
      );
    }
    if (trackCovers.isNotEmpty) {
      _prefetchCoverUrls(
        trackCovers,
        targetPx: SeaowArtwork.thumbBucketPx,
        maxCount: 14,
      );
    }
  };

  catalog.onPrefetchCoverUrls = (Iterable<String?> rawUrls) {
    _prefetchCoverUrls(
      rawUrls,
      targetPx: SeaowArtwork.cardBucketPx,
      maxCount: 28,
    );
  };

  library.onLibraryRefreshed = (entries, liked) {
    final key = activeAccountKey();
    if (key != null) {
      cacheProvider()?.writeLibrarySync(
        accountKey: key,
        entries: entries,
        likedTracks: liked,
      );
    }
    _prefetchCoverUrls(
      entries.take(16).map((TrackItem e) => e.cover),
      targetPx: SeaowArtwork.cardBucketPx,
      maxCount: 16,
      warmImageCache: true,
      decodeWidth: SeaowArtwork.cardBucketPx,
    );
    _prefetchCoverUrls(
      liked.take(18).map((TrackItem t) => t.cover),
      targetPx: SeaowArtwork.thumbBucketPx,
      maxCount: 18,
    );
  };
}

/// Synchronously hydrates Auth, Home, Explore, HomeMoods, and Library from
/// [cache] before the native bridge opens so frame 1 is already populated,
/// and warms locally cached covers into RAM/GPU [ImageCache].
void hydrateStartupCacheSync({
  required StartupCacheStore cache,
  required AuthController auth,
  required CatalogController catalog,
  required LibraryController library,
  required SettingsController settings,
}) {
  final cachedAuth = cache.readAuthSync();
  if (cachedAuth == null) {
    return;
  }
  final key = StartupCacheStore.accountKeyFor(cachedAuth);
  final lang = settings.locale.code;
  auth.hydrateCachedSnapshot(cachedAuth);

  final cachedHome = cache.readHomeSync(accountKey: key, lang: lang);
  if (cachedHome != null) {
    catalog.hydrateCachedHome(cachedHome.homePage, cachedHome.forYouNow);
    _prefetchCatalogPageCovers(
      cachedHome.homePage,
      extraTracks: cachedHome.forYouNow,
      warmTopCards: true,
    );
  }
  for (final section in const <String>[
    'explore',
    'new',
    'charts',
    'podcasts',
    'mood_chill',
    'mood_focus',
    'mood_night',
  ]) {
    final page = cache.readBrowseSectionSync(
      accountKey: key,
      lang: lang,
      section: section,
    );
    if (page != null) {
      catalog.hydrateCachedBrowseSection(section, page);
    }
  }
  final cachedLib = cache.readLibrarySync(accountKey: key);
  if (cachedLib != null) {
    library.hydrateCachedLibrary(cachedLib.entries, cachedLib.likedTracks);
    _prefetchCoverUrls(
      cachedLib.entries.take(10).map((TrackItem e) => e.cover),
      targetPx: SeaowArtwork.cardBucketPx,
      maxCount: 10,
      warmImageCache: true,
      decodeWidth: SeaowArtwork.cardBucketPx,
    );
  }
  final avatar = cachedAuth.avatarUrl?.trim() ?? '';
  if (avatar.isNotEmpty) {
    _prefetchCoverUrls(
      <String>[avatar],
      targetPx: 256,
      maxCount: 1,
      warmImageCache: true,
      decodeWidth: 192,
    );
  }
}

/// Prefetches the active track's full-bleed HD cover (`1200px`) plus adjacent
/// queue tracks (`next 3` and `prev 1`) so expanding Now Playing or swiping
/// between tracks renders artwork at 0 ms with zero blank placeholder flash.
void prefetchQueueCoversForPlayer({
  required TrackItem current,
  required List<TrackItem> queue,
  required int currentIndex,
}) {
  if (!SeaowCoverDiskCache.isConfigured) {
    return;
  }
  final activeCover = current.cover?.trim() ?? '';
  if (activeCover.isNotEmpty) {
    _prefetchCoverUrls(
      <String>[activeCover],
      targetPx: SeaowArtwork.heroBucketPx,
      maxCount: 1,
      priority: CoverFetchPriority.normal,
      warmImageCache: true,
      decodeWidth: 1080,
    );
  }
  if (queue.isEmpty) {
    return;
  }
  final adjacent = <String?>[];
  final safeIdx = currentIndex.clamp(0, queue.length - 1);
  for (var offset = 1; offset <= 3; offset++) {
    final nextIdx = safeIdx + offset;
    if (nextIdx < queue.length) {
      adjacent.add(queue[nextIdx].cover);
    }
  }
  if (safeIdx > 0) {
    adjacent.add(queue[safeIdx - 1].cover);
  }
  if (adjacent.isEmpty) {
    return;
  }
  _prefetchCoverUrls(
    adjacent,
    targetPx: SeaowArtwork.cardBucketPx,
    maxCount: 4,
    warmImageCache: true,
    decodeWidth: SeaowArtwork.cardBucketPx,
  );
  _prefetchCoverUrls(
    adjacent.take(2),
    targetPx: SeaowArtwork.heroBucketPx,
    maxCount: 2,
  );
}
