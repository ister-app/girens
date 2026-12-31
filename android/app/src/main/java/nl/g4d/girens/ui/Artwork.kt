package nl.g4d.girens.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.ArtworkChoice
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

/**
 * The pictures there are for the cover or the background of an item, for
 * who runs the server to choose the one that shows: first the ones the
 * server has, then what the source of its description offers besides.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ArtworkSheet(model: AppModel, item: Item) {
    var background by remember { mutableStateOf(false) }
    // Counts up to ask again, after a choice.
    var asked by remember { mutableIntStateOf(0) }
    var choices by remember { mutableStateOf<List<ArtworkChoice>?>(null) }
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(item.id, background, asked) {
        if (asked == 0) choices = null
        choices = try {
            Core.bridge.artwork(item.id, background)
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            emptyList()
        }
        busy = false
    }

    fun change(what: suspend () -> Unit) {
        if (busy) return
        busy = true
        model.act {
            try {
                what()
                model.changed()
            } finally {
                asked++
            }
        }
    }

    val context = LocalContext.current.applicationContext
    val tooLarge = stringResource(R.string.artwork_too_large)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        change {
            val mime = context.contentResolver.getType(uri) ?: "image/jpeg"
            // The server takes no more than this, and it all goes through memory.
            val bytes = withContext(Dispatchers.IO) {
                context.contentResolver.openInputStream(uri)?.use { it.readNBytes(MOST_BYTES + 1) }
            }
            when {
                bytes == null -> {}
                bytes.size > MOST_BYTES -> model.messages.tryEmit(tooLarge)
                else -> Core.bridge.uploadArtwork(item.id, background, mime, bytes)
            }
        }
    }
    var frames by remember { mutableStateOf(false) }
    var removes by remember { mutableStateOf<ArtworkChoice?>(null) }
    val noPosition = stringResource(R.string.artwork_no_position)
    if (frames) {
        NameDialog(
            stringResource(R.string.artwork_from_video),
            "0:01:00",
            stringResource(R.string.artwork_take),
            onClose = { frames = false },
            label = stringResource(R.string.artwork_position),
        ) { typed ->
            val position = positionMs(typed)
            if (position == null) model.messages.tryEmit(noPosition)
            else change { Core.bridge.frameArtwork(item.id, background, position.toULong()) }
        }
    }
    removes?.let { choice ->
        ConfirmDialog(
            stringResource(R.string.artwork_remove),
            stringResource(R.string.artwork_remove_about),
            stringResource(R.string.remove),
            onClose = { removes = null },
        ) { change { Core.bridge.deleteArtwork(choice.key) } }
    }

    // A cover is as tall as its kind has it; a background is wide.
    val shape = when {
        background -> 16f / 9f
        item.kind == Kind.ALBUM || item.kind == Kind.ARTIST || item.id.startsWith("podcast-") -> 1f
        else -> 2f / 3f
    }
    Sheet(onDismissRequest = { model.choosesArtwork = null }) {
        Column(Modifier.fillMaxWidth()) {
            Text(
                stringResource(R.string.choose_artwork),
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                item.title,
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            PrimaryTabRow(selectedTabIndex = if (background) 1 else 0, Modifier.padding(top = 8.dp)) {
                Tab(!background, onClick = { background = false; asked = 0 }, text = { Text(stringResource(R.string.artwork_cover)) })
                Tab(background, onClick = { background = true; asked = 0 }, text = { Text(stringResource(R.string.artwork_background)) })
            }
            Row(Modifier.padding(horizontal = 8.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(onClick = { picker.launch(arrayOf("image/jpeg", "image/png", "image/webp")) }, enabled = !busy) {
                    Text(stringResource(R.string.artwork_upload))
                }
                if (Core.bridge.hasFrameArtwork(item.id)) {
                    TextButton(onClick = { frames = true }, enabled = !busy) { Text(stringResource(R.string.artwork_from_video)) }
                }
            }
            val found = choices
            when {
                found == null -> LazyVerticalGrid(
                    GridCells.Adaptive(if (background) 150.dp else 100.dp),
                    Modifier.fillMaxWidth().heightIn(max = 520.dp).clearAndSetSemantics {},
                    contentPadding = PaddingValues(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                    userScrollEnabled = false,
                ) {
                    items(6) {
                        Column {
                            Box(Modifier.fillMaxWidth().aspectRatio(shape).bone(RoundedCornerShape(8.dp)))
                            TextBone(64.dp, 10.dp, Modifier.padding(top = 7.dp, bottom = 3.dp))
                        }
                    }
                }
                found.isEmpty() -> Text(
                    stringResource(R.string.artwork_none),
                    Modifier.fillMaxWidth().padding(32.dp),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                else -> LazyVerticalGrid(
                    GridCells.Adaptive(if (background) 150.dp else 100.dp),
                    Modifier.fillMaxWidth().heightIn(max = 520.dp),
                    contentPadding = PaddingValues(16.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(found, key = { it.key }) { choice ->
                        Column(Modifier.clickable(enabled = !busy) { change { Core.bridge.chooseArtwork(item.id, background, choice.key) } }) {
                            val frame = Modifier
                                .fillMaxWidth()
                                .aspectRatio(shape)
                                .clip(RoundedCornerShape(8.dp))
                                .then(
                                    if (choice.selected) {
                                        Modifier.border(BorderStroke(3.dp, MaterialTheme.colorScheme.primary), RoundedCornerShape(8.dp))
                                    } else {
                                        Modifier
                                    },
                                )
                            if (choice.stored) Picture(item.id, choice.url, frame) else WebPicture(choice.url, frame)
                            val about = listOfNotNull(
                                stringResource(R.string.artwork_chosen).takeIf { choice.selected }
                                    ?: stringResource(R.string.artwork_on_server).takeIf { choice.stored },
                                choice.width?.let { wide -> choice.height?.let { "$wide × $it" } },
                                choice.language,
                            ).joinToString(" · ")
                            if (about.isNotEmpty()) {
                                Text(
                                    about,
                                    Modifier.padding(top = 4.dp),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = if (choice.selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                )
                            }
                            // Only what was added here can be taken away again.
                            if (choice.added) {
                                Text(
                                    stringResource(R.string.remove),
                                    Modifier.clickable(enabled = !busy) { removes = choice }.padding(vertical = 4.dp),
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            }
                        }
                    }
                }
            }
            if (found.orEmpty().any { it.selected }) {
                TextButton(
                    onClick = { change { Core.bridge.resetArtwork(item.id, background) } },
                    Modifier.padding(horizontal = 8.dp),
                    enabled = !busy,
                ) { Text(stringResource(R.string.artwork_automatic)) }
            }
        }
    }
}

/** The most the server takes for a picture. */
private const val MOST_BYTES = 20 * 1024 * 1024

/** A place in a video typed as `h:mm:ss`, `m:ss` or seconds, in milliseconds; nothing when it is none of those. */
internal fun positionMs(typed: String): Long? {
    val parts = typed.trim().split(':').map { it.trim().toLongOrNull() ?: return null }
    if (parts.isEmpty() || parts.size > 3 || parts.any { it < 0 }) return null
    return parts.fold(0L) { total, part -> total * 60 + part } * 1000
}
