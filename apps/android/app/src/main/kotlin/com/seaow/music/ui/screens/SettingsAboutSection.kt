package com.seaow.music.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.UpdateUiState
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowEmblem

/**
 * Settings "About & Updates" card (sole surface displaying `"Seaow Music"` brand text).
 * Includes the channel-tinted [SeaowEmblem] (Espresso Dark / Crema Light / Cold Brew Midnight),
 * an in-settings `Production | Beta | Nightly` release-channel switcher, and consumer-friendly
 * update status messages.
 */
@Composable
internal fun SettingsAboutSection(
    isEn: Boolean,
    appVersionName: String,
    updateChannel: String,
    updateState: UpdateUiState,
    onSelectUpdateChannel: (String) -> Unit,
    onCheckUpdates: () -> Unit,
    onDownloadUpdate: () -> Unit,
    onInstallUpdate: () -> Unit,
    onCancelUpdate: () -> Unit
) {
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme

    SettingsCardSection(eyebrow = if (isEn) "ABOUT" else "À PROPOS") {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                SeaowEmblem(size = 38.dp, channel = updateChannel)
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "Seaow Music",
                        style = MaterialTheme.typography.titleMedium,
                        color = colorScheme.onSurface
                    )
                    Text(
                        text = "Version $appVersionName",
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant
                    )
                }
            }

            if (!updateState.isStoreManaged) {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = if (isEn) "Release channel" else "Canal de version",
                        style = MaterialTheme.typography.labelLarge,
                        color = colorScheme.onSurfaceVariant
                    )
                    val channels = listOf(
                        "release" to "Production",
                        "beta" to "Beta",
                        "nightly" to "Nightly"
                    )
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        channels.forEachIndexed { idx, (code, label) ->
                            SegmentedButton(
                                selected = updateChannel == code,
                                onClick = { onSelectUpdateChannel(code) },
                                shape = SegmentedButtonDefaults.itemShape(index = idx, count = channels.size),
                                colors = SegmentedButtonDefaults.colors(
                                    activeContainerColor = colorScheme.secondaryContainer,
                                    activeContentColor = colorScheme.onSecondaryContainer,
                                    inactiveContainerColor = colorScheme.surfaceContainerHigh,
                                    inactiveContentColor = colorScheme.onSurfaceVariant,
                                    activeBorderColor = colorScheme.outlineVariant,
                                    inactiveBorderColor = colorScheme.outlineVariant
                                )
                            ) {
                                Text(
                                    text = label,
                                    style = MaterialTheme.typography.labelLarge,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }
                }

                if (updateState.stage in setOf("preparing", "downloading", "installing")) {
                    LinearProgressIndicator(
                        progress = { updateState.percent / 100f },
                        color = colorScheme.primary,
                        trackColor = colorScheme.surfaceContainerHighest,
                        modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape)
                    )
                    Text(
                        text = when (updateState.stage) {
                            "installing" -> if (isEn) "Installing… ${updateState.percent}%" else "Installation… ${updateState.percent}%"
                            else -> if (isEn) "Downloading… ${updateState.percent}%" else "Téléchargement… ${updateState.percent}%"
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant
                    )
                }

                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    when {
                        updateState.stage in setOf("ready", "permission") -> {
                            UpdatePillButton(
                                label = if (isEn) "Install update" else "Installer la mise à jour",
                                primary = true,
                                onClick = onInstallUpdate
                            )
                        }
                        updateState.availableUpdate != null && !updateState.isBusy -> {
                            UpdatePillButton(
                                label = if (isEn) {
                                    "Update to ${updateState.availableUpdate.versionName}"
                                } else {
                                    "Mettre à jour (${updateState.availableUpdate.versionName})"
                                },
                                primary = true,
                                onClick = onDownloadUpdate
                            )
                        }
                        updateState.canCancel -> {
                            UpdatePillButton(
                                label = if (isEn) "Cancel" else "Annuler",
                                primary = false,
                                onClick = onCancelUpdate
                            )
                        }
                        else -> {
                            UpdatePillButton(
                                label = if (updateState.checking) {
                                    if (isEn) "Checking…" else "Vérification…"
                                } else {
                                    if (isEn) "Check for updates" else "Rechercher une mise à jour"
                                },
                                primary = false,
                                enabled = !updateState.checking,
                                onClick = onCheckUpdates
                            )
                        }
                    }
                }

                if (updateState.upToDate) {
                    Text(
                        text = if (isEn) "You're up to date." else "Vous avez la dernière version.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.accentSuccess.toComposeColor()
                    )
                } else if (updateState.stage == "error") {
                    val errorCopy = if (updateState.reason == "channel_downgrade_reinstall") {
                        if (isEn) {
                            "To switch to an older version, uninstall and reinstall the app."
                        } else {
                            "Pour revenir à une version antérieure, désinstallez puis réinstallez l'application."
                        }
                    } else {
                        if (isEn) "Couldn't check right now." else "Impossible de vérifier pour le moment."
                    }
                    Text(
                        text = errorCopy,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant
                    )
                }
            }

            Text(
                text = "© 2026 Seaow",
                style = MaterialTheme.typography.bodySmall,
                color = colorScheme.outline
            )
        }
    }
}
