package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.ui.HomeUiState
import com.seaow.music.ui.components.SeaowCatalogCoverTile
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * 22h "Le Sanctuaire Sonore" Mobile Home screen (`Accueil`, 1:1 `MobileHomeView.svelte` + Espresso M3).
 *
 * Delegates top bar, mood pills, and full-bleed `276.dp` Hero Spotlight pager to [HomeHeroSpotlight.kt],
 * and renders borderless `156.dp` [SeaowCatalogCoverTile] carousels (`Écoutés récemment` & YTM shelves)
 * plus `Pour toi maintenant` (`TasteEngine`) & `Titres aimés` borderless [SeaowTrackRow] lists.
 */
@Composable
fun HomeScreen(
    accountInitial: String,
    accountAvatarUrl: String?,
    homeState: HomeUiState,
    likedTracks: List<FfiTrack>,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    downloadedCollectionIds: Set<String>,
    currentTrackId: String?,
    isPlaying: Boolean,
    onSelectMood: (String) -> Unit,
    onRefresh: () -> Unit,
    onOpenSearch: () -> Unit,
    onOpenSettings: () -> Unit,
    onPlayTracks: (List<FfiTrack>, Int, Boolean) -> Unit,
    onPlayCollectionById: (String, String, Boolean) -> Unit,
    onOpenCollection: (String, String, String, String, String?) -> Unit,
    onOpenArtist: (String, String, String?) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 164
) {
    val colorScheme = MaterialTheme.colorScheme
    val visibleShelves = remember(homeState.shelves, homeState.selectedMood) {
        if (homeState.selectedMood == "Pour vous") {
            homeState.shelves
        } else {
            val needle = homeState.selectedMood.lowercase()
            val matched = homeState.shelves.filter { shelf ->
                shelf.title.lowercase().contains(needle) ||
                    shelf.items.any { item ->
                        (needle == "podcasts" && (item.kind == FfiItemKind.PODCAST || item.kind == FfiItemKind.EPISODE)) ||
                            item.title.lowercase().contains(needle) ||
                            item.subtitle.lowercase().contains(needle)
                    }
            }
            matched.ifEmpty { homeState.shelves }
        }
    }

    val allCatalogTiles = remember(visibleShelves) {
        visibleShelves.flatMap { it.items }
            .filter {
                it.kind == FfiItemKind.ALBUM ||
                    it.kind == FfiItemKind.PLAYLIST ||
                    it.kind == FfiItemKind.PODCAST ||
                    it.kind == FfiItemKind.ARTIST
            }
            .distinctBy { "${it.kind}_${it.id}" }
    }

    val heroSlides = remember(homeState.forYouNow, allCatalogTiles, visibleShelves) {
        val slides = ArrayList<HomeHeroSlide>(4)
        val featuredCollections = allCatalogTiles.filter {
            it.kind == FfiItemKind.ALBUM || it.kind == FfiItemKind.PLAYLIST || it.kind == FfiItemKind.PODCAST
        }
        featuredCollections.take(3).forEach { col ->
            slides.add(
                HomeHeroSlide(
                    key = "hero_${col.kind}_${col.id}",
                    eyebrow = "POUR VOUS CE SOIR",
                    title = col.title,
                    subtitle = col.subtitle.ifBlank { col.artist.ifBlank { "Sélection à la une" } },
                    coverUrl = col.cover,
                    hue = stableHueForId(col.id),
                    item = col,
                    trackPool = emptyList()
                )
            )
        }
        if (homeState.forYouNow.isNotEmpty() && slides.size < 4) {
            val needed = 4 - slides.size
            homeState.forYouNow.take(needed).forEach { tr ->
                if (slides.none { it.item.id == tr.id }) {
                    slides.add(
                        HomeHeroSlide(
                            key = "hero_fyn_${tr.id}",
                            eyebrow = "POUR TOI MAINTENANT",
                            title = tr.title,
                            subtitle = tr.artist.ifBlank { tr.subtitle },
                            coverUrl = tr.cover,
                            hue = stableHueForId(tr.id),
                            item = tr,
                            trackPool = homeState.forYouNow
                        )
                    )
                }
            }
        }
        if (slides.isEmpty()) {
            val fallbackTracks = visibleShelves.flatMap { it.items }
                .filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
                .distinctBy { it.id }
            fallbackTracks.take(4).forEach { tr ->
                slides.add(
                    HomeHeroSlide(
                        key = "hero_tr_${tr.id}",
                        eyebrow = "POUR VOUS CE SOIR",
                        title = tr.title,
                        subtitle = tr.artist.ifBlank { tr.subtitle },
                        coverUrl = tr.cover,
                        hue = stableHueForId(tr.id),
                        item = tr,
                        trackPool = fallbackTracks
                    )
                )
            }
        }
        slides.take(4)
    }

    val recentCarouselTiles = remember(allCatalogTiles, heroSlides) {
        val heroKeys = heroSlides.mapTo(HashSet()) { "${it.item.kind}_${it.item.id}" }
        val rest = allCatalogTiles.filter { "${it.kind}_${it.id}" !in heroKeys }
        (if (rest.size >= 3) rest else allCatalogTiles).take(12)
    }

    val secondaryShelves = remember(visibleShelves, recentCarouselTiles) {
        if (recentCarouselTiles.isNotEmpty() && visibleShelves.size > 1) {
            visibleShelves.drop(1)
        } else {
            visibleShelves
        }
    }

    fun openCatalogItem(item: FfiTrack, shelfItems: List<FfiTrack>) {
        when (item.kind) {
            FfiItemKind.TRACK, FfiItemKind.EPISODE -> {
                val tracks = shelfItems.filter {
                    it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE
                }.ifEmpty { listOf(item) }
                val start = tracks.indexOfFirst { it.id == item.id }.coerceAtLeast(0)
                onPlayTracks(tracks, start, false)
            }
            FfiItemKind.ARTIST, FfiItemKind.PROFILE ->
                onOpenArtist(item.id, item.title, item.cover)
            else -> {
                val kindStr = collectionKindString(item.kind)
                onOpenCollection(kindStr, item.id, item.title, item.subtitle.ifBlank { item.artist }, item.cover)
            }
        }
    }

    fun quickPlayCatalogItem(item: FfiTrack, shelfItems: List<FfiTrack>, smartShuffle: Boolean = false) {
        when (item.kind) {
            FfiItemKind.TRACK, FfiItemKind.EPISODE -> {
                val tracks = shelfItems.filter {
                    it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE
                }.ifEmpty { listOf(item) }
                val start = tracks.indexOfFirst { it.id == item.id }.coerceAtLeast(0)
                onPlayTracks(tracks, start, smartShuffle)
            }
            FfiItemKind.ARTIST, FfiItemKind.PROFILE ->
                onOpenArtist(item.id, item.title, item.cover)
            else ->
                onPlayCollectionById(collectionKindString(item.kind), item.id, smartShuffle)
        }
    }

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
        verticalArrangement = Arrangement.spacedBy(22.dp)
    ) {
        item(key = "topBar") {
            HomeSymmetricalTopBar(
                accountInitial = accountInitial,
                accountAvatarUrl = accountAvatarUrl,
                onOpenSearch = onOpenSearch,
                onOpenSettings = onOpenSettings
            )
        }

        item(key = "moodTabs") {
            HomeLightweightMoodTabs(
                selectedMood = homeState.selectedMood,
                onSelectMood = onSelectMood
            )
        }

        if (heroSlides.isNotEmpty()) {
            item(key = "heroSpotlight") {
                HomeFullBleedHeroPager(
                    slides = heroSlides,
                    onOpenSlide = { slide -> openCatalogItem(slide.item, slide.trackPool) },
                    onPlaySlide = { slide, smart -> quickPlayCatalogItem(slide.item, slide.trackPool, smart) },
                    modifier = Modifier.padding(horizontal = 16.dp)
                )
            }
        }

        if (recentCarouselTiles.isNotEmpty()) {
            item(key = "recentlyPlayedCarousel") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        Text(
                            text = "Écoutés récemment",
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface
                        )
                        SeaowIcons.ChevronRight(size = 16.dp, tint = colorScheme.onSurfaceVariant)
                    }

                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(14.dp)
                    ) {
                        itemsIndexed(
                            items = recentCarouselTiles,
                            key = { idx, item -> "recent_${idx}_${item.kind}_${item.id}" }
                        ) { _, item ->
                            val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
                            SeaowCatalogCoverTile(
                                title = item.title,
                                subtitle = item.subtitle.ifBlank { item.artist },
                                coverUrl = item.cover,
                                hue = stableHueForId(item.id),
                                isArtist = isArtist,
                                isDownloaded = item.id in downloadedCollectionIds || item.id in offlineTrackIds,
                                tileSizeDp = 156,
                                onClick = { openCatalogItem(item, recentCarouselTiles) },
                                onQuickPlay = if (isArtist) null else {
                                    { quickPlayCatalogItem(item, recentCarouselTiles, false) }
                                }
                            )
                        }
                    }
                }
            }
        }

        if (homeState.forYouNow.isNotEmpty()) {
            item(key = "forYouNowSection") {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 16.dp, end = 10.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "Pour toi maintenant",
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface
                        )
                        TextButton(onClick = { onPlayTracks(homeState.forYouNow, 0, true) }) {
                            Text(
                                text = "Tout écouter",
                                style = MaterialTheme.typography.labelLarge,
                                color = colorScheme.primary
                            )
                        }
                    }

                    homeState.forYouNow.take(6).forEachIndexed { index, track ->
                        val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = { onPlayTracks(homeState.forYouNow, index, false) },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    }
                }
            }
        }

        if (likedTracks.isNotEmpty()) {
            item(key = "likedTracksSection") {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 16.dp, end = 10.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            text = "Titres aimés",
                            style = MaterialTheme.typography.titleMedium,
                            color = colorScheme.onSurface
                        )
                        TextButton(
                            onClick = {
                                onOpenCollection(
                                    "playlist",
                                    "LM",
                                    "Titres aimés",
                                    "${likedTracks.size} titres",
                                    likedTracks.firstOrNull()?.cover
                                )
                            }
                        ) {
                            Text(
                                text = "Tout voir",
                                style = MaterialTheme.typography.labelLarge,
                                color = colorScheme.primary
                            )
                        }
                    }

                    likedTracks.take(8).forEachIndexed { index, track ->
                        val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = { onPlayTracks(likedTracks, index, false) },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    }
                }
            }
        }

        if (homeState.loading && homeState.shelves.isEmpty()) {
            item(key = "homeLoading") {
                Box(modifier = Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = colorScheme.primary)
                }
            }
        } else if (!homeState.error.isNullOrBlank() && homeState.shelves.isEmpty()) {
            item(key = "homeError") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    Text(
                        text = homeState.error,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant
                    )
                    FilledTonalButton(onClick = onRefresh, shape = CircleShape) {
                        Text(text = "Réessayer", style = MaterialTheme.typography.labelLarge)
                    }
                }
            }
        } else {
            secondaryShelves.forEachIndexed { shelfIdx, shelf ->
                if (shelf.items.isEmpty()) return@forEachIndexed
                val trackItems = shelf.items.filter { it.kind == FfiItemKind.TRACK || it.kind == FfiItemKind.EPISODE }
                val isTrackListShelf = trackItems.size >= shelf.items.size * 0.75 && shelf.items.size <= 10

                if (isTrackListShelf) {
                    item(key = "shelf_tracks_$shelfIdx") {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(
                                text = shelf.title.ifBlank { "Découverte" },
                                style = MaterialTheme.typography.titleMedium,
                                color = colorScheme.onSurface,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)
                            )
                            trackItems.take(8).forEachIndexed { index, track ->
                                val row = track.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds)
                                SeaowTrackRow(
                                    track = row,
                                    isCurrentTrack = row.id == currentTrackId,
                                    isPlaying = isPlaying,
                                    onPlayTrack = { onPlayTracks(trackItems, index, false) },
                                    onToggleLike = onToggleLike,
                                    onAddToPlaylist = onAddToPlaylist,
                                    onOpenOverflow = onOpenTrackOverflow,
                                    modifier = Modifier.padding(horizontal = 10.dp)
                                )
                            }
                        }
                    }
                } else {
                    item(key = "shelf_carousel_$shelfIdx") {
                        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text(
                                text = shelf.title.ifBlank { "Découverte" },
                                style = MaterialTheme.typography.titleMedium,
                                color = colorScheme.onSurface,
                                modifier = Modifier.padding(horizontal = 16.dp)
                            )
                            LazyRow(
                                contentPadding = PaddingValues(horizontal = 16.dp),
                                horizontalArrangement = Arrangement.spacedBy(14.dp)
                            ) {
                                itemsIndexed(
                                    items = shelf.items.take(12),
                                    key = { idx, item -> "card_${shelfIdx}_${idx}_${item.id}" }
                                ) { _, item ->
                                    val isArtist = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
                                    SeaowCatalogCoverTile(
                                        title = item.title,
                                        subtitle = item.subtitle.ifBlank { item.artist },
                                        coverUrl = item.cover,
                                        hue = stableHueForId(item.id),
                                        isArtist = isArtist,
                                        isDownloaded = item.id in downloadedCollectionIds || item.id in offlineTrackIds,
                                        tileSizeDp = 156,
                                        onClick = { openCatalogItem(item, shelf.items) },
                                        onQuickPlay = if (isArtist) null else {
                                            { quickPlayCatalogItem(item, shelf.items, false) }
                                        }
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun collectionKindString(kind: FfiItemKind): String = when (kind) {
    FfiItemKind.ALBUM -> "album"
    FfiItemKind.PODCAST -> "podcast"
    else -> "playlist"
}
