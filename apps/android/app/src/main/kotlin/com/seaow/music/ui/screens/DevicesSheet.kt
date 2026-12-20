package com.seaow.music.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.AudioOutputKind
import com.seaow.music.media.ConnectRemoteDevice
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.SeaowTypography
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.ConnectUiState
import com.seaow.music.ui.components.SeaowIcons

/**
 * Validated Penpot Screen 22 (`D22 / N22`) **`Appareils`** bottom sheet (`MobileDevicesSheet.svelte`).
 *
 * Non-negotiable layout & audio invariants:
 * 1. **`SORTIE AUDIO`** section first: Bluetooth outputs prioritized ahead of wired headsets and
 *    `Ce téléphone` (`Haut-parleur`). **Zero software volume slider** — Android hardware volume
 *    buttons own `STREAM_MUSIC` 100%.
 * 2. Clean hairline separator (`1.dp`).
 * 3. **`AUTRES APPAREILS`** section second: live Seaow Connect paired devices + pairing code
 *    generator/claimer + Listen Together E2E room controls.
 */
@Composable
fun DevicesSheet(
    snapshot: SeaowPlayerSnapshot,
    connectState: ConnectUiState,
    onSelectLocalOutput: (String) -> Unit,
    onSelectRemoteDevice: (String) -> Unit,
    onCreatePairingCode: () -> Unit,
    onClaimPairingCode: (String) -> Unit,
    onStartTogetherRoom: (code: String, asLeader: Boolean) -> Unit,
    onLeaveTogetherRoom: () -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val sheetShape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    var pairCodeInput by remember { mutableStateOf("") }
    var togetherCodeInput by remember { mutableStateOf("") }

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
                .navigationBarsPadding()
        ) {
            Box(
                modifier = Modifier
                    .align(Alignment.CenterHorizontally)
                    .padding(bottom = 12.dp)
                    .width(40.dp)
                    .height(4.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.inkMuted.toComposeColor().copy(alpha = 0.35f))
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 18.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "Appareils",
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

            // Section 1: SORTIE AUDIO (Bluetooth priority + Haut-parleur; zero software volume slider!)
            Text(
                text = "SORTIE AUDIO",
                style = MaterialTheme.typography.labelMedium,
                color = palette.inkMuted.toComposeColor(),
                modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)
            )

            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                snapshot.sortedAudioOutputs.forEach { output ->
                    val isSelected = !snapshot.isRemoteConnectActive && output.active
                    LocalAudioOutputRow(
                        output = output,
                        isSelected = isSelected,
                        isRemoteMode = snapshot.isRemoteConnectActive,
                        onClick = { onSelectLocalOutput(output.id) }
                    )
                }
            }

            Box(
                modifier = Modifier
                    .padding(vertical = 20.dp)
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(palette.borderHairline.toComposeColor())
            )

            // Section 2: AUTRES APPAREILS (Live Seaow Connect)
            Text(
                text = "AUTRES APPAREILS",
                style = MaterialTheme.typography.labelMedium,
                color = palette.inkMuted.toComposeColor(),
                modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)
            )

            if (snapshot.remoteDevices.isEmpty()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(palette.surfaceContainerLow.toComposeColor())
                        .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(20.dp))
                        .padding(16.dp)
                ) {
                    Text(
                        text = if (connectState.paired) {
                            "Aucun autre appareil en ligne dans votre groupe."
                        } else {
                            "Associez un autre appareil avec un code à 6 caractères ou un lien QR."
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor()
                    )
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    snapshot.remoteDevices.forEach { device ->
                        val isRemoteSelected = snapshot.activeRemoteDeviceId == device.deviceId && device.online
                        RemoteConnectDeviceRow(
                            device = device,
                            isSelected = isRemoteSelected,
                            onClick = { if (device.online) onSelectRemoteDevice(device.deviceId) }
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            // Pairing controls
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(18.dp))
                    .background(palette.surfaceContainerLow.toComposeColor())
                    .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(18.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Text(
                        text = "Associer un appareil",
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.inkPrimary.toComposeColor()
                    )
                    Box(
                        modifier = Modifier
                            .heightIn(min = 38.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.accentCrimsonSoft.toComposeColor())
                            .clickable(enabled = !connectState.busy, role = Role.Button, onClick = onCreatePairingCode)
                            .seaowOpticalPillPadding(horizontalDp = 12f, verticalDp = 7f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Générer un code",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.accentCrimson.toComposeColor()
                        )
                    }
                }

                if (!connectState.pairingCode.isNullOrBlank()) {
                    val formatted = connectState.pairingCode.chunked(3).joinToString(" ")
                    Text(
                        text = "Code actif : $formatted",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                        color = palette.accentCrimson.toComposeColor()
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 42.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        if (pairCodeInput.isEmpty()) {
                            Text(
                                text = "Code 6 caractères (ex: ABC123)",
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkMuted.toComposeColor()
                            )
                        }
                        BasicTextField(
                            value = pairCodeInput,
                            onValueChange = { pairCodeInput = it.uppercase() },
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                            cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                    Box(
                        modifier = Modifier
                            .heightIn(min = 42.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.inkPrimary.toComposeColor())
                            .clickable(enabled = pairCodeInput.isNotBlank() && !connectState.busy, role = Role.Button) {
                                onClaimPairingCode(pairCodeInput)
                                pairCodeInput = ""
                            }
                            .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 9f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Lier",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.background.toComposeColor()
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            // Section 3: ÉCOUTE PARTAGÉE (Listen Together E2E)
            Text(
                text = "ÉCOUTE PARTAGÉE (CHIF. E2E)",
                style = MaterialTheme.typography.labelMedium,
                color = palette.inkMuted.toComposeColor(),
                modifier = Modifier.padding(start = 4.dp, bottom = 8.dp)
            )

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(18.dp))
                    .background(palette.surfaceContainerLow.toComposeColor())
                    .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(18.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                if (connectState.togetherConnected) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = "Salon ${connectState.togetherRoomCode ?: ""}",
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.accentSuccess.toComposeColor()
                            )
                            Text(
                                text = "AES-256-GCM · ${connectState.togetherPeers.size + 1} participants",
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkSecondary.toComposeColor()
                            )
                        }
                        Box(
                            modifier = Modifier
                                .heightIn(min = 38.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainerHigh.toComposeColor())
                                .clickable(role = Role.Button, onClick = onLeaveTogetherRoom)
                                .seaowOpticalPillPadding(horizontalDp = 14f, verticalDp = 8f),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Quitter",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.error.toComposeColor()
                            )
                        }
                    }
                } else {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 42.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        if (togetherCodeInput.isEmpty()) {
                            Text(
                                text = "Code salon (XXXX-XXXXX)",
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkMuted.toComposeColor()
                            )
                        }
                        BasicTextField(
                            value = togetherCodeInput,
                            onValueChange = { togetherCodeInput = it.uppercase() },
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                            cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.accentCrimson.toComposeColor())
                                .clickable(enabled = togetherCodeInput.isNotBlank() && !connectState.busy, role = Role.Button) {
                                    onStartTogetherRoom(togetherCodeInput, true)
                                }
                                .padding(vertical = 9.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Héberger",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.onAccentCrimson.toComposeColor()
                            )
                        }
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .heightIn(min = 40.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(palette.surfaceContainerHigh.toComposeColor())
                                .clickable(enabled = togetherCodeInput.isNotBlank() && !connectState.busy, role = Role.Button) {
                                    onStartTogetherRoom(togetherCodeInput, false)
                                }
                                .padding(vertical = 9.dp),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                text = "Rejoindre",
                                style = MaterialTheme.typography.labelLarge,
                                color = palette.inkPrimary.toComposeColor()
                            )
                        }
                    }
                }
            }

            if (!connectState.error.isNullOrBlank()) {
                Spacer(modifier = Modifier.height(10.dp))
                Text(
                    text = connectState.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.error.toComposeColor()
                )
            }

            Spacer(modifier = Modifier.height(12.dp))
        }
    }
}

@Composable
private fun LocalAudioOutputRow(
    output: AudioOutputDevice,
    isSelected: Boolean,
    isRemoteMode: Boolean,
    onClick: () -> Unit
) {
    val palette = SeaowTheme.palette
    val rowShape = RoundedCornerShape(20.dp)
    val borderColor = if (isSelected) palette.accentCrimson.toComposeColor().copy(alpha = 0.45f)
    else palette.borderHairline.toComposeColor()
    val surfaceColor = if (isSelected) palette.surfaceContainer.toComposeColor()
    else palette.surfaceContainerLow.toComposeColor()
    val subtitle = when {
        isRemoteMode -> "Appuyer pour écouter ici"
        output.kind == AudioOutputKind.BLUETOOTH -> "Bluetooth"
        output.kind == AudioOutputKind.WIRED -> "Casque filaire"
        else -> "Haut-parleur"
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 62.dp)
            .clip(rowShape)
            .background(surfaceColor)
            .border(1.dp, borderColor, rowShape)
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(
                    if (isSelected) palette.accentCrimsonSoft.toComposeColor()
                    else palette.surfaceContainerHigh.toComposeColor()
                ),
            contentAlignment = Alignment.Center
        ) {
            SeaowIcons.DeviceGlyph(
                kind = output.kind.wireKind,
                size = 18.dp,
                tint = if (isSelected) palette.accentCrimson.toComposeColor()
                else palette.inkSecondary.toComposeColor()
            )
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = output.name,
                style = MaterialTheme.typography.titleSmall,
                color = if (isSelected) palette.accentCrimson.toComposeColor() else palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = palette.inkSecondary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
        }
        if (isSelected) {
            SeaowIcons.Check(size = 18.dp, tint = palette.accentCrimson.toComposeColor())
        }
    }
}

@Composable
private fun RemoteConnectDeviceRow(
    device: ConnectRemoteDevice,
    isSelected: Boolean,
    onClick: () -> Unit
) {
    val palette = SeaowTheme.palette
    val rowShape = RoundedCornerShape(20.dp)
    val borderColor = if (isSelected) palette.accentCrimson.toComposeColor().copy(alpha = 0.45f)
    else palette.borderHairline.toComposeColor()

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 62.dp)
            .alpha(if (device.online) 1f else 0.55f)
            .clip(rowShape)
            .background(palette.surfaceContainerLow.toComposeColor())
            .border(1.dp, borderColor, rowShape)
            .clickable(enabled = device.online, role = Role.Button, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(
                    if (isSelected) palette.accentCrimsonSoft.toComposeColor()
                    else palette.surfaceContainerHigh.toComposeColor()
                ),
            contentAlignment = Alignment.Center
        ) {
            SeaowIcons.DeviceGlyph(
                kind = device.platform,
                size = 18.dp,
                tint = if (isSelected) palette.accentCrimson.toComposeColor()
                else palette.inkSecondary.toComposeColor()
            )
        }
        Spacer(modifier = Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = device.deviceName,
                style = MaterialTheme.typography.titleSmall,
                color = if (isSelected) palette.accentCrimson.toComposeColor() else palette.inkPrimary.toComposeColor(),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis
            )
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                Box(
                    modifier = Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(
                            if (device.online) palette.accentSuccess.toComposeColor()
                            else palette.inkMuted.toComposeColor()
                        )
                )
                val statusLabel = when {
                    isSelected && device.outputName.isNotBlank() -> "Lecture sur ${device.outputName}"
                    isSelected -> "En écoute à distance"
                    device.online -> "En ligne · Appuyer pour transférer"
                    else -> "Hors ligne"
                }
                Text(
                    text = statusLabel,
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.inkSecondary.toComposeColor(),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
        }
        if (isSelected) {
            SeaowIcons.Check(size = 18.dp, tint = palette.accentCrimson.toComposeColor())
        }
    }
}
