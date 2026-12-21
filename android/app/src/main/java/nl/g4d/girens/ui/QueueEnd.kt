package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

/** What to go on with after the queue ran out, and what to call it. */
private class Suggested(val title: Int, val name: String?, val items: List<Item>)

/** How many suggestions there are at most. */
private const val MOST = 12

private suspend fun suggestionsAfter(last: Item): Suggested? {
    val podcast = last.parentId?.takeIf { last.id.startsWith("podcastepisode-") }
    val artist = last.grandparentId?.takeIf { last.kind == Kind.TRACK && podcast == null }
    val found = try {
        when {
            // The episodes of the podcast that were not heard yet.
            podcast != null -> Suggested(
                R.string.next_unplayed_episode,
                null,
                Core.bridge.children(podcast).filter { !it.watched && it.id != last.id },
            )
            // The other albums of who made the one that ended.
            artist != null -> Suggested(
                R.string.more_from,
                last.grandparentTitle,
                Core.bridge.children(artist).filter { it.id != last.parentId },
            )
            else -> Suggested(R.string.you_might_also_like, null, Core.bridge.related(last.id, MOST.toUInt()))
        }
    } catch (err: BridgeException) {
        return null
    }
    return found.takeIf { it.items.isNotEmpty() }
}

/**
 * Where the small player was, once the queue ran out: what could play
 * next. More of the artist after an album, the episodes not heard yet
 * after a podcast, and else what the server finds alike. Shows nothing
 * when there is nothing to suggest.
 */
@Composable
fun QueueEnded(model: AppModel, last: Item, lowest: Boolean) {
    val suggested by produceState<Suggested?>(null, last.id) {
        value = suggestionsAfter(last)
        if (value == null) model.ended = null
    }
    val shown = suggested ?: return
    Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh) {
        Column(if (lowest) Modifier.navigationBarsPadding() else Modifier) {
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        stringResource(R.string.queue_ended),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        if (shown.name != null) stringResource(shown.title, shown.name) else stringResource(shown.title),
                        style = MaterialTheme.typography.titleSmall,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = { model.ended = null }) { Icon(Icons.Default.Close, stringResource(R.string.close)) }
            }
            LazyRow(
                contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(shown.items.take(MOST), key = { it.id }) { item ->
                    Column(
                        Modifier.width(96.dp).clickable {
                            model.ended = null
                            model.play(item)
                        },
                    ) {
                        Cover(item, Modifier.size(96.dp).clip(RoundedCornerShape(12.dp)))
                        Text(
                            item.title,
                            Modifier.padding(top = 4.dp),
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}
