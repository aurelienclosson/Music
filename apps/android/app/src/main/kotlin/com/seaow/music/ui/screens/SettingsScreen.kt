package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.UpdateUiState
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.LastFmUiState
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import java.util.Locale

/**
 * Mobile **`Paramètres`** M3 [ModalBottomSheet] (Espresso × Material 3 Expressive).
 *
 * Clean, zero-jargon settings covering Account (+ Last.fm when configured + recommendation reset),
 * Appearance (Theme + Language FR/EN), Sound & Equalizer, Downloads (2-step purge), and About
 * (the sole surface displaying `"Seaow Music"` brand text).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    accountName: String,
    accountSubtitle: String,
    accountAvatarUrl: String?,
    appLanguage: String,
    themeMode: SeaowThemeMode,
    snapshot: SeaowPlayerSnapshot,
    offlineTrackCount: Int,
    offlineTotalBytes: Long,
    appVersionName: String,
    updateState: UpdateUiState,
    lastFmState: LastFmUiState,
    tasteResetDone: Boolean,
    onSelectLanguage: (String) -> Unit,
    onSelectThemeMode: (SeaowThemeMode) -> Unit,
    onSelectEqPreset: (FfiEqPresetId) -> Unit,
    onChangeEqBandGain: (Int, Double) -> Unit,
    onToggleNormalization: (Boolean) -> Unit,
    onToggleCrossfade: (Boolean) -> Unit,
    onSelectStreamQuality: (FfiStreamQuality) -> Unit,
    onResetTasteProfile: () -> Unit,
    onSignInLastFm: (username: String, password: String) -> Unit,
    onSignOutLastFm: () -> Unit,
    onClearOfflineStorage: () -> Unit,
    onCheckUpdates: () -> Unit,
    onDownloadUpdate: () -> Unit,
    onInstallUpdate: () -> Unit,
    onCancelUpdate: () -> Unit,
    onSwitchAccount: () -> Unit,
    onSignOut: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val isEn = appLanguage == "en"
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var eqExpanded by rememberSaveable { mutableStateOf(false) }
    var confirmPurgeDownloads by remember { mutableStateOf(false) }

    val offlineSizeLabel = if (isEn) {
        String.format(Locale.ROOT, "%.1f MB", offlineTotalBytes / (1024.0 * 1024.0))
    } else {
        String.format(Locale.ROOT, "%.1f Mo", offlineTotalBytes / (1024.0 * 1024.0))
    }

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
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp)
                .padding(bottom = 24.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = if (isEn) "Settings" else "Paramètres",
                    style = MaterialTheme.typography.headlineSmall,
                    color = colorScheme.onSurface
                )
                FilledTonalIconButton(
                    onClick = onDismiss,
                    colors = IconButtonDefaults.filledTonalIconButtonColors(
                        containerColor = colorScheme.surfaceContainerHighest,
                        contentColor = colorScheme.onSurfaceVariant
                    ),
                    modifier = Modifier.size(40.dp)
                ) {
                    SeaowIcons.Close(size = 16.dp, tint = colorScheme.onSurfaceVariant)
                }
            }

            // 1. Account
            SettingsCardSection(eyebrow = if (isEn) "ACCOUNT" else "COMPTE") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(CircleShape)
                                .background(colorScheme.primaryContainer),
                            contentAlignment = Alignment.Center
                        ) {
                            if (!accountAvatarUrl.isNullOrBlank()) {
                                SeaowArtworkImage(
                                    coverUrl = accountAvatarUrl,
                                    hue = 28f,
                                    contentDescription = accountName,
                                    cornerRadiusDp = 999,
                                    modifier = Modifier.size(44.dp)
                                )
                            } else {
                                Text(
                                    text = accountName.take(1).ifBlank { "M" }.uppercase(Locale.ROOT),
                                    style = MaterialTheme.typography.titleMedium,
                                    color = colorScheme.onPrimaryContainer
                                )
                            }
                        }
                        Spacer(modifier = Modifier.width(12.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = accountName,
                                style = MaterialTheme.typography.titleSmall,
                                color = colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = accountSubtitle,
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        FilledTonalButton(
                            onClick = onSwitchAccount,
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.surfaceContainerHighest,
                                contentColor = colorScheme.onSurface
                            ),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 9.dp),
                            modifier = Modifier.weight(1f).heightIn(min = 42.dp)
                        ) {
                            Text(
                                text = if (isEn) "Switch account" else "Changer de compte",
                                style = MaterialTheme.typography.labelLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                        FilledTonalButton(
                            onClick = onSignOut,
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.errorContainer,
                                contentColor = colorScheme.onErrorContainer
                            ),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 9.dp),
                            modifier = Modifier.weight(1f).heightIn(min = 42.dp)
                        ) {
                            Text(
                                text = if (isEn) "Sign out" else "Déconnexion",
                                style = MaterialTheme.typography.labelLarge
                            )
                        }
                    }

                    if (lastFmState.configured) {
                        SettingsLastFmSection(
                            isEn = isEn,
                            lastFmState = lastFmState,
                            onSignIn = onSignInLastFm,
                            onSignOut = onSignOutLastFm
                        )
                    }

                    TextButton(
                        onClick = onResetTasteProfile,
                        contentPadding = PaddingValues(horizontal = 4.dp, vertical = 2.dp)
                    ) {
                        Text(
                            text = if (isEn) "Reset my recommendations" else "Réinitialiser mes recommandations",
                            style = MaterialTheme.typography.labelLarge,
                            color = colorScheme.onSurfaceVariant
                        )
                    }
                    if (tasteResetDone) {
                        Text(
                            text = if (isEn) "Your recommendations start fresh." else "Vos recommandations repartent de zéro.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = palette.accentSuccess.toComposeColor()
                        )
                    }
                }
            }

            // 2. Appearance (Theme + Language)
            SettingsCardSection(eyebrow = if (isEn) "APPEARANCE" else "APPARENCE") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    val modes = listOf(
                        SeaowThemeMode.NOCTURNE to "Espresso",
                        SeaowThemeMode.DAYLIGHT to "Crema",
                        SeaowThemeMode.SYSTEM to if (isEn) "System" else "Système"
                    )
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        modes.forEachIndexed { idx, (mode, label) ->
                            SegmentedButton(
                                selected = themeMode == mode,
                                onClick = { onSelectThemeMode(mode) },
                                shape = SegmentedButtonDefaults.itemShape(index = idx, count = modes.size),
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

                    val langs = listOf("fr" to "Français", "en" to "English")
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        langs.forEachIndexed { idx, (code, label) ->
                            SegmentedButton(
                                selected = appLanguage == code,
                                onClick = { onSelectLanguage(code) },
                                shape = SegmentedButtonDefaults.itemShape(index = idx, count = langs.size),
                                colors = SegmentedButtonDefaults.colors(
                                    activeContainerColor = colorScheme.secondaryContainer,
                                    activeContentColor = colorScheme.onSecondaryContainer,
                                    inactiveContainerColor = colorScheme.surfaceContainerHigh,
                                    inactiveContentColor = colorScheme.onSurfaceVariant,
                                    activeBorderColor = colorScheme.outlineVariant,
                                    inactiveBorderColor = colorScheme.outlineVariant
                                )
                            ) {
                                Text(text = label, style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    }
                }
            }

            // 3. Sound & Equalizer
            SettingsCardSection(eyebrow = if (isEn) "SOUND" else "SON") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    val qualities = listOf(
                        FfiStreamQuality.LOW to if (isEn) "Saver" else "Économie",
                        FfiStreamQuality.NORMAL to if (isEn) "Normal" else "Normale",
                        FfiStreamQuality.HIGH to if (isEn) "High" else "Haute"
                    )
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        qualities.forEachIndexed { idx, (q, label) ->
                            SegmentedButton(
                                selected = snapshot.audioSettings.quality == q,
                                onClick = { onSelectStreamQuality(q) },
                                shape = SegmentedButtonDefaults.itemShape(index = idx, count = qualities.size),
                                colors = SegmentedButtonDefaults.colors(
                                    activeContainerColor = colorScheme.secondaryContainer,
                                    activeContentColor = colorScheme.onSecondaryContainer,
                                    inactiveContainerColor = colorScheme.surfaceContainerHigh,
                                    inactiveContentColor = colorScheme.onSurfaceVariant,
                                    activeBorderColor = colorScheme.outlineVariant,
                                    inactiveBorderColor = colorScheme.outlineVariant
                                )
                            ) {
                                Text(text = label, style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    }

                    SettingsToggleRow(
                        title = if (isEn) "Balance volume" else "Équilibrer le volume",
                        subtitle = if (isEn) "Keep the same volume across songs" else "Garde un volume homogène entre les titres",
                        checked = snapshot.audioSettings.normalize,
                        onCheckedChange = onToggleNormalization
                    )

                    SettingsToggleRow(
                        title = if (isEn) "Crossfade between songs" else "Fondu entre les titres",
                        subtitle = if (isEn) "Smooth transitions between tracks" else "Enchaîne les titres en douceur",
                        checked = snapshot.audioSettings.crossfade,
                        onCheckedChange = onToggleCrossfade
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        listOf(
                            FfiEqPresetId.FLAT to if (isEn) "Flat" else "Plat",
                            FfiEqPresetId.BASS to if (isEn) "Bass" else "Basses",
                            FfiEqPresetId.TREBLE to if (isEn) "Treble" else "Aigus",
                            FfiEqPresetId.VOCAL to if (isEn) "Vocal" else "Voix"
                        ).forEach { (preset, label) ->
                            val active = snapshot.activePresetId == preset
                            FilterChip(
                                selected = active,
                                onClick = { onSelectEqPreset(preset) },
                                label = { Text(text = label, style = MaterialTheme.typography.labelLarge) },
                                shape = CircleShape,
                                colors = FilterChipDefaults.filterChipColors(
                                    containerColor = colorScheme.surfaceContainerHigh,
                                    labelColor = colorScheme.onSurface,
                                    selectedContainerColor = colorScheme.secondaryContainer,
                                    selectedLabelColor = colorScheme.onSecondaryContainer
                                ),
                                border = FilterChipDefaults.filterChipBorder(
                                    enabled = true,
                                    selected = active,
                                    borderColor = colorScheme.outlineVariant,
                                    selectedBorderColor = Color.Transparent
                                ),
                                modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                            )
                        }

                        FilterChip(
                            selected = eqExpanded,
                            onClick = { eqExpanded = !eqExpanded },
                            label = {
                                Text(
                                    text = if (eqExpanded) {
                                        if (isEn) "Hide equalizer" else "Masquer"
                                    } else {
                                        if (isEn) "Equalizer" else "Égaliseur"
                                    },
                                    style = MaterialTheme.typography.labelLarge
                                )
                            },
                            shape = CircleShape,
                            colors = FilterChipDefaults.filterChipColors(
                                containerColor = colorScheme.surfaceContainerHigh,
                                labelColor = colorScheme.onSurface,
                                selectedContainerColor = colorScheme.primaryContainer,
                                selectedLabelColor = colorScheme.onPrimaryContainer
                            ),
                            border = FilterChipDefaults.filterChipBorder(
                                enabled = true,
                                selected = eqExpanded,
                                borderColor = colorScheme.outlineVariant,
                                selectedBorderColor = Color.Transparent
                            ),
                            modifier = Modifier.heightIn(min = SeaowTypography.MIN_TOUCH_TARGET_DP.dp)
                        )
                    }

                    if (eqExpanded) {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            snapshot.eqBands.forEach { band ->
                                val freqLabel = if (band.centerHz >= 1000u) "${band.centerHz / 1000u} kHz" else "${band.centerHz} Hz"
                                Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                    Text(
                                        text = freqLabel,
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = colorScheme.onSurfaceVariant,
                                        modifier = Modifier.width(56.dp)
                                    )
                                    Slider(
                                        value = band.gainDb.toFloat(),
                                        onValueChange = { nextVal -> onChangeEqBandGain(band.index.toInt(), nextVal.toDouble()) },
                                        valueRange = -12f..12f,
                                        colors = SliderDefaults.colors(
                                            thumbColor = colorScheme.primary,
                                            activeTrackColor = colorScheme.primary,
                                            inactiveTrackColor = colorScheme.surfaceContainerHighest
                                        ),
                                        modifier = Modifier.weight(1f)
                                    )
                                    Text(
                                        text = String.format(Locale.ROOT, "%+.0f", band.gainDb),
                                        style = MaterialTheme.typography.bodyMedium,
                                        fontWeight = FontWeight.Medium,
                                        color = colorScheme.onSurface,
                                        modifier = Modifier.width(36.dp)
                                    )
                                }
                            }
                        }
                    }
                }
            }

            // 4. Downloads
            SettingsCardSection(eyebrow = if (isEn) "DOWNLOADS" else "TÉLÉCHARGEMENTS") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        SeaowIcons.DownloadDone(size = 18.dp)
                        Text(
                            text = if (isEn) {
                                "$offlineTrackCount downloaded songs · $offlineSizeLabel"
                            } else {
                                "$offlineTrackCount titres téléchargés · $offlineSizeLabel"
                            },
                            style = MaterialTheme.typography.titleSmall,
                            color = colorScheme.onSurface
                        )
                    }
                    if (offlineTrackCount > 0) {
                        if (confirmPurgeDownloads) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilledTonalButton(
                                    onClick = {
                                        confirmPurgeDownloads = false
                                        onClearOfflineStorage()
                                    },
                                    shape = CircleShape,
                                    colors = ButtonDefaults.filledTonalButtonColors(
                                        containerColor = colorScheme.errorContainer,
                                        contentColor = colorScheme.onErrorContainer
                                    ),
                                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                                ) {
                                    Text(
                                        text = if (isEn) "Remove all" else "Tout supprimer",
                                        style = MaterialTheme.typography.labelLarge
                                    )
                                }
                                TextButton(onClick = { confirmPurgeDownloads = false }) {
                                    Text(if (isEn) "Cancel" else "Annuler")
                                }
                            }
                        } else {
                            FilledTonalButton(
                                onClick = { confirmPurgeDownloads = true },
                                shape = CircleShape,
                                colors = ButtonDefaults.filledTonalButtonColors(
                                    containerColor = colorScheme.errorContainer,
                                    contentColor = colorScheme.onErrorContainer
                                ),
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                            ) {
                                Text(
                                    text = if (isEn) "Remove all downloads" else "Supprimer tous les téléchargements",
                                    style = MaterialTheme.typography.labelLarge
                                )
                            }
                        }
                    }
                }
            }

            // 5. About & Updates (sole surface displaying "Seaow Music")
            SettingsCardSection(eyebrow = if (isEn) "ABOUT" else "À PROPOS") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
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

                    if (!updateState.isStoreManaged) {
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
                                        label = if (isEn) "Update to ${updateState.availableUpdate.versionName}" else "Mettre à jour (${updateState.availableUpdate.versionName})",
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
                            Text(
                                text = if (isEn) "Couldn't check right now." else "Impossible de vérifier pour le moment.",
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
    }
}
