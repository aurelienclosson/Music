package com.seaow.music.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.AndroidDistributionPolicy
import com.seaow.music.UpdateUiState
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowArtworkImage
import com.seaow.music.ui.components.SeaowIcons
import java.util.Locale

/**
 * Mobile **`Paramètres`** M3 [ModalBottomSheet] (Espresso × Material 3 Expressive).
 *
 * Covers Account (Switch Account + Sign Out), Appearance (**Espresso / Crema / Système** via M3
 * [SingleChoiceSegmentedButtonRow]), Audio & 10-Band EQ, Car Mode Bluetooth auto-off, Smart Flow
 * reset, `.seao` v2 Offline storage, live `AndroidUpdateController` self-update, and About / Logs.
 *
 * Non-negotiable Seaow invariants:
 * - Zero AI UI & zero user API key input fields.
 * - Text branding (`Seaow Music`) appears exclusively in Settings -> À propos.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    accountName: String,
    accountSubtitle: String,
    accountAvatarUrl: String?,
    themeMode: SeaowThemeMode,
    snapshot: SeaowPlayerSnapshot,
    carModeAutoOffBt: Boolean,
    offlineDirectoryPath: String,
    offlineTrackCount: Int,
    offlineTotalBytes: Long,
    appVersionName: String,
    updateState: UpdateUiState,
    logsEntries: List<String>,
    onSelectThemeMode: (SeaowThemeMode) -> Unit,
    onSelectEqPreset: (FfiEqPresetId) -> Unit,
    onChangeEqBandGain: (Int, Double) -> Unit,
    onToggleNormalization: (Boolean) -> Unit,
    onToggleCrossfade: (Boolean) -> Unit,
    onSelectStreamQuality: (FfiStreamQuality) -> Unit,
    onToggleCarModeAutoOffBt: (Boolean) -> Unit,
    onResetTasteProfile: () -> Unit,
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
    val palette = SeaowTheme.palette
    val colorScheme = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var eqExpanded by rememberSaveable { mutableStateOf(false) }
    var logsExpanded by rememberSaveable { mutableStateOf(false) }

    val distributionSummary = if (updateState.isStoreManaged) {
        val storeLabel = updateState.storeDisplayName.ifBlank { "App Store" }
        "Canal Store ($storeLabel) · Mises à jour gérées par la boutique"
    } else {
        val normalized = AndroidDistributionPolicy.normalizeFlavor(updateState.distributionFlavor)
        "Canal Direct ($normalized) · APK natif signé v2+v3"
    }
    val offlineMb = String.format(Locale.ROOT, "%.1f Mo", offlineTotalBytes / (1024.0 * 1024.0))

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
                    text = "Paramètres",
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

            // 1. Account Card (Switch Account + Sign Out)
            SettingsCardSection(eyebrow = "COMPTE") {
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
                                text = "Changer de compte",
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
                            Text(text = "Déconnexion", style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }

            // 2. Appearance (Espresso / Crema / Système)
            SettingsCardSection(eyebrow = "APPARENCE") {
                val modes = listOf(
                    SeaowThemeMode.NOCTURNE to "Espresso",
                    SeaowThemeMode.DAYLIGHT to "Crema",
                    SeaowThemeMode.SYSTEM to "Système"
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
            }

            // 3. Audio & 10-Band Equalizer + Car Mode Bluetooth Auto-Off
            SettingsCardSection(eyebrow = "AUDIO & ÉGALISEUR 10 BANDES") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    val qualities = listOf(
                        FfiStreamQuality.LOW to "Basse",
                        FfiStreamQuality.NORMAL to "Normale",
                        FfiStreamQuality.HIGH to "Haute"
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
                        title = "Normalisation du volume (-14 LUFS)",
                        subtitle = "Limite les écarts entre titres avec protection anti-clipping",
                        checked = snapshot.audioSettings.normalize,
                        onCheckedChange = onToggleNormalization
                    )

                    SettingsToggleRow(
                        title = "Fondu enchaîné (${snapshot.audioSettings.crossfadeSeconds} s)",
                        subtitle = "Courbe à puissance constante cos / sin",
                        checked = snapshot.audioSettings.crossfade,
                        onCheckedChange = onToggleCrossfade
                    )

                    SettingsToggleRow(
                        title = "Quitter le mode Voiture sans Bluetooth",
                        subtitle = "Désactive automatiquement le mode Voiture à la déconnexion",
                        checked = carModeAutoOffBt,
                        onCheckedChange = onToggleCarModeAutoOffBt
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        listOf(
                            FfiEqPresetId.FLAT to "Plat",
                            FfiEqPresetId.BASS to "Basses",
                            FfiEqPresetId.TREBLE to "Aigus",
                            FfiEqPresetId.VOCAL to "Voix"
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
                                    text = if (eqExpanded) "Masquer bandes" else "10 bandes",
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
                                        text = String.format(Locale.ROOT, "%+.1f dB", band.gainDb),
                                        style = MaterialTheme.typography.bodyMedium,
                                        fontWeight = FontWeight.Medium,
                                        color = colorScheme.onSurface,
                                        modifier = Modifier.width(62.dp)
                                    )
                                }
                            }
                        }
                    }
                }
            }

            // 4. Offline Storage & Smart Flow Local Privacy
            SettingsCardSection(eyebrow = "STOCKAGE HORS LIGNE (.SEAO V2) & SMART FLOW") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        SeaowIcons.DownloadDone(size = 18.dp)
                        Text(
                            text = "$offlineTrackCount titres chiffrés · $offlineMb",
                            style = MaterialTheme.typography.titleSmall,
                            color = colorScheme.onSurface
                        )
                    }
                    Text(
                        text = offlineDirectoryPath,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (offlineTrackCount > 0) {
                            FilledTonalButton(
                                onClick = onClearOfflineStorage,
                                shape = CircleShape,
                                colors = ButtonDefaults.filledTonalButtonColors(
                                    containerColor = colorScheme.errorContainer,
                                    contentColor = colorScheme.onErrorContainer
                                ),
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                            ) {
                                Text("Vider hors ligne", style = MaterialTheme.typography.labelLarge)
                            }
                        }
                        FilledTonalButton(
                            onClick = onResetTasteProfile,
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.surfaceContainerHighest,
                                contentColor = colorScheme.onSurface
                            ),
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                        ) {
                            Text("Réinitialiser Smart Flow", style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }

            // 5. About & Self-Updates (ONLY place where "Seaow Music" text branding appears!)
            SettingsCardSection(eyebrow = "À PROPOS & MISES À JOUR") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 44.dp)
                            .clip(MaterialTheme.shapes.medium)
                            .clickable(role = Role.Button) { logsExpanded = !logsExpanded }
                            .padding(vertical = 4.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Seaow Music v$appVersionName",
                                style = MaterialTheme.typography.titleSmall,
                                color = colorScheme.onSurface
                            )
                            Text(
                                text = distributionSummary,
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant
                            )
                        }
                        Text(
                            text = if (logsExpanded) "Masquer" else "Journaux",
                            style = MaterialTheme.typography.labelLarge,
                            color = colorScheme.primary
                        )
                    }

                    if (!updateState.isStoreManaged) {
                        if (updateState.stage in setOf("preparing", "downloading", "installing")) {
                            LinearProgressIndicator(
                                progress = { updateState.percent / 100f },
                                color = colorScheme.primary,
                                trackColor = colorScheme.surfaceContainerHighest,
                                modifier = Modifier.fillMaxWidth().height(6.dp).clip(CircleShape)
                            )
                            Text(
                                text = "Mise à jour : ${updateState.stage} (${updateState.percent}%)",
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant
                            )
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            when {
                                updateState.stage in setOf("ready", "permission") -> {
                                    UpdatePillButton("Installer la mise à jour", primary = true, onClick = onInstallUpdate)
                                }
                                updateState.availableUpdate != null && !updateState.isBusy -> {
                                    UpdatePillButton("Télécharger v${updateState.availableUpdate.versionName}", primary = true, onClick = onDownloadUpdate)
                                }
                                updateState.canCancel -> {
                                    UpdatePillButton("Annuler", primary = false, onClick = onCancelUpdate)
                                }
                                else -> {
                                    UpdatePillButton(
                                        label = if (updateState.checking) "Vérification…" else "Vérifier les mises à jour",
                                        primary = false,
                                        enabled = !updateState.checking,
                                        onClick = onCheckUpdates
                                    )
                                }
                            }
                        }

                        if (updateState.upToDate) {
                            Text(
                                text = "Votre application est à jour.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.accentSuccess.toComposeColor()
                            )
                        } else if (!updateState.reason.isNullOrBlank()) {
                            Text(
                                text = "Statut mise à jour : ${updateState.reason}",
                                style = MaterialTheme.typography.bodyMedium,
                                color = colorScheme.onSurfaceVariant
                            )
                        }
                    }

                    if (logsExpanded) {
                        Surface(
                            modifier = Modifier.fillMaxWidth(),
                            shape = MaterialTheme.shapes.medium,
                            color = colorScheme.surfaceContainerLowest,
                            border = BorderStroke(1.dp, colorScheme.outlineVariant)
                        ) {
                            Column(
                                modifier = Modifier.padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(4.dp)
                            ) {
                                logsEntries.takeLast(12).forEach { entry ->
                                    Text(
                                        text = entry,
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = colorScheme.onSurfaceVariant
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

@Composable
private fun UpdatePillButton(
    label: String,
    primary: Boolean,
    enabled: Boolean = true,
    onClick: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    if (primary) {
        Button(
            enabled = enabled,
            onClick = onClick,
            shape = CircleShape,
            colors = ButtonDefaults.buttonColors(
                containerColor = colorScheme.primary,
                contentColor = colorScheme.onPrimary
            ),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 9.dp)
        ) {
            Text(text = label, style = MaterialTheme.typography.labelLarge)
        }
    } else {
        FilledTonalButton(
            enabled = enabled,
            onClick = onClick,
            shape = CircleShape,
            colors = ButtonDefaults.filledTonalButtonColors(
                containerColor = colorScheme.surfaceContainerHighest,
                contentColor = colorScheme.onSurface
            ),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 9.dp)
        ) {
            Text(text = label, style = MaterialTheme.typography.labelLarge)
        }
    }
}

@Composable
private fun SettingsCardSection(
    eyebrow: String,
    content: @Composable () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = eyebrow,
            style = MaterialTheme.typography.labelMedium,
            color = colorScheme.outline,
            modifier = Modifier.padding(start = 4.dp)
        )
        Card(
            shape = MaterialTheme.shapes.large,
            colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainer),
            modifier = Modifier.fillMaxWidth()
        ) {
            Box(modifier = Modifier.fillMaxWidth().padding(14.dp)) {
                content()
            }
        }
    }
}

@Composable
private fun SettingsToggleRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(text = title, style = MaterialTheme.typography.titleSmall, color = colorScheme.onSurface)
            Text(text = subtitle, style = MaterialTheme.typography.bodyMedium, color = colorScheme.onSurfaceVariant)
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange
        )
    }
}
