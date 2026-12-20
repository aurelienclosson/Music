package com.seaow.music.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.bridge.FfiItemKind
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.ArtistDetailUiState
import com.seaow.music.ui.components.SeaowCatalogCoverTile
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.rememberAdaptiveNowPlayingPalette
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * 22h "Le Sanctuaire Sonore" Immersive Full-Bleed Artist Detail screen
 * (1:1 `MobileArtistView.svelte` + Espresso/Crema M3 tokens).
 *
 * - Edge-to-edge full-width `1:1` square `1080p` HD artist artwork (`top = 0.dp`, `cornerRadiusDp = 0`)
 *   with top WCAG veil behind floating `[ ‹ ]` & `[ ··· ]` pills (`statusBarsPadding()`), and
 *   smooth multi-stop bottom gradient dissolve into a subtle cover-tinted radial aura.
 * - Centered `26.sp` Bold artist name, stats subtitle, and optical triptych:
 *   `[ 🔀 (46.dp circle) ]   [ ▶ Écouter (50.dp CircleShape pill) ]   [ + / ✓ (46.dp circle) ]`.
 * - Clean borderless [SeaowTrackRow] popular tracks + borderless `156.dp` [SeaowCatalogCoverTile]
 *   discography carousels.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArtistDetailScreen(
    state: ArtistDetailUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    downloadedCollectionIds: Set<String> = emptySet(),
    currentTrackId: String?,
    isPlaying: Boolean,
    onBack: () -> Unit,
    onToggleSubscribe: () -> Unit,
    onPlayTracks: (List<FfiTrack>, Int, Boolean) -> Unit,
    onPlayCollectionById: ((String, String, Boolean) -> Unit)? = null,
    onOpenCollection: (String, String, String, String, String?) -> Unit,
    onOpenArtist: (String, String, String?) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 164
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val header = state.page.header
    val artistName = header?.title?.ifBlank { state.destination.name } ?: state.destination.name
    val coverUrl = header?.cover ?: state.destination.coverUrl
    val subscribed = header?.subscribed == true
    val hue = stableHueForId(state.destination.artistId)

    var showAllTracks by remember(state.destination.artistId) { mutableStateOf(false) }
    var blurbExpanded by remember(state.destination.artistId) { mutableStateOf(false) }
    var actionsSheetOpen by remember { mutableStateOf(false) }

    val topTracks = state.page.tracks
    val topTrackRows = remember(topTracks, likedIds, playlistTrackIds, offlineTrackIds) {
        topTracks.map { it.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds) }
    }
    val visibleTopTrackRows = remember(topTrackRows, showAllTracks) {
        if (showAllTracks) topTrackRows else topTrackRows.take(5)
    }

    val aura = rememberAdaptiveNowPlayingPalette(
        coverUrl = coverUrl,
        fallbackHue = hue,
        isDarkTheme = palette.isDark
    )

    val pillBg = when {
        palette.isDark && aura.isLightTop -> Color(0xBD161210)
        palette.isDark -> Color(0x8F1D1815)
        !aura.isLightTop -> Color(0xE0FFF8F4)
        else -> Color(0xCCFFF8F4)
    }
    val pillBorder = if (palette.isDark) Color.White.copy(alpha = 0.18f) else Color(0x26211A16)

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
    ) {
        Canvas(modifier = Modifier.fillMaxSize()) {
            val w = size.width
            drawRect(
                brush = Brush.radialGradient(
                    colors = listOf(aura.topLeftGlow, aura.bottomGlow.copy(alpha = 0.22f), Color.Transparent),
                    center = Offset(w * 0.50f, w * 0.88f),
                    radius = (w * 1.25f).coerceAtLeast(1f)
                )
            )
        }

        LazyColumn(
            modifier = Modifier
                .fillMaxSize()
                .navigationBarsPadding(),
            contentPadding = PaddingValues(bottom = bottomContentPaddingDp.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            item(key = "artistHero") {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    DetailFullBleedSquareArtwork(
                        coverUrl = coverUrl,
                        hue = hue,
                        title = artistName,
                        aura = aura,
                        isDark = palette.isDark
                    )

                    // Centered Artist Name, Stats & Optical Triptych
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .offset(y = (-18).dp)
                            .padding(horizontal = 20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text(
                            text = artistName,
                            fontFamily = SeaowInterFontFamily,
                            fontSize = 26.sp,
                            lineHeight = 32.sp,
                            fontWeight = FontWeight.Bold,
                            letterSpacing = (-0.025).em,
                            color = colorScheme.onSurface,
                            textAlign = TextAlign.Center,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )

                        Text(
                            text = header?.stats?.takeIf { it.isNotBlank() } ?: "Artiste",
                            style = MaterialTheme.typography.bodyMedium,
                            color = colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center
                        )

                        Spacer(modifier = Modifier.height(6.dp))

                        // Optical Triptych: [ 🔀 (46.dp circle) ]  [ ▶ Écouter (50.dp CircleShape pill) ]  [ + / ✓ (46.dp circle) ]
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            DetailTriptychCircleButton(
                                enabled = topTracks.isNotEmpty(),
                                onClick = { onPlayTracks(topTracks, 0, true) }
                            ) {
                                SeaowIcons.Shuffle(size = 19.dp, tint = colorScheme.onSurface)
                            }

                            Button(
                                enabled = topTracks.isNotEmpty(),
                                onClick = { onPlayTracks(topTracks, 0, false) },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = colorScheme.primary,
                                    contentColor = colorScheme.onPrimary
                                ),
                                contentPadding = PaddingValues(horizontal = 24.dp, vertical = 12.dp),
                                modifier = Modifier
                                    .widthIn(min = 152.dp)
                                    .height(50.dp)
                            ) {
                                SeaowIcons.PlayPause(
                                    playing = false,
                                    size = 17.dp,
                                    tint = colorScheme.onPrimary
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                                Text(
                                    text = "Écouter",
                                    fontFamily = SeaowInterFontFamily,
                                    fontSize = 15.sp,
                                    fontWeight = FontWeight.Bold
                                )
                            }

                            DetailTriptychCircleButton(
                                enabled = !state.togglingSubscribe,
                                onClick = onToggleSubscribe
                            ) {
                                if (subscribed) {
                                    SeaowIcons.Check(
                                        size = 20.dp,
                                        tint = palette.accentSuccess.toComposeColor()
                                    )
                                } else {
                                    SeaowIcons.Plus(size = 20.dp, tint = colorScheme.onSurface)
                                }
                            }
                        }

                        val bioText = header?.description?.trim().orEmpty()
                        if (bioText.isNotEmpty()) {
                            Text(
                                text = bioText,
                                fontFamily = SeaowInterFontFamily,
                                fontSize = 12.sp,
                                lineHeight = 18.sp,
                                color = colorScheme.onSurfaceVariant,
                                textAlign = TextAlign.Center,
                                maxLines = if (blurbExpanded) 24 else 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier
                                    .padding(top = 6.dp, start = 8.dp, end = 8.dp)
                                    .clickable { blurbExpanded = !blurbExpanded }
                            )
                        }
                    }
                }
            }

            if (state.loading) {
                item(key = "artistLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = colorScheme.primary)
                    }
                }
            } else {
                if (visibleTopTrackRows.isNotEmpty()) {
                    item(key = "artistTopTracksTitle") {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 16.dp, end = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Text(
                                text = "Titres populaires",
                                style = MaterialTheme.typography.titleMedium,
                                color = colorScheme.onSurface
                            )
                            if (topTrackRows.size > 5) {
                                TextButton(onClick = { showAllTracks = !showAllTracks }) {
                                    Text(
                                        text = if (showAllTracks) "Réduire" else "Tout voir",
                                        style = MaterialTheme.typography.labelLarge,
                                        color = colorScheme.primary
                                    )
                                }
                            }
                        }
                    }

                    itemsIndexed(
                        items = visibleTopTrackRows,
                        key = { idx, tr -> "art_tr_${idx}_${tr.id}" }
                    ) { index, row ->
                        SeaowTrackRow(
                            track = row,
                            isCurrentTrack = row.id == currentTrackId,
                            isPlaying = isPlaying,
                            onPlayTrack = { onPlayTracks(topTracks, index, false) },
                            onToggleLike = onToggleLike,
                            onAddToPlaylist = onAddToPlaylist,
                            onOpenOverflow = onOpenTrackOverflow,
                            modifier = Modifier.padding(horizontal = 10.dp)
                        )
                    }
                }

                state.page.shelves.forEachIndexed { shelfIdx, shelf ->
                    if (shelf.items.isNotEmpty()) {
                        item(key = "art_shelf_title_$shelfIdx") {
                            Text(
                                text = shelf.title.ifBlank { "Discographie" },
                                style = MaterialTheme.typography.titleMedium,
                                color = colorScheme.onSurface,
                                modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp)
                            )
                        }
                        item(key = "art_shelf_row_$shelfIdx") {
                            LazyRow(
                                contentPadding = PaddingValues(horizontal = 16.dp),
                                horizontalArrangement = Arrangement.spacedBy(14.dp)
                            ) {
                                items(items = shelf.items, key = { "disc_${shelfIdx}_${it.id}" }) { item ->
                                    val isArtistTile = item.kind == FfiItemKind.ARTIST || item.kind == FfiItemKind.PROFILE
                                    val kindStr = when (item.kind) {
                                        FfiItemKind.ALBUM -> "album"
                                        FfiItemKind.PODCAST -> "podcast"
                                        else -> "playlist"
                                    }
                                    SeaowCatalogCoverTile(
                                        title = item.title,
                                        subtitle = item.subtitle.ifBlank { item.artist },
                                        coverUrl = item.cover,
                                        hue = stableHueForId(item.id),
                                        isArtist = isArtistTile,
                                        isDownloaded = item.id in downloadedCollectionIds || item.id in offlineTrackIds,
                                        tileSizeDp = 156,
                                        onClick = {
                                            when (item.kind) {
                                                FfiItemKind.ARTIST, FfiItemKind.PROFILE ->
                                                    onOpenArtist(item.id, item.title, item.cover)
                                                FfiItemKind.TRACK, FfiItemKind.EPISODE ->
                                                    onPlayTracks(shelf.items, shelf.items.indexOf(item).coerceAtLeast(0), false)
                                                else ->
                                                    onOpenCollection(kindStr, item.id, item.title, item.subtitle, item.cover)
                                            }
                                        },
                                        onQuickPlay = if (isArtistTile) null else {
                                            {
                                                when (item.kind) {
                                                    FfiItemKind.TRACK, FfiItemKind.EPISODE ->
                                                        onPlayTracks(shelf.items, shelf.items.indexOf(item).coerceAtLeast(0), false)
                                                    else ->
                                                        onPlayCollectionById?.invoke(kindStr, item.id, false)
                                                            ?: onOpenCollection(kindStr, item.id, item.title, item.subtitle, item.cover)
                                                }
                                            }
                                        }
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }

        // Floating Translucent Overlay Topbar ([ ‹ ] left, [ ··· ] right) with statusBarsPadding()
        Row(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .statusBarsPadding()
                .padding(horizontal = 12.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            DetailFloatingOverlayCircle(
                onClick = onBack,
                backgroundColor = pillBg,
                borderColor = pillBorder
            ) {
                SeaowIcons.ChevronLeft(size = 20.dp, tint = colorScheme.onSurface)
            }

            DetailFloatingOverlayCircle(
                onClick = { actionsSheetOpen = true },
                backgroundColor = pillBg,
                borderColor = pillBorder
            ) {
                SeaowIcons.MoreHorizontal(size = 20.dp, tint = colorScheme.onSurface)
            }
        }
    }

    if (actionsSheetOpen) {
        ModalBottomSheet(
            onDismissRequest = { actionsSheetOpen = false },
            sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
            shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
            containerColor = colorScheme.surfaceContainerHigh,
            scrimColor = palette.modalScrim.toComposeColor()
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 24.dp)
                    .navigationBarsPadding(),
                verticalArrangement = Arrangement.spacedBy(8.dp)
            ) {
                Text(
                    text = artistName,
                    style = MaterialTheme.typography.titleMedium,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(bottom = 4.dp)
                )

                if (topTracks.isNotEmpty()) {
                    CollectionSheetActionItem(label = "Tout écouter") {
                        actionsSheetOpen = false
                        onPlayTracks(topTracks, 0, false)
                    }
                    CollectionSheetActionItem(label = "Lecture aléatoire intelligente") {
                        actionsSheetOpen = false
                        onPlayTracks(topTracks, 0, true)
                    }
                }

                CollectionSheetActionItem(
                    label = if (subscribed) "Ne plus suivre cet artiste" else "S'abonner à cet artiste"
                ) {
                    actionsSheetOpen = false
                    onToggleSubscribe()
                }
            }
        }
    }
}
