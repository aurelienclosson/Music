package com.seaow.music.ui.components

import android.net.Uri
import android.view.ViewGroup
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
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
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.SleepTimerUiState
import com.seaow.music.ui.VideoClipUiState
import kotlin.math.abs

/**
 * Media3 `PlayerView` video clip renderer (muted video synced to the main audio engine so toggling
 * `Titre | Clip` never interrupts audio), plus Sleep Timer sheet and Car Mode high-legibility view.
 */
@OptIn(UnstableApi::class)
@Composable
fun NowPlayingClipStage(
    clipState: VideoClipUiState,
    audioPositionSeconds: Double,
    audioPlaying: Boolean,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val context = LocalContext.current
    val stream = clipState.stream

    Box(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(16f / 9f)
            .clip(RoundedCornerShape(20.dp))
            .background(Color.Black),
        contentAlignment = Alignment.Center
    ) {
        if (clipState.loading) {
            CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
        } else if (stream == null) {
            Text(
                text = clipState.error ?: "Clip vidéo indisponible pour ce titre",
                style = MaterialTheme.typography.bodyMedium,
                color = Color.White.copy(alpha = 0.78f),
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(16.dp)
            )
        } else {
            val videoPlayer = remember(stream.videoUrl) {
                val httpFactory = DefaultHttpDataSource.Factory()
                    .setUserAgent(stream.userAgent.ifBlank { "SeaowMusic/2.0 (Android; Media3)" })
                    .setConnectTimeoutMs(8_000)
                    .setReadTimeoutMs(25_000)
                    .setAllowCrossProtocolRedirects(false)
                ExoPlayer.Builder(context)
                    .setMediaSourceFactory(DefaultMediaSourceFactory(context).setDataSourceFactory(httpFactory))
                    .build()
                    .apply {
                        // Video clip stays muted; main SeaowMediaService ExoPlayer owns 100% of AudioFocus & DSP.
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
    val sheetShape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.modalScrim.toComposeColor())
            .clickable(onClick = onDismiss),
        contentAlignment = Alignment.BottomCenter
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 460.dp)
                .fillMaxWidth()
                .clip(sheetShape)
                .background(palette.surfaceElevated.toComposeColor())
                .border(1.dp, palette.borderHairline.toComposeColor(), sheetShape)
                .clickable(enabled = false) {}
                .padding(horizontal = 20.dp, vertical = 14.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .width(40.dp)
                    .height(4.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.inkMuted.toComposeColor().copy(alpha = 0.35f))
            )

            Text(
                text = "Minuteur de veille",
                style = MaterialTheme.typography.headlineSmall,
                color = palette.inkPrimary.toComposeColor()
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
                    color = palette.accentCrimson.toComposeColor()
                )
            }

            listOf(15, 30, 45, 60).forEach { mins ->
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(palette.surfaceContainerLow.toComposeColor())
                        .clickable(role = Role.Button) {
                            onSelectMinutes(mins)
                            onDismiss()
                        }
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    contentAlignment = Alignment.CenterStart
                ) {
                    Text(
                        text = "$mins minutes",
                        style = MaterialTheme.typography.bodyLarge,
                        color = palette.inkPrimary.toComposeColor()
                    )
                }
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(palette.surfaceContainerLow.toComposeColor())
                    .clickable(role = Role.Button) {
                        onSelectEndOfTrack()
                        onDismiss()
                    }
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                contentAlignment = Alignment.CenterStart
            ) {
                Text(
                    text = "Fin du titre actuel",
                    style = MaterialTheme.typography.bodyLarge,
                    color = palette.inkPrimary.toComposeColor()
                )
            }

            if (sleepTimer.active) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(palette.accentCrimsonSoft.toComposeColor())
                        .clickable(role = Role.Button) {
                            onCancelTimer()
                            onDismiss()
                        }
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(
                        text = "Désactiver le minuteur",
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.error.toComposeColor()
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
    val palette = SeaowTheme.palette
    val track = snapshot.currentTrack ?: return

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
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
            Text(
                text = "MODE VOITURE",
                style = MaterialTheme.typography.labelMedium,
                color = palette.accentCrimson.toComposeColor()
            )
            Box(
                modifier = Modifier
                    .heightIn(min = 44.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.surfaceContainer.toComposeColor())
                    .clickable(role = Role.Button, onClick = onExitCarMode)
                    .seaowOpticalPillPadding(horizontalDp = 18f, verticalDp = 10f),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = "Quitter",
                    style = MaterialTheme.typography.labelLarge,
                    color = palette.inkPrimary.toComposeColor()
                )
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
                cornerRadiusDp = 24,
                modifier = Modifier.size(180.dp)
            )
            Text(
                text = track.title,
                style = MaterialTheme.typography.displaySmall,
                color = palette.inkPrimary.toComposeColor(),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center
            )
            Text(
                text = track.artist,
                style = MaterialTheme.typography.titleMedium,
                color = palette.inkSecondary.toComposeColor(),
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
                Box(
                    modifier = Modifier
                        .size(76.dp)
                        .clip(CircleShape)
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onSkipPrevious),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Skip(forward = false, size = 34.dp)
                }

                Box(
                    modifier = Modifier
                        .size(96.dp)
                        .clip(CircleShape)
                        .background(palette.playCtaBackground.toComposeColor())
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(playing = snapshot.playing, size = 40.dp, tint = palette.playCtaInk.toComposeColor())
                }

                Box(
                    modifier = Modifier
                        .size(76.dp)
                        .clip(CircleShape)
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onSkipNext),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Skip(forward = true, size = 34.dp)
                }
            }

            Row(
                modifier = Modifier
                    .heightIn(min = 52.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.surfaceContainer.toComposeColor())
                    .clickable(role = Role.Button, onClick = onToggleLike)
                    .seaowOpticalPillPadding(horizontalDp = 24f, verticalDp = 12f),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                SeaowIcons.Heart(liked = track.isLiked, size = 24.dp)
                Text(
                    text = if (track.isLiked) "Aimé" else "Aimer",
                    style = MaterialTheme.typography.titleSmall,
                    color = palette.inkPrimary.toComposeColor()
                )
            }
        }
    }
}
