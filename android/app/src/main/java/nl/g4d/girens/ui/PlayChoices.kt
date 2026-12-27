package nl.g4d.girens.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.PlayChoice

/** What is chosen in one of the sheets of [PlayChoices]. */
private enum class Chooses { VERSION, AUDIO, SUBTITLES }

/**
 * What a film or an episode plays with, chosen before it starts: which of
 * its files, which sound and which subtitles. Each is a chip that opens a
 * list to choose from. Where there is one file or one sound it is told as
 * well, so that its quality shows, as a line that is no chip: nothing can be
 * done with it.
 */
@OptIn(ExperimentalLayoutApi::class, ExperimentalMaterial3Api::class)
@Composable
fun PlayChoices(model: AppModel, item: Item, modifier: Modifier = Modifier) {
    if (item.kind != Kind.MOVIE && item.kind != Kind.EPISODE && item.kind != Kind.CLIP) return
    // Asked again after each choice, and when the player chose: what plays
    // of this item is chosen there as well.
    var asked by remember(item.id) { mutableIntStateOf(0) }
    val playing = model.player?.takeIf { it.current?.id == item.id }
    val versions by produceState<List<PlayChoice>>(emptyList(), item.id, asked, playing) {
        value = try {
            Core.bridge.playChoices(item.id)
        } catch (err: BridgeException) {
            value
        }
    }
    val version = versions.firstOrNull { it.selected } ?: versions.firstOrNull() ?: return
    val audio = version.audioStreams
    val subtitles = version.subtitleStreams
    var open by remember(item.id) { mutableStateOf<Chooses?>(null) }
    fun choose(change: suspend () -> Unit) {
        open = null
        model.act {
            change()
            asked++
        }
    }

    FlowRow(
        modifier,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val versionName = stringResource(R.string.video_version)
        PlayChoiceChip(R.drawable.ic_movie, versionName, version.title, versions.size > 1) { open = Chooses.VERSION }
        if (audio.isNotEmpty()) {
            PlayChoiceChip(
                R.drawable.ic_volume,
                stringResource(R.string.audio),
                (audio.firstOrNull { it.selected } ?: audio.first()).title,
                audio.size > 1,
            ) { open = Chooses.AUDIO }
        }
        if (subtitles.isNotEmpty()) {
            PlayChoiceChip(
                R.drawable.ic_subtitles,
                stringResource(R.string.subtitles),
                subtitles.firstOrNull { it.selected }?.title ?: stringResource(R.string.none),
                true,
            ) { open = Chooses.SUBTITLES }
        }
    }

    val chooses = open ?: return
    Sheet(onDismissRequest = { open = null }) {
        Text(
            when (chooses) {
                Chooses.VERSION -> stringResource(R.string.video_version)
                Chooses.AUDIO -> stringResource(R.string.audio)
                Chooses.SUBTITLES -> stringResource(R.string.subtitles)
            },
            // Without a handle above it, as on a television, it needs the room.
            Modifier.padding(horizontal = 24.dp).padding(top = if (LocalTv.current) 20.dp else 0.dp, bottom = 8.dp),
            style = MaterialTheme.typography.titleMedium,
        )
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 12.dp).padding(bottom = 16.dp)) {
            when (chooses) {
                Chooses.VERSION -> for (one in versions) {
                    Choice(one.title, one.selected) { choose { Core.bridge.chooseVersion(item.id, one.id) } }
                }
                Chooses.AUDIO -> for (stream in audio) {
                    Choice(stream.title, stream.selected) {
                        choose { Core.bridge.chooseAudioStream(item.id, version.id, stream.id) }
                    }
                }
                Chooses.SUBTITLES -> {
                    Choice(stringResource(R.string.none), subtitles.none { it.selected }) {
                        choose { Core.bridge.chooseSubtitleStream(item.id, version.id, null) }
                    }
                    for (stream in subtitles) {
                        Choice(stream.title, stream.selected) {
                            choose { Core.bridge.chooseSubtitleStream(item.id, version.id, stream.id) }
                        }
                    }
                }
            }
        }
    }
}

/**
 * One of the things a video plays with: its name small above what is
 * chosen. With something to choose it is an outlined chip with an arrow;
 * without, the same words bare, which cannot be pressed.
 */
@Composable
private fun PlayChoiceChip(icon: Int, name: String, chosen: String, chooses: Boolean, onClick: () -> Unit) {
    val words: @Composable () -> Unit = {
        Row(
            Modifier
                .heightIn(min = 48.dp)
                .padding(start = if (chooses) 12.dp else 13.dp, end = if (chooses) 6.dp else 10.dp)
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                painterResource(icon),
                contentDescription = null,
                Modifier.size(18.dp),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f, fill = false)) {
                Text(name, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(
                    chosen,
                    style = MaterialTheme.typography.labelLarge,
                    color = if (chooses) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (chooses) {
                Icon(Icons.Default.ArrowDropDown, contentDescription = null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
    val said = "$name: $chosen"
    if (chooses) {
        Surface(
            onClick = onClick,
            Modifier.semantics { contentDescription = said },
            shape = RoundedCornerShape(12.dp),
            color = MaterialTheme.colorScheme.surfaceContainerLow,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
            content = words,
        )
    } else {
        Row(Modifier.semantics(mergeDescendants = true) { contentDescription = said }) { words() }
    }
}
