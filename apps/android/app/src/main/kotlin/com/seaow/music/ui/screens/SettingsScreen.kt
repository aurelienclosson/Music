package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.AndroidDistributionPolicy
import com.seaow.music.bridge.FfiEqPresetId
import com.seaow.music.bridge.FfiStreamQuality
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowThemeMode
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.components.SeaowIcons
import java.util.Locale

/**
 * Validated Penpot Screen D06 / N06 **`Paramètres`** bottom sheet (`MobileSettingsView.svelte`).
 *
 * Covers:
 * - **Account**: Google / YouTube Music session status and sign-out action (with `.seao` v2 atomic purge).
 * - **Appearance**: Live selector for `Seaow Nocturne`, `Seaow Daylight`, and `Système`.
 * - **Audio & 10-Band EQ**: Preset chips (`Plat`, `Basses`, `Aigus`, `Voix`), 10 octave band sliders
 *   (`31 Hz .. 16 kHz`, `[-12, +12]` dB) synced via `SeaowCoreBridge`, `-14 LUFS` normalization,
 *   equal-power crossfade (`1–12 s`), and streaming quality (`Basse`, `Normale`, `Haute`).
 * - **Offline Storage**: `Seaow/Music/offline` Scoped Storage path & `.seao` v2 ChaCha20-Poly1305 summary.
 * - **Seaow Logs & Updates**: `direct` vs `store` distribution awareness via [AndroidDistributionPolicy].
 *
 * Non-negotiable Seaow invariant: **zero AI UI & zero user API key input fields**.
 */
@Composable
fun SettingsScreen(
    accountName: String,
    accountEmail: String,
    themeMode: SeaowThemeMode,
    snapshot: SeaowPlayerSnapshot,
    offlineDirectoryPath: String,
    offlineTrackCount: Int,
    appVersionName: String,
    distributionFlavor: String,
    isStoreManaged: Boolean,
    storeDisplayName: String,
    logsEntries: List<String>,
    onSelectThemeMode: (SeaowThemeMode) -> Unit,
    onSelectEqPreset: (FfiEqPresetId) -> Unit,
    onChangeEqBandGain: (Int, Double) -> Unit,
    onToggleNormalization: (Boolean) -> Unit,
    onToggleCrossfade: (Boolean) -> Unit,
    onSelectStreamQuality: (FfiStreamQuality) -> Unit,
    onClearOfflineStorage: () -> Unit,
    onSignOut: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val sheetShape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    var eqExpanded by rememberSaveable { mutableStateOf(false) }
    var logsExpanded by rememberSaveable { mutableStateOf(false) }

    val distributionSummary = if (isStoreManaged) {
        val storeLabel = storeDisplayName.ifBlank { "App Store" }
        "Canal Store ($storeLabel) · Bundles UI OTA signés Minisign"
    } else {
        val normalized = AndroidDistributionPolicy.normalizeFlavor(distributionFlavor)
        "Canal Direct ($normalized) · APK signé v2+v3 & Bundles UI OTA Minisign"
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.modalScrim.toComposeColor())
            .clickable(onClick = onDismiss),
        contentAlignment = Alignment.BottomCenter
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 480.dp)
                .fillMaxWidth()
                .clip(sheetShape)
                .background(palette.surfaceElevated.toComposeColor())
                .border(1.dp, palette.borderHairline.toComposeColor(), sheetShape)
                .clickable(enabled = false) {}
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 12.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(16.dp)
        ) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .width(40.dp)
                    .height(4.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.inkMuted.toComposeColor().copy(alpha = 0.35f))
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "Paramètres",
                    style = MaterialTheme.typography.headlineSmall,
                    color = palette.inkPrimary.toComposeColor()
                )
                Box(
                    modifier = Modifier
                        .sizeIn(
                            minWidth = SeaowTypography.MIN_TOUCH_TARGET_DP.dp,
                            minHeight = SeaowTypography.MIN_TOUCH_TARGET_DP.dp
                        )
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onDismiss),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Close(size = 16.dp)
                }
            }

            // 1. Account Card
            SettingsCardSection(eyebrow = "COMPTE") {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.weight(1f)
                    ) {
                        Box(
                            modifier = Modifier
                                .size(44.dp)
                                .clip(CircleShape)
                                .background(palette.accentCrimsonSoft.toComposeColor()),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = accountName.take(1).ifBlank { "S" }.uppercase(Locale.ROOT),
                                style = MaterialTheme.typography.titleMedium,
                                color = palette.accentCrimson.toComposeColor()
                            )
                        }
                        Spacer(modifier = Modifier.width(12.dp))
                        Column {
                            Text(
                                text = accountName,
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.inkPrimary.toComposeColor(),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                            Text(
                                text = accountEmail,
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkSecondary.toComposeColor(),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis
                            )
                        }
                    }

                    Box(
                        modifier = Modifier
                            .heightIn(min = 40.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.surfaceContainerHigh.toComposeColor())
                            .clickable(role = Role.Button, onClick = onSignOut)
                            .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Déconnexion",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.error.toComposeColor()
                        )
                    }
                }
            }

            // 2. Appearance (Seaow Nocturne / Seaow Daylight / System)
            SettingsCardSection(eyebrow = "APPARENCE") {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    listOf(
                        SeaowThemeMode.NOCTURNE to "Nocturne",
                        SeaowThemeMode.DAYLIGHT to "Daylight",
                        SeaowThemeMode.SYSTEM to "Système"
                    ).forEach { (mode, label) ->
                        val selected = themeMode == mode
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .heightIn(min = 42.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(
                                    if (selected) palette.accentCrimson.toComposeColor()
                                    else palette.surfaceContainerHigh.toComposeColor()
                                )
                                .clickable(role = Role.RadioButton) { onSelectThemeMode(mode) }
                                .padding(vertical = 10.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge,
                                color = if (selected) palette.onAccentCrimson.toComposeColor()
                                else palette.inkPrimary.toComposeColor()
                            )
                        }
                    }
                }
            }

            // 3. Audio & 10-Band Equalizer
            SettingsCardSection(eyebrow = "AUDIO & ÉGALISEUR 10 BANDES") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        listOf(
                            FfiStreamQuality.LOW to "Basse",
                            FfiStreamQuality.NORMAL to "Normale",
                            FfiStreamQuality.HIGH to "Haute"
                        ).forEach { (q, label) ->
                            val selected = snapshot.audioSettings.quality == q
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .heightIn(min = 40.dp)
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(
                                        if (selected) palette.inkPrimary.toComposeColor()
                                        else palette.surfaceContainerHigh.toComposeColor()
                                    )
                                    .clickable(role = Role.RadioButton) { onSelectStreamQuality(q) }
                                    .padding(vertical = 8.dp),
                                contentAlignment = Alignment.Center
                            ) {
                                Text(
                                    text = label,
                                    style = MaterialTheme.typography.labelLarge,
                                    color = if (selected) palette.background.toComposeColor()
                                    else palette.inkPrimary.toComposeColor()
                                )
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

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        listOf(
                            FfiEqPresetId.FLAT to "Plat",
                            FfiEqPresetId.BASS to "Basses",
                            FfiEqPresetId.TREBLE to "Aigus",
                            FfiEqPresetId.VOCAL to "Voix"
                        ).forEach { (preset, label) ->
                            val active = snapshot.activePresetId == preset
                            Box(
                                modifier = Modifier
                                    .heightIn(min = 40.dp)
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(
                                        if (active) palette.accentCrimsonSoft.toComposeColor()
                                        else palette.surfaceContainerHigh.toComposeColor()
                                    )
                                    .border(
                                        1.dp,
                                        if (active) palette.accentCrimson.toComposeColor()
                                        else palette.borderHairline.toComposeColor(),
                                        RoundedCornerShape(999.dp)
                                    )
                                    .clickable(role = Role.Button) { onSelectEqPreset(preset) }
                                    .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                                contentAlignment = Alignment.Center
                            ) {
                                Text(
                                    text = label,
                                    style = MaterialTheme.typography.labelLarge,
                                    color = if (active) palette.accentCrimson.toComposeColor()
                                    else palette.inkPrimary.toComposeColor()
                                )
                            }
                        }

                        Box(
                            modifier = Modifier
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainerHigh.toComposeColor())
                                .clickable(role = Role.Button) { eqExpanded = !eqExpanded }
                                .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = if (eqExpanded) "Masquer bandes" else "10 bandes",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.inkPrimary.toComposeColor()
                            )
                        }
                    }

                    if (eqExpanded) {
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            snapshot.eqBands.forEach { band ->
                                val freqLabel = if (band.centerHz >= 1000u) {
                                    "${band.centerHz / 1000u} kHz"
                                } else {
                                    "${band.centerHz} Hz"
                                }
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    verticalAlignment = Alignment.CenterVertically
                                ) {
                                    Text(
                                        text = freqLabel,
                                        style = MaterialTheme.typography.bodyMedium,
                                        color = palette.inkSecondary.toComposeColor(),
                                        modifier = Modifier.width(56.dp)
                                    )
                                    Slider(
                                        value = band.gainDb.toFloat(),
                                        onValueChange = { nextVal ->
                                            onChangeEqBandGain(band.index.toInt(), nextVal.toDouble())
                                        },
                                        valueRange = -12f..12f,
                                        colors = SliderDefaults.colors(
                                            thumbColor = palette.accentCrimson.toComposeColor(),
                                            activeTrackColor = palette.accentCrimson.toComposeColor(),
                                            inactiveTrackColor = palette.waveTrack.toComposeColor()
                                        ),
                                        modifier = Modifier.weight(1f)
                                    )
                                    Text(
                                        text = String.format(Locale.ROOT, "%+.1f dB", band.gainDb),
                                        style = MaterialTheme.typography.bodyMedium,
                                        fontWeight = FontWeight.Medium,
                                        color = palette.inkPrimary.toComposeColor(),
                                        modifier = Modifier.width(62.dp)
                                    )
                                }
                            }
                        }
                    }
                }
            }

            // 4. Offline Storage (`Seaow/Music`)
            SettingsCardSection(eyebrow = "STOCKAGE HORS LIGNE (.SEAO V2)") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        SeaowIcons.DownloadDone(size = 18.dp)
                        Text(
                            text = "$offlineTrackCount titres chiffrés (ChaCha20-Poly1305 · 64 Kio)",
                            style = MaterialTheme.typography.titleSmall,
                            color = palette.inkPrimary.toComposeColor()
                        )
                    }
                    Text(
                        text = offlineDirectoryPath,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor(),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    if (offlineTrackCount > 0) {
                        Box(
                            modifier = Modifier
                                .heightIn(min = 42.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainerHigh.toComposeColor())
                                .clickable(role = Role.Button, onClick = onClearOfflineStorage)
                                .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 9f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Vider les téléchargements hors ligne",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.error.toComposeColor()
                            )
                        }
                    }
                }
            }

            // 5. Updates & Seaow Logs (direct vs store aware via AndroidDistributionPolicy)
            SettingsCardSection(eyebrow = "MISES À JOUR & JOURNAUX SEAOW") {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .clickable(role = Role.Button) { logsExpanded = !logsExpanded }
                            .padding(vertical = 4.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Seaow Music v$appVersionName",
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.inkPrimary.toComposeColor()
                            )
                            Text(
                                text = distributionSummary,
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkSecondary.toComposeColor()
                            )
                        }
                        Text(
                            text = if (logsExpanded) "Masquer" else "Journaux",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.accentCrimson.toComposeColor()
                        )
                    }

                    if (logsExpanded) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(14.dp))
                                .background(palette.background.toComposeColor())
                                .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(14.dp))
                                .padding(12.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp)
                        ) {
                            val entries = logsEntries.ifEmpty {
                                listOf("[seaow::core] UniFFI bridge ready", "[seaow::media3] Hardware STREAM_MUSIC active")
                            }
                            entries.takeLast(8).forEach { entry ->
                                Text(
                                    text = entry,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = palette.inkSecondary.toComposeColor()
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsCardSection(
    eyebrow: String,
    content: @Composable () -> Unit
) {
    val palette = SeaowTheme.palette
    val shape = RoundedCornerShape(20.dp)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = eyebrow,
            style = MaterialTheme.typography.labelMedium,
            color = palette.inkMuted.toComposeColor(),
            modifier = Modifier.padding(start = 4.dp)
        )
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(palette.surfaceContainerLow.toComposeColor())
                .border(1.dp, palette.borderHairline.toComposeColor(), shape)
                .padding(14.dp)
        ) {
            content()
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
    val palette = SeaowTheme.palette
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                color = palette.inkPrimary.toComposeColor()
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkSecondary.toComposeColor()
            )
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = palette.onAccentCrimson.toComposeColor(),
                checkedTrackColor = palette.accentCrimson.toComposeColor(),
                uncheckedThumbColor = palette.inkSecondary.toComposeColor(),
                uncheckedTrackColor = palette.surfaceContainerHigh.toComposeColor()
            )
        )
    }
}
