package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Start

/** An item with what it holds: the seasons of a show, the tracks of an album. */
@Composable
fun DetailsScreen(model: AppModel, opened: Item, padding: PaddingValues) {
    // What a list knows of an item is less than the server tells of it alone.
    var item by remember(opened.id) { mutableStateOf(opened) }
    var children by remember(opened.id) { mutableStateOf<List<Item>?>(null) }
    val holds = opened.kind in setOf(Kind.SHOW, Kind.SEASON, Kind.ARTIST, Kind.ALBUM, Kind.PLAYLIST)

    LaunchedEffect(opened.id, model.homeVersion) {
        try {
            if (opened.kind != Kind.PLAYLIST) item = Core.bridge.item(opened.id)
            if (holds) {
                children = if (opened.kind == Kind.PLAYLIST) {
                    Core.bridge.playlistItems(opened.id, 0u, 500u).items
                } else {
                    Core.bridge.children(opened.id)
                }
            }
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            children = children ?: emptyList()
        }
    }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item { Header(model, item) }
        val held = children
        when {
            !holds -> {}
            held == null -> item {
                Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator()
                }
            }
            else -> items(held, key = { it.id }) { child ->
                ItemLine(child, numbered = item.kind == Kind.ALBUM) {
                    when {
                        item.kind == Kind.PLAYLIST -> model.playFromPlaylist(item, child)
                        child.playable -> model.play(child)
                        else -> model.open(Page.Details(child))
                    }
                }
            }
        }
    }
}

@Composable
private fun Header(model: AppModel, item: Item) {
    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.Bottom) {
            Cover(
                item,
                Modifier.width(if (item.kind == Kind.CLIP) 168.dp else 132.dp).aspectRatio(item.coverRatio()).clip(RoundedCornerShape(10.dp)),
            )
            Spacer(Modifier.width(16.dp))
            Column {
                Text(item.title, style = MaterialTheme.typography.headlineSmall, maxLines = 4, overflow = TextOverflow.Ellipsis)
                val facts = listOfNotNull(
                    item.subtitle(),
                    item.durationMs?.takeIf { item.isVideo() }?.let { "${it.toLong() / 60000} min" },
                    item.genres.take(2).joinToString(", ").ifEmpty { null },
                ).distinct().joinToString(" · ")
                if (facts.isNotEmpty()) {
                    Text(facts, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            val resumes = item.playable && item.viewOffsetMs > 0u
            MainButton(onClick = { model.play(item, start = if (resumes) Start.Resume else Start.Ask) }) {
                Icon(painterResource(R.drawable.ic_play), contentDescription = null, Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(
                    if (resumes) stringResource(R.string.resume_from, clock(item.viewOffsetMs.toLong()))
                    else stringResource(R.string.play)
                )
            }
            if (resumes) {
                TextButton(onClick = { model.play(item, start = Start.Beginning) }) {
                    Text(stringResource(R.string.from_beginning))
                }
            } else if (!item.playable) {
                FilledTonalButton(onClick = { model.play(item, shuffle = true) }) {
                    Icon(painterResource(R.drawable.ic_shuffle), contentDescription = null, Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text(stringResource(R.string.shuffle))
                }
            }
        }
        if (item.isVideo() || item.kind == Kind.SHOW || item.kind == Kind.SEASON) {
            TextButton(
                onClick = {
                    model.act {
                        if (item.watched) Core.bridge.markUnwatched(item.id) else Core.bridge.markWatched(item.id)
                        model.changed()
                    }
                },
                contentPadding = PaddingValues(0.dp),
            ) {
                Text(stringResource(if (item.watched) R.string.mark_unwatched else R.string.mark_watched))
            }
        }
        item.summary?.takeIf { it.isNotBlank() }?.let {
            var whole by remember(item.id) { mutableStateOf(false) }
            Text(
                it,
                style = MaterialTheme.typography.bodyMedium,
                maxLines = if (whole) Int.MAX_VALUE else 4,
                overflow = TextOverflow.Ellipsis,
            )
            if (!whole && it.length > 240) {
                TextButton(onClick = { whole = true }, contentPadding = PaddingValues(0.dp)) {
                    Text(stringResource(R.string.more))
                }
            }
        }
    }
}
