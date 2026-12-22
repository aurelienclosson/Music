import '../models/catalog.dart';
import '../state/auth_controller.dart';
import '../state/catalog_controller.dart';
import '../state/library_controller.dart';
import '../state/settings_controller.dart';
import '../widgets/seaow_artwork.dart';
import 'cover_disk_cache.dart';
import 'startup_cache.dart';

/// Wires [StartupCacheStore] and [SeaowCoverDiskCache] into [CatalogController],
/// [AuthController], and [LibraryController] for 0ms SWR hydration across cold
/// launches, moods, Explore sections, and Playlist/Album/Artist details.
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
  };

  catalog.onPrefetchCoverUrls = (Iterable<String?> rawUrls) {
    final upgraded = rawUrls
        .where((u) => u != null && u.trim().isNotEmpty)
        .map((u) => SeaowArtwork.upgradeCoverUrlHiRes(u!, targetPx: 544));
    SeaowCoverDiskCache.prefetchUrls(upgraded, maxCount: 28, concurrency: 3);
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
  };
}

/// Synchronously hydrates Auth, Home, Explore, HomeMoods, and Library from
/// [cache] before the native bridge opens so frame 1 is already populated.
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
  }
}
