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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.bridge.FfiTrack
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.CollectionDetailUiState
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.SeaowTrackRow
import com.seaow.music.ui.components.SeaowTrackRowItem
import com.seaow.music.ui.components.rememberAdaptiveNowPlayingPalette
import com.seaow.music.ui.components.stableHueForId
import com.seaow.music.ui.toTrackRowItem

/**
 * 22h "Le Sanctuaire Sonore" Immersive Full-Bleed Album / Playlist / Podcast Detail screen
 * (1:1 `MobileCollectionView.svelte` + Espresso/Crema M3 tokens).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CollectionDetailScreen(
    state: CollectionDetailUiState,
    likedIds: Set<String>,
    playlistTrackIds: Set<String>,
    offlineTrackIds: Set<String>,
    isCollectionDownloaded: Boolean,
    currentTrackId: String?,
    isPlaying: Boolean,
    onBack: () -> Unit,
    onPlayAll: (List<FfiTrack>, Int, Boolean) -> Unit,
    onToggleSaveLibrary: () -> Unit,
    onToggleDownloadCollection: () -> Unit,
    onLoadMore: () -> Unit,
    onRenamePlaylist: (String) -> Unit,
    onDeletePlaylist: () -> Unit,
    onOpenArtist: (String, String) -> Unit,
    onToggleLike: (SeaowTrackRowItem) -> Unit,
    onAddToPlaylist: (SeaowTrackRowItem) -> Unit,
    onOpenTrackOverflow: (SeaowTrackRowItem) -> Unit,
    modifier: Modifier = Modifier,
    bottomContentPaddingDp: Int = 164
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val header = state.page.header
    val title = header?.title?.ifBlank { state.destination.title } ?: state.destination.title
    val subtitle = header?.subtitle?.ifBlank { state.destination.subtitle } ?: state.destination.subtitle
    val coverUrl = header?.cover ?: state.destination.coverUrl
    val hue = stableHueForId(state.destination.id)
    val isEditableUserPlaylist = state.destination.kind == "playlist" &&
        state.destination.id !in setOf("LM", "SE") &&
        !state.destination.id.startsWith("RD") &&
        !state.destination.id.startsWith("OLAK")

    var actionsSheetOpen by remember { mutableStateOf(false) }
    var renameDialogOpen by remember { mutableStateOf(false) }
    var renameDraft by remember(title) { mutableStateOf(title) }
    var deleteConfirmOpen by remember { mutableStateOf(false) }
    var blurbExpanded by remember(state.destination.id) { mutableStateOf(false) }

    val trackList = state.page.tracks
    val trackRows = remember(trackList, likedIds, playlistTrackIds, offlineTrackIds) {
        trackList.map { it.toTrackRowItem(likedIds, playlistTrackIds, offlineTrackIds) }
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

    val formattedMeta = remember(subtitle, header?.stats, trackList) {
        val totalSecs = trackList.sumOf { it.durationSeconds.toLong() }
        val durationPart = formatCollectionDuration(totalSecs)
        val countPart = if (trackList.isNotEmpty() && header?.stats.isNullOrBlank()) {
            "${trackList.size} ${if (trackList.size == 1) "titre" else "titres"}"
        } else {
            null
        }
        listOfNotNull(
            subtitle.takeIf { it.isNotBlank() },
            header?.stats?.takeIf { it.isNotBlank() },
            countPart,
            durationPart
        ).distinct().joinToString(" · ")
    }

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
            verticalArrangement = Arrangement.spacedBy(4.dp)
        ) {
            item(key = "colHero") {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    DetailFullBleedSquareArtwork(
                        coverUrl = coverUrl,
                        hue = hue,
                        title = title,
                        aura = aura,
                        isDark = palette.isDark
                    )

                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .offset(y = (-18).dp)
                            .padding(horizontal = 20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Text(
                            text = title,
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

                        val artistLabel = header?.artist?.takeIf { it.isNotBlank() }
                        if (artistLabel != null) {
                            Text(
                                text = artistLabel,
                                style = MaterialTheme.typography.titleSmall,
                                color = colorScheme.primary,
                                textAlign = TextAlign.Center,
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .clickable(enabled = !header.artistId.isNullOrBlank()) {
                                        header.artistId?.let { id -> onOpenArtist(id, artistLabel) }
                                    }
                                    .padding(horizontal = 8.dp, vertical = 2.dp)
                            )
                        }

                        if (formattedMeta.isNotBlank()) {
                            Text(
                                text = formattedMeta,
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant,
                                textAlign = TextAlign.Center,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis
                            )
                        }

                        Spacer(modifier = Modifier.height(6.dp))

                        Row(
                            horizontalArrangement = Arrangement.spacedBy(14.dp, Alignment.CenterHorizontally),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            DetailTriptychCircleButton(
                                enabled = trackList.isNotEmpty(),
                                onClick = { onPlayAll(trackList, 0, true) }
                            ) {
                                SeaowIcons.Shuffle(size = 19.dp, tint = colorScheme.onSurface)
                            }

                            Button(
                                enabled = trackList.isNotEmpty(),
                                onClick = { onPlayAll(trackList, 0, false) },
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

                            if (header?.inLibrary != null) {
                                val saved = header.inLibrary == true
                                DetailTriptychCircleButton(
                                    enabled = !state.mutating,
                                    onClick = onToggleSaveLibrary
                                ) {
                                    if (saved) {
                                        SeaowIcons.Check(
                                            size = 20.dp,
                                            tint = palette.accentSuccess.toComposeColor()
                                        )
                                    } else {
                                        SeaowIcons.Plus(size = 20.dp, tint = colorScheme.onSurface)
                                    }
                                }
                            } else {
                                DetailTriptychCircleButton(
                                    enabled = !state.downloading,
                                    onClick = onToggleDownloadCollection
                                ) {
                                    if (state.downloading) {
                                        CircularProgressIndicator(
                                            color = colorScheme.primary,
                                            strokeWidth = 2.dp,
                                            modifier = Modifier.size(18.dp)
                                        )
                                    } else if (isCollectionDownloaded) {
                                        SeaowIcons.DownloadDone(size = 20.dp)
                                    } else {
                                        SeaowIcons.DownloadIdle(size = 20.dp, tint = colorScheme.onSurface)
                                    }
                                }
                            }
                        }

                        val descriptionText = header?.description?.trim().orEmpty()
                        if (descriptionText.isNotEmpty()) {
                            Text(
                                text = descriptionText,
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
                item(key = "colLoading") {
                    Box(modifier = Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) {
                        CircularProgressIndicator(color = colorScheme.primary)
                    }
                }
            } else if (!state.error.isNullOrBlank() && trackRows.isEmpty()) {
                item(key = "colError") {
                    Text(
                        text = state.error,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.error,
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth().padding(24.dp)
                    )
                }
            } else {
                itemsIndexed(items = trackRows, key = { idx, tr -> "col_${idx}_${tr.id}" }) { index, row ->
                    SeaowTrackRow(
                        track = row,
                        isCurrentTrack = row.id == currentTrackId,
                        isPlaying = isPlaying,
                        onPlayTrack = { onPlayAll(trackList, index, false) },
                        onToggleLike = onToggleLike,
                        onAddToPlaylist = onAddToPlaylist,
                        onOpenOverflow = onOpenTrackOverflow,
                        rankNumber = if (state.destination.kind == "album") index + 1 else null,
                        modifier = Modifier.padding(horizontal = 10.dp)
                    )
                }

                if (!state.page.continuation.isNullOrBlank()) {
                    item(key = "colLoadMore") {
                        Box(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 12.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            FilledTonalButton(
                                enabled = !state.loadingMore,
                                onClick = onLoadMore,
                                shape = CircleShape
                            ) {
                                Text(
                                    text = if (state.loadingMore) "Chargement…" else "Charger plus",
                                    style = MaterialTheme.typography.labelLarge
                                )
                            }
                        }
                    }
                }
            }
        }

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

            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                DetailFloatingOverlayCircle(
                    onClick = { if (!state.downloading) onToggleDownloadCollection() },
                    backgroundColor = pillBg,
                    borderColor = pillBorder
                ) {
                    if (state.downloading) {
                        CircularProgressIndicator(
                            color = colorScheme.primary,
                            strokeWidth = 2.dp,
                            modifier = Modifier.size(18.dp)
                        )
                    } else if (isCollectionDownloaded) {
                        SeaowIcons.DownloadDone(size = 20.dp)
                    } else {
                        SeaowIcons.DownloadIdle(size = 20.dp, tint = colorScheme.onSurface)
                    }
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
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(bottom = 4.dp)
                )

                if (trackList.isNotEmpty()) {
                    CollectionSheetActionItem(label = "Tout écouter") {
                        actionsSheetOpen = false
                        onPlayAll(trackList, 0, false)
                    }
                    CollectionSheetActionItem(label = "Lecture aléatoire intelligente") {
                        actionsSheetOpen = false
                        onPlayAll(trackList, 0, true)
                    }
                }

                CollectionSheetActionItem(
                    label = if (isCollectionDownloaded) {
                        "Retirer le téléchargement hors-ligne"
                    } else {
                        "Télécharger hors-ligne (.seao v2)"
                    }
                ) {
                    actionsSheetOpen = false
                    onToggleDownloadCollection()
                }

                if (header?.inLibrary != null) {
                    val saved = header.inLibrary == true
                    CollectionSheetActionItem(
                        label = if (saved) "Retirer de la bibliothèque" else "Enregistrer dans la bibliothèque"
                    ) {
                        actionsSheetOpen = false
                        onToggleSaveLibrary()
                    }
                }

                if (isEditableUserPlaylist) {
                    CollectionSheetActionItem(label = "Renommer la playlist") {
                        actionsSheetOpen = false
                        renameDraft = title
                        renameDialogOpen = true
                    }
                    CollectionSheetActionItem(
                        label = "Supprimer la playlist",
                        textColor = colorScheme.error
                    ) {
                        actionsSheetOpen = false
                        deleteConfirmOpen = true
                    }
                }
            }
        }
    }

    if (renameDialogOpen) {
        AlertDialog(
            onDismissRequest = { renameDialogOpen = false },
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = { Text("Renommer la playlist", color = colorScheme.onSurface) },
            text = {
                OutlinedTextField(
                    value = renameDraft,
                    onValueChange = { renameDraft = it },
                    singleLine = true,
                    shape = MaterialTheme.shapes.medium,
                    colors = OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = colorScheme.surfaceContainerHighest,
                        unfocusedContainerColor = colorScheme.surfaceContainer,
                        focusedBorderColor = colorScheme.primary,
                        unfocusedBorderColor = colorScheme.outlineVariant,
                        cursorColor = colorScheme.primary
                    ),
                    modifier = Modifier.fillMaxWidth()
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        renameDialogOpen = false
                        onRenamePlaylist(renameDraft)
                    },
                    shape = CircleShape
                ) {
                    Text("Enregistrer")
                }
            },
            dismissButton = {
                TextButton(onClick = { renameDialogOpen = false }) {
                    Text("Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }

    if (deleteConfirmOpen) {
        AlertDialog(
            onDismissRequest = { deleteConfirmOpen = false },
            containerColor = colorScheme.surfaceContainerHigh,
            shape = MaterialTheme.shapes.extraLarge,
            title = { Text("Supprimer la playlist ?", color = colorScheme.onSurface) },
            text = {
                Text(
                    text = "« $title » sera supprimée définitivement de votre compte.",
                    color = colorScheme.onSurfaceVariant
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        deleteConfirmOpen = false
                        onDeletePlaylist()
                    },
                    shape = CircleShape,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = colorScheme.error,
                        contentColor = colorScheme.onError
                    )
                ) {
                    Text("Supprimer")
                }
            },
            dismissButton = {
                TextButton(onClick = { deleteConfirmOpen = false }) {
                    Text("Annuler", color = colorScheme.onSurfaceVariant)
                }
            }
        )
    }
}
