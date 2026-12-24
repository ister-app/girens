package nl.g4d.girens.ui

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.FoundPodcast
import java.net.URL

/** Whether what was typed is the address of a feed, and not words to look for. */
private fun isFeed(text: String) = text.startsWith("http://") || text.startsWith("https://")

/**
 * Adds a podcast to the server: by the address of its feed, or by looking
 * for it in the directory the server asks. The podcast opens once the
 * server follows it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddPodcastSheet(model: AppModel, onClose: () -> Unit) {
    var text by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf<List<FoundPodcast>?>(null) }
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }

    fun follow(feed: String) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val podcast = Core.bridge.item(Core.bridge.followPodcast(feed))
                model.refreshLibrary()
                // Closing ends what runs here: nothing may wait after it.
                onClose()
                model.open(Page.Details(podcast))
            } catch (err: BridgeException) {
                model.messages.tryEmit(err.message.orEmpty())
            } finally {
                busy = false
            }
        }
    }

    fun submit() {
        val asked = text.trim()
        if (asked.isEmpty() || busy) return
        if (isFeed(asked)) return follow(asked)
        busy = true
        scope.launch {
            found = try {
                Core.bridge.findPodcasts(asked)
            } catch (err: BridgeException) {
                model.messages.tryEmit(err.message.orEmpty())
                found
            }
            busy = false
        }
    }

    ModalBottomSheet(onDismissRequest = onClose, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().tvFields().padding(horizontal = 16.dp)) {
            Text(stringResource(R.string.add_podcast), style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(12.dp))
            OutlinedTextField(
                value = text,
                onValueChange = { text = it },
                modifier = Modifier.fillMaxWidth().focusRequester(focus),
                singleLine = true,
                placeholder = { Text(stringResource(R.string.add_podcast_hint)) },
                trailingIcon = {
                    val feed = isFeed(text.trim())
                    IconButton(onClick = ::submit) {
                        Icon(
                            if (feed) Icons.Default.Add else Icons.Default.Search,
                            stringResource(if (feed) R.string.add_podcast else R.string.search),
                        )
                    }
                },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { submit() }),
            )
            Box(Modifier.fillMaxWidth().height(8.dp).padding(top = 4.dp)) {
                if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            val list = found
            if (list != null && list.isEmpty() && !busy) {
                Text(
                    stringResource(R.string.no_podcasts_found),
                    Modifier.padding(vertical = 16.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            LazyColumn(Modifier.fillMaxWidth()) {
                items(list.orEmpty(), key = { it.feedUrl }) { podcast ->
                    Row(
                        Modifier.fillMaxWidth().clickable(enabled = !busy) { follow(podcast.feedUrl) }.padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        WebPicture(podcast.artworkUrl, Modifier.size(56.dp).clip(RoundedCornerShape(8.dp)))
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                podcast.name ?: podcast.feedUrl,
                                style = MaterialTheme.typography.bodyLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                podcast.author ?: podcast.feedUrl,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Icon(Icons.Default.Add, stringResource(R.string.add_podcast))
                    }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
    }
}

/** A small picture from the web, as the directory of podcasts names them. */
@Composable
fun WebPicture(url: String?, modifier: Modifier = Modifier) {
    val picture by produceState<ImageBitmap?>(null, url) {
        value = if (url == null || !url.startsWith("https://")) null else withContext(Dispatchers.IO) {
            runCatching {
                URL(url).openConnection().apply { connectTimeout = 8000; readTimeout = 8000 }.getInputStream().use {
                    BitmapFactory.decodeStream(it)?.asImageBitmap()
                }
            }.getOrNull()
        }
    }
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant)) {
        picture?.let { Image(it, null, Modifier.matchParentSize(), contentScale = ContentScale.Crop) }
    }
}
