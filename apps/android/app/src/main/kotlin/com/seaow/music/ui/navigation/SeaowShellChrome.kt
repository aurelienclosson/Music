package com.seaow.music.ui.navigation

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.seaow.music.UpdateUiState
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowExpressiveMotion
import com.seaow.music.theme.SeaowFontFamily
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.PixelWaveScrubber
import com.seaow.music.ui.components.SeaowIcons
import com.seaow.music.ui.components.TrackCoverTile

@Composable
internal fun FloatingMiniPlayerCapsule(
    snapshot: SeaowPlayerSnapshot,
    onExpand: () -> Unit,
    onOpenDevices: () -> Unit,
    onTogglePlayPause: () -> Unit,
    onSkipPrevious: () -> Unit,
    onSkipNext: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    val track = snapshot.currentTrack ?: return
    val dockShape = RoundedCornerShape(24.dp)
    val density = LocalDensity.current
    val swipeThresholdPx = with(density) { 52.dp.toPx() }
    var dragX by remember(track.id) { mutableFloatStateOf(0f) }

    val playContainer by animateColorAsState(
        targetValue = if (snapshot.playing) colorScheme.primary else colorScheme.primaryContainer,
        animationSpec = SeaowExpressiveMotion.effectsSpring(),
        label = "miniPlayContainer"
    )
    val playContent by animateColorAsState(
        targetValue = if (snapshot.playing) colorScheme.onPrimary else colorScheme.onPrimaryContainer,
        animationSpec = SeaowExpressiveMotion.effectsSpring(),
        label = "miniPlayContent"
    )
    val hasExternalOutput = snapshot.isRemoteConnectActive || snapshot.activeOutputKind == "bluetooth"

    Surface(
        modifier = Modifier
            .widthIn(max = 460.dp)
            .fillMaxWidth()
            .pointerInput(track.id) {
                detectHorizontalDragGestures(
                    onDragEnd = {
                        when {
                            dragX <= -swipeThresholdPx -> onSkipNext()
                            dragX >= swipeThresholdPx -> onSkipPrevious()
                        }
                        dragX = 0f
                    },
                    onDragCancel = { dragX = 0f },
                    onHorizontalDrag = { change, amount ->
                        change.consume()
                        dragX += amount
                    }
                )
            },
        shape = dockShape,
        color = colorScheme.surfaceContainerHigh.copy(alpha = 0.94f),
        border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.55f)),
        shadowElevation = 6.dp
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(role = Role.Button, onClick = onExpand)
                .padding(start = 10.dp, end = 8.dp, top = 8.dp, bottom = 6.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically
            ) {
                TrackCoverTile(
                    coverUrl = track.cover,
                    hue = track.hue,
                    isCurrentTrack = true,
                    isPlaying = snapshot.playing,
                    tileSizeDp = 44,
                    cornerRadiusDp = 12
                )

                Spacer(modifier = Modifier.width(10.dp))

                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.titleSmall,
                        color = colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        if (track.isDownloadedOffline) {
                            SeaowIcons.DownloadDone(size = 14.dp)
                        }
                        val subtitle = if (snapshot.isRemoteConnectActive) {
                            snapshot.activeOutputLabel
                        } else {
                            track.artist
                        }
                        Text(
                            text = subtitle,
                            style = MaterialTheme.typography.bodyMedium,
                            color = if (snapshot.isRemoteConnectActive) {
                                colorScheme.primary
                            } else {
                                colorScheme.onSurfaceVariant
                            },
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }

                IconButton(onClick = onOpenDevices, modifier = Modifier.size(42.dp)) {
                    SeaowIcons.DeviceGlyph(
                        kind = snapshot.activeOutputKind,
                        size = 18.dp,
                        tint = if (hasExternalOutput) colorScheme.primary else colorScheme.onSurfaceVariant
                    )
                }

                Spacer(modifier = Modifier.width(2.dp))

                // Permanently ROUND CircleShape Play/Pause button (never morphs into a square!)
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .clip(CircleShape)
                        .background(playContainer)
                        .clickable(role = Role.Button, onClick = onTogglePlayPause),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.PlayPause(
                        playing = snapshot.playing,
                        size = 19.dp,
                        tint = playContent
                    )
                }

                Spacer(modifier = Modifier.width(2.dp))

                IconButton(onClick = onSkipNext, modifier = Modifier.size(42.dp)) {
                    SeaowIcons.Skip(forward = true, size = 18.dp, tint = colorScheme.onSurface)
                }
            }

            PixelWaveScrubber(
                positionSeconds = snapshot.positionSeconds,
                durationSeconds = snapshot.durationSeconds,
                playing = snapshot.playing && !snapshot.buffering,
                onSeekSeconds = {},
                mini = true,
                modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp)
            )
        }
    }
}

@Composable
internal fun FloatingBottomNavigationCapsule(
    activeTab: SeaowMobileTab,
    onSelectTab: (SeaowMobileTab) -> Unit
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val outerCapsuleShape = RoundedCornerShape(28.dp)
    val activePillShape = CircleShape

    Surface(
        modifier = Modifier
            .widthIn(max = 324.dp)
            .fillMaxWidth()
            .height(58.dp),
        shape = outerCapsuleShape,
        color = palette.navCapsuleBackground.toComposeColor(),
        border = BorderStroke(1.dp, palette.navCapsuleRim.toComposeColor()),
        shadowElevation = 8.dp
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            SeaowMobileTab.entries.forEach { tab ->
                val selected = tab == activeTab
                val pillBg by animateColorAsState(
                    targetValue = if (selected) colorScheme.secondaryContainer else Color.Transparent,
                    animationSpec = SeaowExpressiveMotion.effectsSpring(),
                    label = "navPillBg"
                )
                val ink by animateColorAsState(
                    targetValue = if (selected) colorScheme.onSecondaryContainer else colorScheme.onSurfaceVariant,
                    animationSpec = SeaowExpressiveMotion.effectsSpring(),
                    label = "navPillInk"
                )

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(activePillShape)
                        .background(pillBg)
                        .clickable(role = Role.Tab) { onSelectTab(tab) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically)
                ) {
                    NavTabGlyph(tab = tab, tint = ink)
                    Text(
                        text = tab.label,
                        fontFamily = SeaowFontFamily,
                        fontSize = 10.sp,
                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        color = ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
        }
    }
}

@Composable
private fun NavTabGlyph(tab: SeaowMobileTab, tint: Color) {
    Canvas(modifier = Modifier.size(19.dp)) {
        val s = size.minDimension / 24f
        val stroke = Stroke(width = 2.05f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        when (tab) {
            SeaowMobileTab.HOME -> {
                val house = Path().apply {
                    moveTo(4f * s, 10.5f * s)
                    lineTo(12f * s, 3.8f * s)
                    lineTo(20f * s, 10.5f * s)
                    lineTo(20f * s, 20f * s)
                    lineTo(4f * s, 20f * s)
                    close()
                }
                drawPath(house, tint, style = stroke)
            }
            SeaowMobileTab.EXPLORE -> {
                drawCircle(tint, radius = 6.8f * s, center = Offset(10.6f * s, 10.6f * s), style = stroke)
                drawLine(tint, Offset(15.6f * s, 15.6f * s), Offset(20.2f * s, 20.2f * s), 2.2f * s, StrokeCap.Round)
            }
            SeaowMobileTab.LIBRARY -> {
                drawRoundRect(tint, Offset(4.5f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawRoundRect(tint, Offset(10f * s, 4.5f * s), Size(4f * s, 15f * s), CornerRadius(1.2f * s), stroke)
                drawLine(tint, Offset(16.2f * s, 5.2f * s), Offset(19.8f * s, 19.2f * s), 2.1f * s, StrokeCap.Round)
            }
        }
    }
}

@Composable
internal fun DiscreetUpdateBanner(
    updateState: UpdateUiState,
    isEn: Boolean,
    onAction: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val busy = updateState.stage in setOf("preparing", "downloading", "installing")
    Surface(
        modifier = modifier.fillMaxWidth().widthIn(max = 460.dp),
        shape = RoundedCornerShape(20.dp),
        color = colorScheme.surfaceContainerHighest.copy(alpha = 0.96f),
        border = BorderStroke(1.dp, colorScheme.outlineVariant.copy(alpha = 0.6f)),
        shadowElevation = 6.dp
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Text(
                    text = when {
                        updateState.stage == "installing" ->
                            if (isEn) "Installing update… ${updateState.percent}%" else "Installation… ${updateState.percent}%"
                        busy ->
                            if (isEn) "Downloading update… ${updateState.percent}%" else "Téléchargement… ${updateState.percent}%"
                        else ->
                            if (isEn) "New version available" else "Nouvelle version disponible"
                    },
                    style = MaterialTheme.typography.titleSmall,
                    color = colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f)
                )
                if (!busy) {
                    Button(
                        onClick = onAction,
                        shape = CircleShape,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = colorScheme.primary,
                            contentColor = colorScheme.onPrimary
                        ),
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp)
                    ) {
                        Text(
                            text = if (updateState.stage in setOf("ready", "permission")) {
                                if (isEn) "Install" else "Installer"
                            } else {
                                if (isEn) "Update" else "Mettre à jour"
                            },
                            style = MaterialTheme.typography.labelMedium
                        )
                    }
                    IconButton(onClick = onDismiss, modifier = Modifier.size(32.dp)) {
                        SeaowIcons.Close(size = 15.dp, tint = colorScheme.onSurfaceVariant)
                    }
                }
            }
            if (busy) {
                LinearProgressIndicator(
                    progress = { updateState.percent / 100f },
                    color = colorScheme.primary,
                    trackColor = colorScheme.surfaceContainer,
                    modifier = Modifier.fillMaxWidth().height(5.dp).clip(CircleShape)
                )
            }
        }
    }
}
