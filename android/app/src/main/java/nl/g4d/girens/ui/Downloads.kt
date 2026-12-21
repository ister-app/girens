package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import nl.g4d.girens.DownloadPrefs
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.material3.HorizontalDivider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item

/** What is kept on this device, as the page lists it. */
private data class Kept(val chosen: List<Item>, val copies: List<Item>)

/**
 * What the user keeps of the server on this device: what was chosen, to
 * stop keeping it, and the copies there are, to play.
 */
@Composable
fun DownloadsScreen(model: AppModel, padding: PaddingValues) {
    val kept by produceState<Kept?>(null, model.downloadsVersion) {
        val bridge = Core.bridge
        value = try {
            // What was chosen is kept by its number; the server tells what it is.
            val chosen = bridge.kept().mapNotNull { entry ->
                try {
                    bridge.item(entry.id)
                } catch (err: BridgeException) {
                    null
                }
            }
            Kept(chosen, bridge.offlineItems())
        } catch (err: BridgeException) {
            Kept(emptyList(), emptyList())
        }
    }
    val books = remember(model.downloadsVersion) { Core.bridge.keptBooks() }
    val shown = kept ?: return
    val nothing = shown.chosen.isEmpty() && shown.copies.isEmpty() && books.isEmpty()
    var wifi by remember { mutableStateOf(DownloadPrefs.wifiOnly) }
    var smaller by remember { mutableStateOf(DownloadPrefs.smaller) }
    var clears by remember { mutableStateOf(false) }
    if (clears) {
        ConfirmDialog(
            stringResource(R.string.remove_all_downloads),
            stringResource(R.string.remove_all_downloads_about),
            stringResource(R.string.remove),
            onClose = { clears = false },
        ) {
            clears = false
            model.keepNothing()
        }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item(key = "settings") {
            Box(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                SettingsGroup {
                    SwitchLine(stringResource(R.string.download_wifi_only), stringResource(R.string.download_wifi_only_about), wifi) {
                        wifi = it
                        DownloadPrefs.wifiOnly = it
                    }
                    HorizontalDivider()
                    SwitchLine(stringResource(R.string.download_smaller), stringResource(R.string.download_smaller_about), smaller) {
                        smaller = it
                        DownloadPrefs.smaller = it
                    }
                }
            }
        }
        if (nothing) {
            item(key = "nothing") {
                Text(
                    stringResource(R.string.nothing_kept),
                    Modifier.fillMaxWidth().padding(32.dp),
                    textAlign = TextAlign.Center,
                )
            }
        }
        if (!nothing) item(key = "state") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                if (model.downloading) {
                    Text(stringResource(R.string.downloading), Modifier.weight(1f), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    TextButton(onClick = { model.act { Core.bridge.cancelDownloads() } }) {
                        Text(stringResource(R.string.cancel))
                    }
                } else {
                    TextButton(onClick = { clears = true }) { Text(stringResource(R.string.remove_all_downloads)) }
                    Box(Modifier.weight(1f))
                    TextButton(onClick = { model.act { Core.bridge.runDownloads() } }) {
                        Text(stringResource(R.string.download_now))
                    }
                }
            }
        }
        if (books.isNotEmpty()) {
            item(key = "books") { Heading(stringResource(R.string.books)) }
            items(books, key = { "book-" + it.fileId }) { book -> KeptBookLine(model, book) }
        }
        if (shown.chosen.isNotEmpty()) {
            item(key = "chosen") { Heading(stringResource(R.string.kept)) }
            items(shown.chosen, key = { "chosen-" + it.id }) { item ->
                ItemLine(
                    item,
                    numbered = false,
                    menu = {
                        IconButton(onClick = { model.keep(item, keep = false) }) {
                            Icon(Icons.Default.Delete, stringResource(R.string.stop_keeping))
                        }
                    },
                ) { model.open(Page.Details(item)) }
            }
        }
        if (shown.copies.isNotEmpty()) {
            item(key = "copies") { Heading(stringResource(R.string.available_offline)) }
            items(shown.copies, key = { "copy-" + it.id }) { item ->
                Column {
                    ItemLine(item, numbered = false) { model.act { Core.bridge.playOffline(item.id) } }
                    model.downloadProgress[item.id]?.let {
                        LinearProgressIndicator(progress = { it }, Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(2.dp))
                    }
                }
            }
        }
    }
}
