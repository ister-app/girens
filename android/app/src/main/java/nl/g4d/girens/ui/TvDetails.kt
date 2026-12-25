package nl.g4d.girens.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.Locale
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

/**
 * How far a page about one item covers its picture behind it: hardly
 * while its head shows, and well once the rows under it have come up.
 */
private const val HEAD_VEIL = 0.1f
private const val ROWS_VEIL = 0.7f

/**
 * For a page about one item on a television: its picture is the one
 * behind the page for as long as the page shows, whatever the remote is
 * on, and fades as the page is `scrolled` away from its head.
 */
@Composable
fun TvPinned(item: Item, scrolled: () -> Boolean) {
    val stage = LocalTvStage.current ?: return
    DisposableEffect(stage) {
        stage.pinned = true
        onDispose { stage.pinned = false }
    }
    LaunchedEffect(stage, item) { stage.item = item }
    LaunchedEffect(stage) {
        snapshotFlow(scrolled).collect { stage.veil = if (it) ROWS_VEIL else HEAD_VEIL }
    }
}

/**
 * A film, a series, a season or an episode on a television: over its wide
 * picture its poster with what it is and the buttons to play it; under
 * that, in rows, its seasons and episodes, who is in it and what is like it.
 */
@Composable
internal fun TvVideoDetails(model: AppModel, item: Item, padding: PaddingValues) {
    val holds = item.kind == Kind.SHOW || item.kind == Kind.SEASON
    val version = model.homeVersion
    val children by answered("children:${item.id}", item.id, version) {
        if (holds) Core.bridge.children(item.id) else emptyList()
    }
    val castAnswer by answered("cast:${item.id}", item.id) { Core.bridge.cast(item.id) }
    val cast = castAnswer.orEmpty()
    val relatedAnswer by answered("related:${item.id}", item.id) {
        if (item.kind == Kind.SHOW || item.kind == Kind.MOVIE) Core.bridge.related(item.id, 12u) else emptyList()
    }
    // The season whose episodes show: the first that is not watched through.
    var chosen by rememberSaveable(item.id) { mutableStateOf<String?>(null) }
    val seasons = children.orEmpty().takeIf { item.kind == Kind.SHOW }.orEmpty()
    val season = seasons.firstOrNull { it.id == chosen }
        ?: seasons.firstOrNull { (it.viewedLeafCount ?: 0u) < (it.leafCount ?: 1u) }
        ?: seasons.firstOrNull()
    val ofSeason by answered(season?.let { "children:${it.id}" }, season?.id, version) {
        Core.bridge.children(season!!.id)
    }
    val episodes = if (item.kind == Kind.SEASON) children else ofSeason

    val list = rememberLazyListState()
    TvPinned(item) { list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0 }
    // The head stays whole while the remote is on it; a row it goes down to comes up to a fixed height.
    TvPivoted(part = 0.2f, settled = true) {
    LazyColumn(
        Modifier.fillMaxSize(),
        list,
        contentPadding = PaddingValues(top = padding.calculateTopPadding(), bottom = 32.dp),
    ) {
        // The head leaves the top of the screen to the picture, and a little
        // at the bottom to show that there is more.
        item(key = "head") { TvHead(model, item, Modifier.fillParentMaxHeight(0.86f)) }
        if (item.kind == Kind.SHOW && children == null) item(key = "loading") { Loading() }
        if (seasons.size > 1) {
            item(key = "seasons") {
                Column {
                    Heading(stringResource(R.string.seasons))
                    val current = remember { FocusRequester() }
                    TvRowPivot { LazyRow(
                        Modifier.tvEnter(current),
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(seasons, key = { it.id }) { one ->
                            val here = one.id == season?.id
                            TvRow("seasons") {
                                TvSeason(one, here, if (here) Modifier.focusRequester(current) else Modifier) { chosen = one.id }
                            }
                        }
                    } }
                }
            }
        }
        if (holds && (season != null || item.kind == Kind.SEASON)) {
            item(key = "episodes") {
                Column {
                    Heading(season?.title?.takeIf { seasons.size > 1 } ?: stringResource(R.string.episodes))
                    val shown = episodes
                    if (shown == null) {
                        Loading()
                    } else {
                        // The row begins at where the user is.
                        val next = shown.indexOfFirst { !it.watched }.coerceAtLeast(0)
                        androidx.compose.runtime.key(season?.id) {
                            val current = remember { FocusRequester() }
                            TvRowPivot { LazyRow(
                                Modifier.tvEnter(current),
                                state = rememberLazyListState(next),
                                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                                horizontalArrangement = Arrangement.spacedBy(14.dp),
                            ) {
                                itemsIndexed(shown, key = { _, it -> it.id }) { index, episode ->
                                    TvRow("episodes") {
                                        TvEpisode(episode, if (index == next) Modifier.focusRequester(current) else Modifier) {
                                            model.open(Page.Details(episode))
                                        }
                                    }
                                }
                            } }
                        }
                    }
                }
            }
        }
        if (cast.isNotEmpty()) {
            item(key = "cast") {
                Column {
                    Heading(stringResource(R.string.cast))
                    TvRowPivot { LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(cast, key = { it.id + it.role }) { member ->
                            CastCard(member) { model.open(Page.Details(member.page)) }
                        }
                    } }
                }
            }
        }
        item(key = "related") {
            ItemRow(stringResource(R.string.related), relatedAnswer.orEmpty()) { model.open(Page.Details(it)) }
        }
    }
    }
}

/** The poster of an item, or the picture of an episode, with beside it what it is and what to do with it. */
@Composable
private fun TvHead(model: AppModel, item: Item, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(28.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        // An episode and a clip have a wide picture of their own.
        val own = (item.kind == Kind.EPISODE || item.kind == Kind.CLIP) && item.still != null
        Box(
            Modifier
                .width(if (own) 250.dp else 156.dp)
                .aspectRatio(if (own) 16f / 9f else 2f / 3f)
                .clip(tvCorner)
                .background(MaterialTheme.colorScheme.surfaceContainerHighest),
        ) {
            Cover(item, Modifier.fillMaxSize(), still = own)
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            // An episode says whose it is, a season too.
            val whose = when (item.kind) {
                Kind.EPISODE -> listOfNotNull(item.grandparentTitle, item.seasonEpisode?.uppercase()).joinToString("  ·  ")
                Kind.SEASON -> item.parentTitle.orEmpty()
                else -> ""
            }
            if (whose.isNotEmpty()) {
                Text(whose, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary, maxLines = 1)
            }
            Text(
                item.title,
                style = MaterialTheme.typography.displaySmall,
                fontWeight = FontWeight.SemiBold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            val facts = listOfNotNull(
                item.facts().ifEmpty { null },
                item.studio?.takeIf { it.isNotBlank() },
                item.status?.takeIf { it.isNotBlank() },
                stringResource(R.string.watched).takeIf { item.watched },
            ).joinToString("  ·  ")
            if (facts.isNotEmpty()) {
                Text(
                    facts,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.82f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            item.summary?.takeIf { it.isNotBlank() }?.let {
                Text(
                    it,
                    Modifier.fillMaxWidth(0.82f),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.78f),
                    maxLines = 4,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            item.progress()?.let {
                LinearProgressIndicator(
                    progress = { it },
                    Modifier.width(380.dp).padding(top = 4.dp).height(4.dp).clip(CircleShape),
                    drawStopIndicator = {},
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                Actions(model, item, Modifier.width(if (item.playable) 300.dp else 420.dp))
                if (item.rates()) RatingStars(model, item)
            }
        }
    }
}

/** A season to choose, by its poster; the one whose episodes show has a line under it. */
@Composable
private fun TvSeason(season: Item, chosen: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(
        modifier.width(96.dp).tvKey(season.id).tvCard(tvCorner).clip(tvCorner).clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(2f / 3f).clip(tvCorner).background(MaterialTheme.colorScheme.surfaceContainerHighest)) {
            Cover(season, Modifier.fillMaxSize())
            if (season.watched) {
                Icon(
                    painterResource(R.drawable.ic_check_circle),
                    contentDescription = stringResource(R.string.watched),
                    Modifier.align(Alignment.TopEnd).padding(6.dp).size(18.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
        }
        Text(
            season.title,
            Modifier.padding(top = 6.dp, start = 4.dp, end = 4.dp),
            style = MaterialTheme.typography.labelLarge,
            color = if (chosen) MaterialTheme.colorScheme.primary else Color.Unspecified,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Box(
            Modifier
                .padding(top = 4.dp, bottom = 6.dp)
                .size(28.dp, 3.dp)
                .background(if (chosen) MaterialTheme.colorScheme.primary else Color.Transparent, CircleShape),
        )
    }
}

/** An episode as a card: its own picture, with its number and name and what it is about. */
@Composable
private fun TvEpisode(episode: Item, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Column(modifier.width(220.dp).tvKey(episode.id).tvCard(tvCorner).clip(tvCorner).clickable(onClick = onClick)) {
        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9f).clip(tvCorner).background(MaterialTheme.colorScheme.surfaceContainerHighest)) {
            Cover(episode, Modifier.fillMaxSize(), still = true)
            if (episode.watched) {
                Icon(
                    painterResource(R.drawable.ic_check_circle),
                    contentDescription = stringResource(R.string.watched),
                    Modifier.align(Alignment.TopEnd).padding(6.dp).size(18.dp).background(Color.Black.copy(alpha = 0.5f), CircleShape),
                    tint = MaterialTheme.colorScheme.primary,
                )
            }
            episode.progress()?.let {
                LinearProgressIndicator(
                    progress = { it },
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(4.dp),
                    trackColor = Color.Black.copy(alpha = 0.5f),
                    drawStopIndicator = {},
                )
            }
        }
        Text(
            listOfNotNull(episode.index?.toString(), episode.title).joinToString(". "),
            Modifier.padding(top = 6.dp, start = 6.dp, end = 6.dp),
            style = MaterialTheme.typography.titleSmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            listOfNotNull(episode.durationMs?.let { minutes(it.toLong()) }, episode.released()).joinToString("  ·  "),
            Modifier.padding(horizontal = 6.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
        )
        Text(
            episode.summary.orEmpty(),
            Modifier.padding(start = 6.dp, end = 6.dp, top = 2.dp, bottom = 6.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            minLines = 2,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
