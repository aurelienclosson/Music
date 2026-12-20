package com.seaow.music.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.media.AudioOutputDevice
import com.seaow.music.media.AudioOutputKind
import com.seaow.music.media.ConnectRemoteDevice
import com.seaow.music.media.SeaowPlayerSnapshot
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.ConnectUiState
import com.seaow.music.ui.components.SeaowIcons

/**
 * Validated **`Appareils`** M3 [ModalBottomSheet] (Espresso × Material 3 Expressive).
 *
 * Non-negotiable layout & audio invariants:
 * 1. **`SORTIE AUDIO`** section first: Bluetooth outputs prioritized ahead of wired headsets and
 *    `Ce téléphone` (`Haut-parleur`). **Zero software volume slider** — Android hardware volume
 *    buttons own `STREAM_MUSIC` 100%.
 * 2. Clean M3 [HorizontalDivider] hairline separator.
 * 3. **`AUTRES APPAREILS`** section second: live Seaow Connect paired devices + pairing code
 *    generator/claimer + Listen Together E2E room controls.
 */
@OptIn(ExperimentalMaterial3Api::class)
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
    val colorScheme = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var pairCodeInput by remember { mutableStateOf("") }
    var togetherCodeInput by remember { mutableStateOf("") }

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
                .navigationBarsPadding()
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 16.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = "Appareils",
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

            // Section 1: SORTIE AUDIO (Bluetooth priority + Haut-parleur; zero software volume slider!)
            Text(
                text = "SORTIE AUDIO",
                style = MaterialTheme.typography.labelMedium,
                color = colorScheme.outline,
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

            HorizontalDivider(
                color = colorScheme.outlineVariant,
                modifier = Modifier.padding(vertical = 20.dp)
            )

            // Section 2: AUTRES APPAREILS (Live Seaow Connect)
            Text(
                text = "AUTRES APPAREILS",
                style = MaterialTheme.typography.labelMedium,
                color = colorScheme.outline,
                modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)
            )

            if (snapshot.remoteDevices.isEmpty()) {
                Card(
                    shape = MaterialTheme.shapes.large,
                    colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainer),
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Text(
                        text = if (connectState.paired) {
                            "Aucun autre appareil en ligne dans votre groupe."
                        } else {
                            "Associez un autre appareil avec un code à 6 caractères ou un lien QR."
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(16.dp)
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
            Card(
                shape = MaterialTheme.shapes.large,
                colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainer),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(14.dp),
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
                            color = colorScheme.onSurface
                        )
                        FilledTonalButton(
                            enabled = !connectState.busy,
                            onClick = onCreatePairingCode,
                            shape = CircleShape,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = colorScheme.primaryContainer,
                                contentColor = colorScheme.onPrimaryContainer
                            ),
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 7.dp)
                        ) {
                            Text(text = "Générer un code", style = MaterialTheme.typography.labelLarge)
                        }
                    }

                    if (!connectState.pairingCode.isNullOrBlank()) {
                        val formatted = connectState.pairingCode.chunked(3).joinToString(" ")
                        Text(
                            text = "Code actif : $formatted",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            color = colorScheme.primary
                        )
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        OutlinedTextField(
                            value = pairCodeInput,
                            onValueChange = { pairCodeInput = it.uppercase() },
                            singleLine = true,
                            shape = MaterialTheme.shapes.medium,
                            placeholder = {
                                Text(
                                    text = "Code 6 caractères (ex: ABC123)",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis
                                )
                            },
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedContainerColor = colorScheme.surfaceContainerHighest,
                                unfocusedContainerColor = colorScheme.surfaceContainerLow,
                                focusedBorderColor = colorScheme.primary,
                                unfocusedBorderColor = colorScheme.outlineVariant,
                                cursorColor = colorScheme.primary
                            ),
                            modifier = Modifier.weight(1f)
                        )
                        Button(
                            enabled = pairCodeInput.isNotBlank() && !connectState.busy,
                            onClick = {
                                onClaimPairingCode(pairCodeInput)
                                pairCodeInput = ""
                            },
                            shape = CircleShape,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = colorScheme.primary,
                                contentColor = colorScheme.onPrimary
                            ),
                            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                            modifier = Modifier.heightIn(min = 48.dp)
                        ) {
                            Text(text = "Lier", style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }

            Spacer(modifier = Modifier.height(14.dp))

            // Section 3: ÉCOUTE PARTAGÉE (Listen Together E2E)
            Text(
                text = "ÉCOUTE PARTAGÉE (CHIF. E2E)",
                style = MaterialTheme.typography.labelMedium,
                color = colorScheme.outline,
                modifier = Modifier.padding(start = 4.dp, bottom = 8.dp)
            )

            Card(
                shape = MaterialTheme.shapes.large,
                colors = CardDefaults.cardColors(containerColor = colorScheme.surfaceContainer),
                modifier = Modifier.fillMaxWidth()
            ) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(14.dp),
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
                                    color = colorScheme.onSurfaceVariant
                                )
                            }
                            FilledTonalButton(
                                onClick = onLeaveTogetherRoom,
                                shape = CircleShape,
                                colors = ButtonDefaults.filledTonalButtonColors(
                                    containerColor = colorScheme.errorContainer,
                                    contentColor = colorScheme.onErrorContainer
                                ),
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp)
                            ) {
                                Text(text = "Quitter", style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    } else {
                        OutlinedTextField(
                            value = togetherCodeInput,
                            onValueChange = { togetherCodeInput = it.uppercase() },
                            singleLine = true,
                            shape = MaterialTheme.shapes.medium,
                            placeholder = {
                                Text(
                                    text = "Code salon (XXXX-XXXXX)",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = colorScheme.onSurfaceVariant
                                )
                            },
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedContainerColor = colorScheme.surfaceContainerHighest,
                                unfocusedContainerColor = colorScheme.surfaceContainerLow,
                                focusedBorderColor = colorScheme.primary,
                                unfocusedBorderColor = colorScheme.outlineVariant,
                                cursorColor = colorScheme.primary
                            ),
                            modifier = Modifier.fillMaxWidth()
                        )
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp)
                        ) {
                            Button(
                                enabled = togetherCodeInput.isNotBlank() && !connectState.busy,
                                onClick = { onStartTogetherRoom(togetherCodeInput, true) },
                                shape = CircleShape,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = colorScheme.primary,
                                    contentColor = colorScheme.onPrimary
                                ),
                                modifier = Modifier.weight(1f).heightIn(min = 44.dp)
                            ) {
                                Text(text = "Héberger", style = MaterialTheme.typography.labelLarge)
                            }
                            FilledTonalButton(
                                enabled = togetherCodeInput.isNotBlank() && !connectState.busy,
                                onClick = { onStartTogetherRoom(togetherCodeInput, false) },
                                shape = CircleShape,
                                colors = ButtonDefaults.filledTonalButtonColors(
                                    containerColor = colorScheme.secondaryContainer,
                                    contentColor = colorScheme.onSecondaryContainer
                                ),
                                modifier = Modifier.weight(1f).heightIn(min = 44.dp)
                            ) {
                                Text(text = "Rejoindre", style = MaterialTheme.typography.labelLarge)
                            }
                        }
                    }
                }
            }

            if (!connectState.error.isNullOrBlank()) {
                Spacer(modifier = Modifier.height(10.dp))
                Text(
                    text = connectState.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.error
                )
            }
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
    val colorScheme = MaterialTheme.colorScheme
    val subtitle = when {
        isRemoteMode -> "Appuyer pour écouter ici"
        output.kind == AudioOutputKind.BLUETOOTH -> "Bluetooth"
        output.kind == AudioOutputKind.WIRED -> "Casque filaire"
        else -> "Haut-parleur"
    }

    Card(
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(
            containerColor = if (isSelected) colorScheme.secondaryContainer else colorScheme.surfaceContainer
        ),
        border = if (isSelected) BorderStroke(1.dp, colorScheme.primary.copy(alpha = 0.55f)) else null,
        modifier = Modifier.fillMaxWidth()
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 62.dp)
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .background(
                        if (isSelected) colorScheme.primaryContainer
                        else colorScheme.surfaceContainerHighest
                    ),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.DeviceGlyph(
                    kind = output.kind.wireKind,
                    size = 18.dp,
                    tint = if (isSelected) colorScheme.onPrimaryContainer else colorScheme.onSurfaceVariant
                )
            }
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = output.name,
                    style = MaterialTheme.typography.titleSmall,
                    color = if (isSelected) colorScheme.onSecondaryContainer else colorScheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = if (isSelected) colorScheme.onSecondaryContainer.copy(alpha = 0.84f)
                    else colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis
                )
            }
            if (isSelected) {
                SeaowIcons.Check(size = 18.dp, tint = colorScheme.primary)
            }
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
    val colorScheme = MaterialTheme.colorScheme

    Card(
        enabled = device.online,
        onClick = onClick,
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(
            containerColor = if (isSelected) colorScheme.secondaryContainer else colorScheme.surfaceContainer
        ),
        border = if (isSelected) BorderStroke(1.dp, colorScheme.primary.copy(alpha = 0.55f)) else null,
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (device.online) 1f else 0.55f)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 62.dp)
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .background(
                        if (isSelected) colorScheme.primaryContainer
                        else colorScheme.surfaceContainerHighest
                    ),
                contentAlignment = Alignment.Center
            ) {
                SeaowIcons.DeviceGlyph(
                    kind = device.platform,
                    size = 18.dp,
                    tint = if (isSelected) colorScheme.onPrimaryContainer else colorScheme.onSurfaceVariant
                )
            }
            Spacer(modifier = Modifier.width(12.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = device.deviceName,
                    style = MaterialTheme.typography.titleSmall,
                    color = if (isSelected) colorScheme.onSecondaryContainer else colorScheme.onSurface,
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
                                else colorScheme.outline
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
                        color = if (isSelected) colorScheme.onSecondaryContainer.copy(alpha = 0.84f)
                        else colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
            }
            if (isSelected) {
                SeaowIcons.Check(size = 18.dp, tint = colorScheme.primary)
            }
        }
    }
}
