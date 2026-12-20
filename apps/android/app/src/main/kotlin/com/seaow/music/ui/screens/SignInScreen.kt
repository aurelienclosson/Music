package com.seaow.music.ui.screens

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.seaow.music.theme.SeaowInterFontFamily
import com.seaow.music.ui.AuthUiState
import com.seaow.music.ui.components.SeaowEmblem
import com.seaow.music.ui.components.SeaowIcons

/**
 * Minimalist frameless 22h sign-in screen (1:1 `LoginPage.svelte` + Espresso/Crema M3 tokens).
 *
 * - Full-screen frameless `colorScheme.background` (`#161210` Espresso / `#FFF8F4` Crema) with
 *   subtle warm top-center radial ambient glow (`primary @ 0.18f`), zero `ElevatedCard` box.
 * - Centered `72.dp` `RoundedCornerShape(22.dp)` tonal emblem badge (`SeaowEmblem`, zero `"Seaow"`
 *   text in main chrome).
 * - Bold `"Connectez-vous pour écouter"` headline, concise 2-line subtitle, and ONE single
 *   `CircleShape` (`Full`) M3 `Button` (`height = 52.dp`, `maxWidth = 300.dp`)
 *   `"Se connecter avec Google"`.
 */
@Composable
fun SignInScreen(
    authState: AuthUiState,
    onStartSignIn: () -> Unit,
    modifier: Modifier = Modifier
) {
    val colorScheme = MaterialTheme.colorScheme
    val ambientGlowColor = colorScheme.primary.copy(alpha = 0.18f)

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(colorScheme.background),
        contentAlignment = Alignment.Center
    ) {
        // Subtle warm top-center radial ambient glow directly on the frameless canvas
        Canvas(modifier = Modifier.fillMaxSize()) {
            val radius = (size.width * 0.92f).coerceAtLeast(1f)
            drawCircle(
                brush = Brush.radialGradient(
                    colors = listOf(ambientGlowColor, Color.Transparent),
                    center = Offset(size.width * 0.5f, -size.height * 0.04f),
                    radius = radius
                ),
                radius = radius,
                center = Offset(size.width * 0.5f, -size.height * 0.04f)
            )
        }

        Column(
            modifier = Modifier
                .widthIn(max = 420.dp)
                .fillMaxWidth()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 28.dp, vertical = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Surface(
                modifier = Modifier.size(72.dp),
                shape = RoundedCornerShape(22.dp),
                color = colorScheme.primary.copy(alpha = 0.14f),
                border = BorderStroke(1.dp, colorScheme.primary.copy(alpha = 0.28f))
            ) {
                Box(contentAlignment = Alignment.Center, modifier = Modifier.fillMaxSize()) {
                    SeaowEmblem(
                        size = 46.dp,
                        containerColor = Color.Transparent
                    )
                }
            }

            Spacer(modifier = Modifier.height(24.dp))

            Text(
                text = "Connectez-vous pour écouter",
                fontFamily = SeaowInterFontFamily,
                fontSize = 30.sp,
                lineHeight = 36.sp,
                fontWeight = FontWeight.ExtraBold,
                letterSpacing = (-0.03).em,
                color = colorScheme.onSurface,
                textAlign = TextAlign.Center
            )

            Spacer(modifier = Modifier.height(10.dp))

            Text(
                text = "Retrouvez votre bibliothèque YouTube Music, vos playlists et votre écoute hors-ligne chiffrée.",
                style = MaterialTheme.typography.bodyLarge,
                color = colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                maxLines = 2,
                modifier = Modifier.widthIn(max = 356.dp)
            )

            if (!authState.errorMessage.isNullOrBlank()) {
                Spacer(modifier = Modifier.height(20.dp))
                Surface(
                    modifier = Modifier.widthIn(max = 356.dp).fillMaxWidth(),
                    shape = RoundedCornerShape(14.dp),
                    color = colorScheme.errorContainer.copy(alpha = 0.85f),
                    border = BorderStroke(1.dp, colorScheme.error.copy(alpha = 0.32f))
                ) {
                    Text(
                        text = authState.errorMessage,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colorScheme.onErrorContainer,
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 10.dp)
                    )
                }
            }

            Spacer(modifier = Modifier.height(32.dp))

            Button(
                enabled = !authState.busy,
                onClick = onStartSignIn,
                shape = CircleShape,
                colors = ButtonDefaults.buttonColors(
                    containerColor = colorScheme.primary,
                    contentColor = colorScheme.onPrimary
                ),
                contentPadding = PaddingValues(horizontal = 24.dp, vertical = 12.dp),
                modifier = Modifier
                    .widthIn(max = 300.dp)
                    .fillMaxWidth()
                    .height(52.dp)
            ) {
                if (authState.busy) {
                    CircularProgressIndicator(
                        color = colorScheme.onPrimary,
                        strokeWidth = 2.2.dp,
                        modifier = Modifier.size(18.dp)
                    )
                    Spacer(modifier = Modifier.width(10.dp))
                    Text(
                        text = "Connexion en cours…",
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.Bold
                    )
                } else {
                    SeaowIcons.Login(size = 18.dp, tint = colorScheme.onPrimary)
                    Spacer(modifier = Modifier.width(10.dp))
                    Text(
                        text = "Se connecter avec Google",
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.Bold
                    )
                }
            }
        }
    }
}
