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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.seaow.music.theme.SeaowTheme
import com.seaow.music.theme.seaowOpticalPillPadding
import com.seaow.music.theme.toComposeColor
import com.seaow.music.ui.PlaylistPickerUiState
import com.seaow.music.ui.components.SeaowIcons

/**
 * Native Compose Playlist Picker sheet (`≣+` / `≣✓`) wired to live `playlistsForJson`,
 * `playlistEdit`, and inline playlist creation (`playlistCreate`).
 */
@Composable
fun PlaylistPickerSheet(
    state: PlaylistPickerUiState,
    onToggleChoice: (playlistId: String, currentlyContains: Boolean) -> Unit,
    onCreatePlaylistAndAdd: (title: String) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier
) {
    val palette = SeaowTheme.palette
    val sheetShape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    var showCreateField by remember { mutableStateOf(false) }
    var newTitle by remember { mutableStateOf("") }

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
                .padding(horizontal = 20.dp, vertical = 14.dp)
                .navigationBarsPadding(),
            verticalArrangement = Arrangement.spacedBy(12.dp)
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
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Ajouter à une playlist",
                        style = MaterialTheme.typography.headlineSmall,
                        color = palette.inkPrimary.toComposeColor()
                    )
                    Text(
                        text = state.track.title,
                        style = MaterialTheme.typography.bodyMedium,
                        color = palette.inkSecondary.toComposeColor(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button, onClick = onDismiss),
                    contentAlignment = Alignment.Center
                ) {
                    SeaowIcons.Close(size = 16.dp)
                }
            }

            if (showCreateField) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(palette.surfaceContainer.toComposeColor())
                            .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(14.dp))
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        contentAlignment = Alignment.CenterStart
                    ) {
                        if (newTitle.isEmpty()) {
                            Text(
                                text = "Nom de la playlist…",
                                style = MaterialTheme.typography.bodyMedium,
                                color = palette.inkMuted.toComposeColor()
                            )
                        }
                        BasicTextField(
                            value = newTitle,
                            onValueChange = { newTitle = it },
                            singleLine = true,
                            textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.inkPrimary.toComposeColor()),
                            cursorBrush = SolidColor(palette.accentCrimson.toComposeColor()),
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                    Box(
                        modifier = Modifier
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(palette.accentCrimson.toComposeColor())
                            .clickable(enabled = newTitle.isNotBlank(), role = Role.Button) {
                                val title = newTitle.trim()
                                newTitle = ""
                                showCreateField = false
                                onCreatePlaylistAndAdd(title)
                            }
                            .seaowOpticalPillPadding(horizontalDp = 16f, verticalDp = 10f),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            text = "Créer",
                            style = MaterialTheme.typography.labelLarge,
                            color = palette.onAccentCrimson.toComposeColor()
                        )
                    }
                }
            } else {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(min = 46.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(palette.surfaceContainer.toComposeColor())
                        .clickable(role = Role.Button) { showCreateField = true }
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Text(
                        text = "+",
                        style = MaterialTheme.typography.titleMedium,
                        color = palette.accentCrimson.toComposeColor()
                    )
                    Text(
                        text = "Nouvelle playlist",
                        style = MaterialTheme.typography.titleSmall,
                        color = palette.inkPrimary.toComposeColor()
                    )
                }
            }

            if (state.loading) {
                Box(modifier = Modifier.fillMaxWidth().padding(28.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = palette.accentCrimson.toComposeColor())
                }
            } else if (!state.error.isNullOrBlank() && state.choices.isEmpty()) {
                Text(
                    text = state.error,
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.error.toComposeColor()
                )
            } else if (state.choices.isEmpty()) {
                Text(
                    text = "Aucune playlist disponible sur ce compte.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = palette.inkSecondary.toComposeColor()
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 320.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp)
                ) {
                    items(items = state.choices, key = { it.id }) { choice ->
                        val busy = state.mutatingPlaylistId == choice.id
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 52.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(palette.surfaceContainerLow.toComposeColor())
                                .border(1.dp, palette.borderHairline.toComposeColor(), RoundedCornerShape(14.dp))
                                .clickable(enabled = !busy, role = Role.Checkbox) {
                                    onToggleChoice(choice.id, choice.contains)
                                }
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween
                        ) {
                            Text(
                                text = choice.title,
                                style = MaterialTheme.typography.titleSmall,
                                color = palette.inkPrimary.toComposeColor(),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f)
                            )
                            Spacer(modifier = Modifier.width(12.dp))
                            if (busy) {
                                CircularProgressIndicator(
                                    color = palette.accentCrimson.toComposeColor(),
                                    strokeWidth = 2.dp,
                                    modifier = Modifier.size(18.dp)
                                )
                            } else if (choice.contains) {
                                SeaowIcons.PlaylistDone(size = 20.dp)
                            } else {
                                SeaowIcons.ListPlus(size = 20.dp)
                            }
                        }
                    }
                }
            }
        }
    }
}
