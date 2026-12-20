package com.seaow.music.ui.components

import android.net.Uri
import android.view.ViewGroup
import androidx.annotation.OptIn
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.ui.AspectRatioFrameLayout
import androidx.media3.ui.PlayerView
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowExpressiveMotion
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.VideoClipUiState
import kotlin.math.abs

/**
 * Media3 `PlayerView` video clip renderer (muted video synced to the main audio engine so toggling
 * `Titre | Clip` never interrupts audio), plus M3 [ModalBottomSheet] Sleep Timer and Car Mode view.
 */
@OptIn(UnstableApi::class)
@Composable
fun NowPlayingClipStage(
    clipState: VideoClipUiState,
    audioPositionSeconds: Double,
    audioPlaying: Boolean,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val context = LocalContext.current
    val stream = clipState.stream

    Box(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(16f / 9f)
            .clip(MaterialTheme.shapes.extraLarge)
            .background(Color.Black),
        contentAlignment = Alignment.Center
    ) {
        if (clipState.loading) {
            CircularProgressIndicator(color = colorScheme.primary)
        } else if (stream == null) {
            Text(
                text = clipState.error ?: "Clip vidéo indisponible pour ce titre",
                style = MaterialTheme.typography.bodyMedium,
                color = Color.White.copy(alpha = 0.80f),
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(16.dp)
            )
        } else {
            val videoPlayer = remember(stream.videoUrl) {
                val httpFactory = DefaultHttpDataSource.Factory()
                    .setUserAgent(stream.userAgent.ifBlank { "SeaowMusic/2.1 (Android; Media3)" })
                    .setConnectTimeoutMs(8_000)
                    .setReadTimeoutMs(25_000)
                    .setAllowCrossProtocolRedirects(false)
                ExoPlayer.Builder(context)
                    .setMediaSourceFactory(DefaultMediaSourceFactory(context).setDataSourceFactory(httpFactory))
                    .build()
                    .apply {
                        volume = 0f
                        setMediaItem(MediaItem.fromUri(Uri.parse(stream.videoUrl)))
                        prepare()
                        seekTo((audioPositionSeconds * 1000.0).toLong().coerceAtLeast(0L))
                        playWhenReady = audioPlaying
                    }
            }

            LaunchedEffect(audioPlaying) {
                videoPlayer.playWhenReady = audioPlaying
            }

            LaunchedEffect((audioPositionSeconds / 2.0).toInt()) {
                val targetMs = (audioPositionSeconds * 1000.0).toLong().coerceAtLeast(0L)
                if (abs(videoPlayer.currentPosition - targetMs) > 1_200L) {
                    videoPlayer.seekTo(targetMs)
                }
            }

            DisposableEffect(videoPlayer) {
                onDispose { videoPlayer.release() }
            }

            AndroidView(
                factory = { ctx ->
                    PlayerView(ctx).apply {
                        useController = false
                        resizeMode = AspectRatioFrameLayout.RESIZE_MODE_ZOOM
                        layoutParams = ViewGroup.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT
                        )
                        player = videoPlayer
                    }
                },
                update = { view ->
                    if (view.player !== videoPlayer) view.player = videoPlayer
                },
                modifier = Modifier.fillMaxSize()
            )
        }
    }
}

@kotlin.OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SleepTimerSheet(
    sleepTimer: SleepTimerUiState,
    onSelectMinutes: (Int) -> Unit,
    onSelectEndOfTrack: () -> Unit,
    onCancelTimer: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        modifier = modifier,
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
                text = "Minuteur de veille",
                style = MaterialTheme.typography.headlineSmall,
                color = colorScheme.onSurface
            )

            if (sleepTimer.active) {
                val statusText = if (sleepTimer.endOfTrack) {
                    "Arrêt prévu à la fin du titre"
                } else {
                    val m = sleepTimer.remainingSeconds / 60
                    val s = sleepTimer.remainingSeconds % 60
                    "Arrêt dans %d:%02d".format(m, s)
                }
                Text(
                    text = statusText,
                    style = MaterialTheme.typography.titleSmall,
                    color = colorScheme.primary
                )
            }

            listOf(15, 30, 45, 60).forEach { mins ->
                ListItem(
                    headlineContent = {
                        Text(
                            text = "$mins minutes",
                            style = MaterialTheme.typography.bodyLarge,
                            color = colorScheme.onSurface
                        )
                    },
                    colors = ListItemDefaults.colors(containerColor = colorScheme.surfaceContainer),
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(MaterialTheme.shapes.large)
                        .clickable(role = Role.Button) {
                            onSelectMinutes(mins)
                            onDismiss()
                        }
                )
            }

            ListItem(
                headlineContent = {
                    Text(
                        text = "Fin du titre actuel",
                        style = MaterialTheme.typography.bodyLarge,
                        color = colorScheme.onSurface
                    )
                },
                colors = ListItemDefaults.colors(containerColor = colorScheme.surfaceContainer),
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MaterialTheme.shapes.large)
                    .clickable(role = Role.Button) {
                        onSelectEndOfTrack()
                        onDismiss()
                    }
            )

            if (sleepTimer.active) {
                FilledTonalButton(
                    onClick = {
                        onCancelTimer()
                        onDismiss()
                    },
                    shape = CircleShape,
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = colorScheme.errorContainer,
                        contentColor = colorScheme.onErrorContainer
                    ),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)
                ) {
                    Text(
                        text = "Désactiver le minuteur",
                        style = MaterialTheme.typography.labelLarge
                    )
                }
            }
        }
    }
}

@Composable
fun CarModeOverlay(
    snapshot: SeaowPlayerSnapshot,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit,
    onToggleLike: () -> Unit,
    onExitCarMode: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val track = snapshot.currentTrack ?: return
    val playCornerDp by animateDpAsState(
        targetValue = if (snapshot.playing) 22.dp else 48.dp,
        animationSpec = SeaowExpressiveMotion.spatialSpring(),
        label = "carModePlayMorph"
    )

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.SpaceBetween
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically
        ) {
            Surface(
                shape = CircleShape,
                color = colorScheme.primaryContainer
            ) {
                Text(
                    text = "MODE VOITURE",
                    style = MaterialTheme.typography.labelMedium,
                    color = colorScheme.onPrimaryContainer,
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp)
                )
            }
            FilledTonalButton(
                onClick = onExitCarMode,
                shape = CircleShape,
                colors = ButtonDefaults.filledTonalButtonColors(
                    containerColor = colorScheme.surfaceContainerHigh,
                    contentColor = colorScheme.onSurface
                ),
                modifier = Modifier.heightIn(min = 44.dp)
            ) {
                Text(text = "Quitter", style = MaterialTheme.typography.labelLarge)
            }
        }

        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            SeaowArtworkImage(
                coverUrl = track.cover,
                hue = track.hue,
                contentDescription = track.title,
                cornerRadiusDp = 28,
                modifier = Modifier.size(180.dp)
            )
            Text(
                text = track.title,
                style = MaterialTheme.typography.displaySmall,
                color = colorScheme.onSurface,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )
            Text(
                text = track.artist,
                style = MaterialTheme.typography.titleMedium,
                color = colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }

        Column(
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(20.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceEvenly,
                verticalAlignment = Alignment.CenterVertically
            ) {
                FilledTonalIconButton(
                    onClick = onSkipPrevious,
                    colors = IconButtonDefaults.filledTonalIconButtonColors(
                        containerColor = colorScheme.surfaceContainerHigh,
                        contentColor = colorScheme.onSurface
                    ),
                    modifier = Modifier.size(76.dp)
                ) {
                    SeaowIcons.Skip(forward = false, size = 34.dp, tint = colorScheme.onSurface)
                }

                Box(
                    modifier = Modifier
                        .size(96.dp)
                        .clip(RoundedCornerShape(playCornerDp))
                        .background(colorScheme.primary)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(
                        playing = snapshot.playing,
                        size = 40.dp,
                        tint = colorScheme.onPrimary
                    )
                }

                FilledTonalIconButton(
                    onClick = onSkipNext,
                    colors = IconButtonDefaults.filledTonalIconButtonColors(
                        containerColor = colorScheme.surfaceContainerHigh,
                        contentColor = colorScheme.onSurface
                    ),
                    modifier = Modifier.size(76.dp)
                ) {
                    SeaowIcons.Skip(forward = true, size = 34.dp, tint = colorScheme.onSurface)
                }
            }

            FilledTonalButton(
                onClick = onToggleLike,
                shape = CircleShape,
                colors = ButtonDefaults.filledTonalButtonColors(
                    containerColor = if (track.isLiked) colorScheme.secondaryContainer else colorScheme.surfaceContainerHigh,
                    contentColor = if (track.isLiked) colorScheme.onSecondaryContainer else colorScheme.onSurface
                ),
                contentPadding = PaddingValues(horizontal = 24.dp, vertical = 14.dp),
                modifier = Modifier.heightIn(min = 52.dp)
            ) {
                SeaowIcons.Heart(liked = track.isLiked, size = 24.dp)
                Spacer(modifier = Modifier.width(10.dp))
                Text(
                    text = if (track.isLiked) "Aimé" else "Aimer",
                    style = MaterialTheme.typography.titleSmall
                )
            }
        }
    }
}
