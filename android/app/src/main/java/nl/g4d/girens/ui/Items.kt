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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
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
    Column(modifier.clip(corner).clickable(onClick = onClick)) {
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
        Text(
            if (item.kind == Kind.EPISODE) item.grandparentTitle ?: item.title else item.title,
            Modifier.padding(top = 6.dp, start = 2.dp, end = 2.dp),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val under = if (item.kind == Kind.EPISODE) {
            listOfNotNull(item.seasonEpisode, item.title).joinToString(" · ")
        } else {
            item.subtitle()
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

/** A row of cards that scrolls sideways, under a heading. */
@Composable
fun ItemRow(title: String, items: List<Item>?, cardWidth: Dp = 116.dp, onClick: (Item) -> Unit) {
    // Not answered yet: the row is there already, in bones.
    if (items == null) {
        SkeletonRow(title, cardWidth)
        return
    }
    if (items.isEmpty()) return
    Column {
        Heading(title)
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

@Composable
fun Heading(title: String) {
    Text(
        title,
        Modifier.padding(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 10.dp),
        style = MaterialTheme.typography.titleMedium,
    )
}

/** An item as a line of a list: an episode of a season, a track of an album. */
@Composable
fun ItemLine(item: Item, numbered: Boolean, menu: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 8.dp),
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
        Column(Modifier.weight(1f)) {
            val title = if (item.kind == Kind.EPISODE && item.index != null) "${item.index}. ${item.title}" else item.title
            Text(title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val under = when (item.kind) {
                Kind.EPISODE -> item.durationMs?.let { minutes(it.toLong()) }
                Kind.TRACK -> if (numbered) null else item.subtitle()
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
            item.progress()?.let {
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
        } else if (item.watched) {
            Icon(
                painterResource(R.drawable.ic_check_circle),
                contentDescription = null,
                Modifier.padding(start = 12.dp).size(18.dp),
                tint = MaterialTheme.colorScheme.primary,
            )
        }
        menu?.invoke()
    }
}

/** A length in whole minutes: rounded, and never the "0 min" of a short clip. */
fun minutes(ms: Long): String = "${((ms + 30_000) / 60_000).coerceAtLeast(1)} min"
