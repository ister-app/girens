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
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.FilterChip
import android.text.format.Formatter
import androidx.compose.ui.platform.LocalContext
import nl.g4d.girens.core.CacheUsage
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.MusicCache

/** What is kept on this device, as the page lists it. */
private data class Kept(val chosen: List<Item>, val copies: List<Item>, val cache: MusicCache?, val usage: CacheUsage?)

/** How many tracks, and how many gigabytes, the music cache may be set to. */
private val cacheTracks = listOf(100u, 250u, 500u, 1000u, 2500u, 5000u)
private val cacheSizes = listOf(1uL, 2uL, 5uL, 10uL, 20uL, 50uL)
private const val GIGABYTE = 1_000_000_000uL

/** A line of choices that goes on past the side, one of them chosen. */
@Composable
private fun <T> Choices(title: String, all: List<T>, chosen: T, label: @Composable (T) -> String, onChoose: (T) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(top = 8.dp)) {
        Text(title, Modifier.padding(horizontal = 16.dp))
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp)) {
            for (one in all) {
                FilterChip(
                    selected = one == chosen,
                    onClick = { onChoose(one) },
                    label = { Text(label(one)) },
                    modifier = Modifier.padding(end = 8.dp),
                )
            }
        }
    }
}

/** The tracks played last, kept without being asked for. */
@Composable
private fun MusicCacheSettings(model: AppModel, stored: MusicCache, usage: CacheUsage?) {
    var cache by remember(stored) { mutableStateOf(stored) }
    // Changes how the music is cached, and has the cache follow.
    fun change(to: MusicCache) {
        val next = to.copy(converted = DownloadPrefs.smaller)
        cache = next
        model.act {
            Core.bridge.setMusicCache(next)
            if (DownloadPrefs.mayRun()) Core.bridge.runDownloads()
        }
    }
    Heading(stringResource(R.string.music_cache))
    Box(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
        SettingsGroup {
            SwitchLine(stringResource(R.string.music_cache_enabled), stringResource(R.string.music_cache_about), cache.enabled) {
                change(cache.copy(enabled = it))
            }
            if (cache.enabled) {
                HorizontalDivider()
                Choices(
                    stringResource(R.string.music_cache_max_tracks),
                    if (cache.maxTracks in cacheTracks) cacheTracks else (cacheTracks + cache.maxTracks).sorted(),
                    cache.maxTracks,
                    { it.toString() },
                ) { change(cache.copy(maxTracks = it)) }
                Choices(
                    stringResource(R.string.music_cache_max_size),
                    cacheSizes.map { it * GIGABYTE }.let { if (cache.maxBytes in it) it else (it + cache.maxBytes).sorted() },
                    cache.maxBytes,
                    { stringResource(R.string.size_gb, (it / GIGABYTE).toInt()) },
                ) { change(cache.copy(maxBytes = it)) }
                if (usage != null && usage.tracks > 0u) {
                    val size = Formatter.formatShortFileSize(LocalContext.current, usage.bytes.toLong())
                    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            stringResource(R.string.music_cache_usage, usage.tracks.toInt(), size),
                            Modifier.weight(1f),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        TextButton(onClick = { model.act { Core.bridge.clearMusicCache() } }) {
                            Text(stringResource(R.string.music_cache_clear))
                        }
                    }
                }
            }
        }
    }
}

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
            val usage = bridge.musicCacheUsage()
            // What the cache holds comes and goes by itself: not in the lists.
            val cached = usage.ids.toSet()
            Kept(chosen, bridge.offlineItems().filter { it.id !in cached }, bridge.musicCache(), usage)
        } catch (err: BridgeException) {
            Kept(emptyList(), emptyList(), null, null)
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
    val tv = LocalTv.current
    val context = LocalContext.current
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
        shown.cache?.let { cache -> item(key = "cache") { Column { MusicCacheSettings(model, cache, shown.usage) } } }
        // A television has little room, and no other place that tells how much is left.
        if (tv) {
            item(key = "room") {
                val free = remember(model.downloadsVersion) { Formatter.formatShortFileSize(context, context.filesDir.usableSpace) }
                Text(
                    stringResource(R.string.room_left, free),
                    Modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 12.dp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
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
