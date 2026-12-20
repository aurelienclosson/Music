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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.AuthUiState
import com.seaow.music.ui.components.SeaowEmblem

/**
 * Minimalist native Compose sign-in screen displayed when no Google / YouTube Music session is active.
 *
 * Enforces Seaow design invariants:
 * - Emblem-only branding (zero `"Seaow"` / `"Seaow Music"` text in main chrome).
 * - Full Nocturne & Daylight token parity.
 */
@Composable
fun SignInScreen(
    authState: AuthUiState,
    onStartSignIn: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(palette.background.toComposeColor())
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 28.dp),
        contentAlignment = Alignment.Center
    ) {
        Column(
            modifier = Modifier.widthIn(max = 380.dp).fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(18.dp)
        ) {
            SeaowEmblem(size = 76.dp)

            Text(
                text = "Votre sanctuaire musical",
                style = MaterialTheme.typography.headlineMedium,
                color = palette.inkPrimary.toComposeColor(),
                textAlign = TextAlign.Center
            )

            Text(
                text = "Connectez votre compte Google pour synchroniser votre bibliothèque YouTube Music, vos playlists et vos titres hors ligne.",
                style = MaterialTheme.typography.bodyLarge,
                color = palette.inkSecondary.toComposeColor(),
                textAlign = TextAlign.Center
            )

            if (!authState.errorMessage.isNullOrBlank()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(palette.accentCrimsonSoft.toComposeColor())
                        .border(1.dp, palette.error.toComposeColor().copy(alpha = 0.4f), RoundedCornerShape(16.dp))
                        .padding(horizontal = 16.dp, vertical = 12.dp)
                ) {
                    Text(
                        text = authState.errorMessage,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkPrimary.toComposeColor(),
                        textAlign = TextAlign.Center,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            }

            Spacer(modifier = Modifier.height(6.dp))

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 52.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.playCtaBackground.toComposeColor())
                    .clickable(enabled = !authState.busy, role = Role.Button, onClick = onStartSignIn)
                    .seaowOpticalPillPadding(horizontalDp = 24f, verticalDp = 14f),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically
            ) {
                if (authState.busy) {
                    CircularProgressIndicator(
                        color = palette.playCtaInk.toComposeColor(),
                        strokeWidth = 2.2.dp,
                        modifier = Modifier.size(20.dp)
                    )
                } else {
                    Text(
                        text = "Se connecter avec Google",
                        style = MaterialTheme.typography.labelLarge,
                        color = palette.playCtaInk.toComposeColor()
                    )
                }
            }
        }
    }
}
