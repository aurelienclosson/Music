package com.seaow.music.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.seaow.music.ui.LastFmUiState

@Composable
internal fun SettingsLastFmSection(
    isEn: Boolean,
    lastFmState: LastFmUiState,
    onSignIn: (String, String) -> Unit,
    onSignOut: () -> Unit
) {
    val colorScheme = MaterialTheme.colorScheme
    var lfmUser by remember { mutableStateOf("") }
    var lfmPass by remember { mutableStateOf("") }

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            text = "Last.fm",
            style = MaterialTheme.typography.titleSmall,
            color = colorScheme.onSurface
        )
        if (lastFmState.connected) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    text = if (isEn) {
                        "Signed in as ${lastFmState.username.orEmpty()}"
                    } else {
                        "Connecté en tant que ${lastFmState.username.orEmpty()}"
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.onSurfaceVariant
                )
                TextButton(onClick = onSignOut) {
                    Text(
                        text = if (isEn) "Sign out" else "Déconnexion",
                        color = colorScheme.primary
                    )
                }
            }
        } else {
            OutlinedTextField(
                value = lfmUser,
                onValueChange = { lfmUser = it },
                singleLine = true,
                shape = MaterialTheme.shapes.medium,
                placeholder = {
                    Text(if (isEn) "Last.fm username" else "Nom d'utilisateur Last.fm")
                },
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = colorScheme.primary,
                    unfocusedBorderColor = colorScheme.outlineVariant
                ),
                modifier = Modifier.fillMaxWidth()
            )
            OutlinedTextField(
                value = lfmPass,
                onValueChange = { lfmPass = it },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                shape = MaterialTheme.shapes.medium,
                placeholder = {
                    Text(if (isEn) "Password" else "Mot de passe")
                },
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = colorScheme.primary,
                    unfocusedBorderColor = colorScheme.outlineVariant
                ),
                modifier = Modifier.fillMaxWidth()
            )
            if (!lastFmState.error.isNullOrBlank()) {
                Text(
                    text = lastFmState.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colorScheme.error
                )
            }
            FilledTonalButton(
                enabled = !lastFmState.busy && lfmUser.isNotBlank() && lfmPass.isNotBlank(),
                onClick = {
                    val u = lfmUser.trim()
                    val p = lfmPass
                    lfmPass = ""
                    onSignIn(u, p)
                },
                shape = CircleShape
            ) {
                Text(
                    text = if (lastFmState.busy) {
                        if (isEn) "Signing in…" else "Connexion…"
                    } else {
                        if (isEn) "Sign in" else "Se connecter"
                    }
                )
            }
        }
    }
}

@Composable
internal fun UpdatePillButton(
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
internal fun SettingsCardSection(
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
internal fun SettingsToggleRow(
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
