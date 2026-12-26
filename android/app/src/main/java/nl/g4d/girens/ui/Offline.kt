package nl.g4d.girens.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.KeptBook

/**
 * What is kept on this device, for when no server answers: the copies to
 * play and the books to read. Nothing here asks a server anything.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun OfflineScreen(model: AppModel, snackbar: SnackbarHostState) {
    val playing = model.playing
    val copies by produceState<List<Item>?>(null, model.downloadsVersion) {
        value = try {
            Core.bridge.offlineItems()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    val books by produceState<List<KeptBook>?>(null, model.downloadsVersion) { value = Core.bridge.keptBooks() }
    BackHandler(enabled = !model.playerOpen && model.reading == null) { model.toOverview() }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.available_offline)) },
                navigationIcon = {
                    IconButton(onClick = model::toOverview) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                    }
                },
            )
        },
        bottomBar = { if (playing != null && !model.playerOpen) MiniPlayer(model, playing, lowest = true) },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        val shownCopies = copies
        val shownBooks = books
        if (shownCopies == null || shownBooks == null) return@Scaffold
        if (shownCopies.isEmpty() && shownBooks.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(padding).padding(32.dp), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.nothing_kept), textAlign = TextAlign.Center)
            }
            return@Scaffold
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            if (shownBooks.isNotEmpty()) {
                item(key = "books") { Heading(stringResource(R.string.books)) }
                items(shownBooks, key = { "book-" + it.fileId }) { book -> KeptBookLine(model, book) }
            }
            if (shownCopies.isNotEmpty()) {
                item(key = "copies") { Heading(stringResource(R.string.to_play)) }
                items(shownCopies, key = { "copy-" + it.id }) { item ->
                    ItemLine(item, numbered = false) { model.act { Core.bridge.playOffline(item.id) } }
                }
            }
        }
    }
    model.reading?.let { ReaderScreen(model, it) }
    val video = playing != null && (playing.video || (playing.loading && playing.item.isVideo()))
    if (playing != null && (if (model.small) video else model.playerOpen)) {
        PlayerScreen(model, playing)
    } else if (model.small) {
        SmallWindowRest(model)
    }
    ResumeDialog(model)
}

/** A book that is kept on this device: a tap reads it, the bin forgets it. */
@Composable
fun KeptBookLine(model: AppModel, book: KeptBook) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable { Core.bridge.keptBook(book.fileId)?.let(model::read) }
            .padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(book.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            book.author?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        IconButton(onClick = {
            Core.bridge.forgetBook(book.fileId)
            model.keptChanged()
        }) { Icon(Icons.Default.Delete, stringResource(R.string.stop_keeping)) }
    }
}
