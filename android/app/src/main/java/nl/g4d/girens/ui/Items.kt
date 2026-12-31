package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import nl.g4d.girens.R
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

private val corner = RoundedCornerShape(8.dp)

/** The cover of an item, or with `still` the picture of an episode itself, with its title under it. */
@Composable
fun ItemCard(item: Item, modifier: Modifier = Modifier, still: Boolean = false, onClick: () -> Unit) {
    Column(modifier.tvKey(item.id).tvCard(corner, item).clip(corner).clickable(onClick = onClick)) {
        Box {
            Cover(
                item,
                Modifier
                    .fillMaxWidth()
                    .aspectRatio(if (still && item.kind == Kind.EPISODE) 16f / 9f else item.coverRatio())
                    .clip(corner),
                still = still,
            )
            if (item.watched) {
                Icon(
                    painterResource(R.drawable.ic_check_circle),
                    contentDescription = null,
                    Modifier.align(Alignment.TopEnd).padding(6.dp).size(18.dp),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
            item.progress()?.let {
                LinearProgressIndicator(
                    progress = { it },
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(3.dp),
                )
            }
        }
        // A chapter goes by the name of its book, with its own under it.
        val book = item.parentTitle?.takeIf { item.isChapter() }
        Text(
            book ?: if (item.kind == Kind.EPISODE) item.grandparentTitle ?: item.title else item.title,
            Modifier.padding(top = 6.dp, start = 2.dp, end = 2.dp),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val under = when {
            book != null -> item.title
            item.kind == Kind.EPISODE -> listOfNotNull(item.seasonEpisode, item.title).joinToString(" · ")
            else -> item.subtitle()
        }
        Text(
            under.orEmpty(),
            Modifier.padding(start = 2.dp, end = 2.dp, bottom = 4.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * A row of cards that scrolls sideways, under a heading. `bones` is the
 * shape of the pictures to expect while `items` are asked for.
 */
@Composable
fun ItemRow(
    title: String,
    items: List<Item>?,
    cardWidth: Dp = 116.dp,
    bones: Float = 2f / 3f,
    onRow: (() -> Unit)? = null,
    onClick: (Item) -> Unit,
) {
    // Not answered yet: the row is there already, in bones.
    if (items == null) {
        SkeletonRow(title, cardWidth, bones)
        return
    }
    if (items.isEmpty()) return
    // On a television `onRow` hears that the remote came into the row: what
    // shows rows under each other brings the whole row in view then, heading
    // and all. Not asked for here besides: the page would move twice.
    Column {
        Heading(title)
        if (LocalTv.current) {
            // On a television the card the remote is on is the first of the row, and larger than its place.
            val lead = rememberTvLead()
            TvStill {
                LazyRow(
                    Modifier.tvRow(title, lead.enter),
                    lead.state,
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    itemsIndexed(items, key = { _, it -> it.id }) { index, item ->
                        TvRow(title) { ItemCard(item, lead.at(index, onRow).width(cardWidth)) { onClick(item) } }
                    }
                }
            }
        } else {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(items, key = { it.id }) { item ->
                    ItemCard(item, Modifier.width(cardWidth)) { onClick(item) }
                }
            }
        }
    }
}

@Composable
fun Heading(title: String) {
    Text(
        title,
        Modifier.padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 10.dp),
        style = MaterialTheme.typography.titleMedium,
    )
}

/**
 * An item as a line of a list: an episode of a season, a track of an album.
 * On the page of an album, [albumArtist] is whose album it is: a track of
 * someone else, or with someone else, tells so.
 */
@Composable
fun ItemLine(item: Item, numbered: Boolean, albumArtist: String? = null, menu: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().tvKey(item.id).tvInto().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (numbered) {
            Text(
                item.index?.toString().orEmpty(),
                Modifier.width(32.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        } else {
            Cover(
                item,
                Modifier.height(56.dp).aspectRatio(if (item.kind == Kind.EPISODE) 16f / 9f else item.coverRatio()).clip(corner),
                still = true,
            )
            Spacer(Modifier.width(12.dp))
        }
        // An episode of a podcast or a chapter of a book tells whether it was heard.
        val followed = item.isFollowed()
        Column(Modifier.weight(1f)) {
            val title = if (item.kind == Kind.EPISODE && item.index != null) "${item.index}. ${item.title}" else item.title
            Text(
                title,
                style = MaterialTheme.typography.bodyLarge,
                // What the server has yet to fetch stands back.
                color = if (item.pending) MaterialTheme.colorScheme.onSurface.copy(alpha = 0.5f) else Color.Unspecified,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val under = when {
                followed -> listOfNotNull(
                    item.released(),
                    item.leftMs()?.takeIf { !item.watched }?.let { stringResource(R.string.time_left, minutes(it)) },
                ).joinToString(" · ").ifEmpty { null }
                item.kind == Kind.EPISODE -> item.durationMs?.let { minutes(it.toLong()) }
                item.kind == Kind.TRACK -> if (numbered) item.grandparentTitle?.takeIf { it.isNotEmpty() && it != albumArtist } else item.subtitle()
                else -> item.subtitle()
            }
            if (under != null) {
                Text(
                    under,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            // A line is about the item itself: a chapter shows how far it is, not its book.
            item.ownProgress()?.let {
                LinearProgressIndicator(progress = { it }, Modifier.padding(top = 4.dp).fillMaxWidth().height(2.dp))
            }
        }
        if (item.kind == Kind.TRACK) {
            item.durationMs?.let {
                Text(
                    clock(it.toLong()),
                    Modifier.padding(start = 12.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        val mark = Modifier.padding(start = 12.dp).size(18.dp)
        when {
            item.pending -> Icon(
                painterResource(R.drawable.ic_cloud_download),
                stringResource(R.string.not_fetched_yet),
                mark,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            item.watched && (followed || item.kind != Kind.TRACK) -> Icon(
                painterResource(R.drawable.ic_check_circle),
                contentDescription = null,
                mark,
                tint = MaterialTheme.colorScheme.primary,
            )
            followed && item.viewOffsetMs > 0u -> Icon(
                painterResource(R.drawable.ic_pause),
                stringResource(R.string.begun),
                mark,
                tint = MaterialTheme.colorScheme.primary,
            )
        }
        menu?.invoke()
    }
}

/** A length in whole minutes: rounded, and never the "0 min" of a short clip. */
fun minutes(ms: Long): String = "${((ms + 30_000) / 60_000).coerceAtLeast(1)} min"
