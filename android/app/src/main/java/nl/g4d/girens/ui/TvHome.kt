package nl.g4d.girens.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import kotlinx.coroutines.launch
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import java.util.Locale
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Section

/** How many of the newest items of a library the start page shows. */
private const val NEWEST = 16u

/** How high the words about the item the remote is on are. */
private val FEATURED = 176.dp

/** How high the cards are of what the user is in the middle of, and of the rows of a library. */
private val DECK = 124.dp

/** How high the heading of a row is, and how much room a card has to grow in. */
private val HEADING = 36.dp
private val GROWS = 8.dp
private val EDGE = 16.dp
private val SHELF = 160.dp

val tvCorner = RoundedCornerShape(10.dp)

/**
 * The start page on a television: what the remote is on fills the screen
 * with its picture and tells about itself at the top, and under that are
 * the rows to walk through, the one the remote is in always at the same height.
 */
@Composable
fun TvHomeScreen(model: AppModel, padding: PaddingValues) {
    val version = model.homeVersion
    val onDeck by answered("deck", version) { Core.bridge.onDeck() }
    val playlists by answered("playlists", version) { Core.bridge.playlists() }
    val stage = LocalTvStage.current
    val rows = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // The row the remote comes in goes to the top of the rows, by its place
    // in the list: so it lies there to the dot, whatever the card does.
    fun top(row: Int): () -> Unit = { scope.launch { rows.animateScrollToItem(row) } }
    Column(Modifier.fillMaxSize().padding(top = padding.calculateTopPadding())) {
        TvFeatured(stage?.item, waits = onDeck == null, Modifier.fillMaxWidth().height(FEATURED))
        TvStill {
            LazyColumn(
                Modifier.fillMaxSize(),
                rows,
                // Room for the last row to come to the top as well.
                contentPadding = PaddingValues(bottom = 280.dp),
            ) {
                item(key = "deck") {
                    TvShelf(stringResource(R.string.continue_watching), onDeck, DECK, wide = true, bones = 16f / 9f, onRow = top(0)) {
                        model.open(Page.Details(it))
                    }
                }
                itemsIndexed(model.sections, key = { _, it -> it.id }) { index, section ->
                    val newest by answered("newest:${section.id}:$NEWEST", version) {
                        Core.bridge.sectionNewest(section.id, section.kind, NEWEST)
                    }
                    TvShelf(
                        section.title,
                        newest,
                        SHELF,
                        wide = false,
                        bones = section.ratio(),
                        onRow = top(index + 1),
                        onMore = { model.showLibrary(section) },
                    ) { model.open(Page.Details(it)) }
                }
                item(key = "playlists") {
                    // A server that keeps playlists made by rules gets a button to make one.
                    val makes: (@Composable () -> Unit)? = if (model.canSmartPlaylists) {
                        {
                            IconButton(onClick = { model.editsSmart = SmartEditing() }, Modifier.size(32.dp)) {
                                Icon(Icons.Default.Add, stringResource(R.string.smart_new))
                            }
                        }
                    } else {
                        null
                    }
                    TvShelf(
                        stringResource(R.string.playlists),
                        playlists,
                        DECK,
                        wide = false,
                        bones = 1f,
                        onRow = top(model.sections.size + 1),
                        action = makes,
                    ) { model.open(Page.Details(it)) }
                }
            }
        }
    }
}

/** Width over height of the cards of a library, before any is there. */
private fun Section.ratio(): Float = when {
    id.startsWith("book-") -> 2f / 3f
    kind == Kind.ARTIST || kind == Kind.ALBUM || kind == Kind.TRACK || kind == Kind.PHOTO -> 1f
    else -> 2f / 3f
}

/** What an item is, in a few words: when it is from, how long it takes, for whom it is and what people think of it. */
fun Item.facts(year: Boolean = true): String = listOfNotNull(
    this.year?.toString()?.takeIf { year && kind != Kind.EPISODE },
    released()?.takeIf { kind == Kind.EPISODE },
    durationMs?.takeIf { isVideo() }?.let { minutes(it.toLong()) },
    contentRating?.takeIf { it.isNotBlank() },
    audienceRating?.takeIf { it > 0f }?.let { "★ " + "%.1f".format(Locale.ROOT, it) },
    genres.take(3).joinToString(", ").ifEmpty { null },
).joinToString("  ·  ")

/**
 * The item the remote is on, in words: its name large, what it is in a
 * line, and the beginning of what it is about. They change with the card.
 */
@Composable
private fun TvFeatured(item: Item?, waits: Boolean, modifier: Modifier = Modifier) {
    TvCrossfade(item, modifier, millis = 160) { shown ->
        if (shown == null) {
            // The page is still asked for: the place of the words, as the rows have theirs.
            if (waits) {
                Column(Modifier.padding(start = 16.dp, top = 14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    TextBone(300.dp, 30.dp)
                    TextBone(220.dp, 14.dp)
                    TextBone(420.dp, 12.dp, Modifier.padding(top = 4.dp))
                    TextBone(360.dp, 12.dp)
                }
            }
            return@TvCrossfade
        }
        Column(
            Modifier.fillMaxSize().padding(start = 16.dp, top = 6.dp, end = 16.dp).fillMaxWidth(0.6f),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // An episode goes by the name of its series, a chapter by that of its book.
            val over = when {
                shown.kind == Kind.EPISODE -> shown.grandparentTitle
                shown.isChapter() || shown.kind == Kind.TRACK -> shown.parentTitle
                else -> null
            }
            Text(
                over ?: shown.title,
                style = MaterialTheme.typography.headlineLarge,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val line = listOfNotNull(
                shown.seasonEpisode?.uppercase()?.takeIf { shown.kind == Kind.EPISODE },
                shown.title.takeIf { over != null },
                shown.subtitle()?.takeIf { over == null && shown.kind != Kind.MOVIE && shown.kind != Kind.SHOW },
                // An album said its year with its artist.
                shown.facts(year = shown.kind != Kind.ALBUM).ifEmpty { null },
            ).joinToString("  ·  ")
            if (line.isNotEmpty()) {
                Text(
                    line,
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.82f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            shown.summary?.takeIf { it.isNotBlank() }?.let {
                Text(
                    it,
                    Modifier.fillMaxWidth(0.58f),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.72f),
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A row of pictures under a heading. `items` is `null` while they are asked
 * for; a row without any is left out, unless there is something to do in
 * its heading (`action`). With `onMore` the row ends in the way to all of it.
 */
@Composable
private fun TvShelf(
    title: String,
    items: List<Item>?,
    height: Dp,
    wide: Boolean,
    bones: Float,
    onRow: () -> Unit,
    onMore: (() -> Unit)? = null,
    action: (@Composable () -> Unit)? = null,
    onClick: (Item) -> Unit,
) {
    if (items != null && items.isEmpty() && action == null) return
    val row = rememberLazyListState()
    val scope = rememberCoroutineScope()
    // The remote comes into the row at its first card in view, whatever lies above or below it.
    val enter = remember { FocusRequester() }
    val first by remember { derivedStateOf { row.layoutInfo.visibleItemsInfo.firstOrNull { it.offset >= 0 }?.index ?: 0 } }
    // The card the remote comes on is the first of its row, as long as the
    // row goes on, and its row the first of the rows.
    fun Modifier.leads(index: Int) = (if (index == first) focusRequester(enter) else this).onFocusChanged {
        if (it.hasFocus) {
            onRow()
            scope.launch { row.animateScrollToItem(index) }
        }
    }
    Column {
        Row(
            Modifier.fillMaxWidth().height(HEADING).padding(start = EDGE, end = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            action?.invoke()
        }
        TvStill {
            LazyRow(
                Modifier.tvEnter(enter),
                row,
                // The card the remote is on is larger than its place.
                contentPadding = PaddingValues(horizontal = EDGE, vertical = GROWS),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                userScrollEnabled = items != null,
            ) {
                if (items == null) {
                    items(8) { Box(Modifier.width(height * bones).height(height).bone(tvCorner)) }
                } else {
                    itemsIndexed(items, key = { _, it -> it.id }) { index, item ->
                        TvRow(title) { TvCard(item, height, wide, Modifier.leads(index)) { onClick(item) } }
                    }
                    if (onMore != null) {
                        item(key = "more") {
                            TvRow(title) {
                                Column(
                                    Modifier
                                        .leads(items.size)
                                        .width(height * 2f / 3f)
                                        .height(height)
                                        .tvKey("more")
                                        .tvCard(tvCorner)
                                        .clip(tvCorner)
                                        .background(MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.8f))
                                        .clickable(onClick = onMore),
                                    verticalArrangement = Arrangement.Center,
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, Modifier.size(32.dp))
                                    Text(title, style = MaterialTheme.typography.labelLarge, maxLines = 2, textAlign = TextAlign.Center)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * An item as a picture alone, `height` high and as wide as the picture
 * asks for: what it is called is told where the television tells about
 * what the remote is on. `wide` shows a film, a series or an episode by its
 * wide picture and not by its poster.
 */
@Composable
fun TvCard(item: Item, height: Dp, wide: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    TvPicture(item, wide, modifier.width(height * item.tvRatio(wide)).height(height), onClick)
}

/** Whether the item has a poster that stands upright and a wide picture besides. */
private fun Item.isOnScreen() = isVideo() || kind == Kind.SHOW || kind == Kind.SEASON

/** Whether a card shows the wide picture of the item, when it is `wide`. */
private fun Item.across(wide: Boolean) = wide && isOnScreen() && (art != null || still != null)

/** Width over height of the card of the item. */
fun Item.tvRatio(wide: Boolean) = if (across(wide)) 16f / 9f else if (isOnScreen()) 2f / 3f else coverRatio()

/** The card of [TvCard], as large as `modifier` makes it. */
@Composable
fun TvPicture(item: Item, wide: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val across = item.across(wide)
    Box(
        modifier
            .tvKey(item.id)
            .tvCard(tvCorner, item)
            .clip(tvCorner)
            .background(MaterialTheme.colorScheme.surfaceContainerHighest)
            .clickable(onClick = onClick),
    ) {
        if (!across && item.cover == null) {
            // No picture to know it by: its name, then.
            Text(
                item.title,
                Modifier.align(Alignment.Center).padding(8.dp),
                style = MaterialTheme.typography.labelLarge,
                maxLines = 4,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        } else {
            // An episode has a wide picture of its own, a film or a series the one behind it.
            Cover(item, Modifier.fillMaxSize(), art = across && item.kind != Kind.EPISODE, still = across)
        }
        if (item.watched) {
            Icon(
                painterResource(R.drawable.ic_check_circle),
                contentDescription = stringResource(R.string.watched),
                Modifier.align(Alignment.TopEnd).padding(6.dp).size(18.dp).background(Color.Black.copy(alpha = 0.5f), RoundedCornerShape(50)),
                tint = MaterialTheme.colorScheme.primary,
            )
        }
        item.progress()?.let {
            LinearProgressIndicator(
                progress = { it },
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(4.dp),
                trackColor = Color.Black.copy(alpha = 0.5f),
                drawStopIndicator = {},
            )
        }
    }
}

/**
 * What the remote is on, in one line over a page full of pictures: its
 * name, and what it is.
 */
@Composable
fun TvFocusLine(modifier: Modifier = Modifier) {
    val item = LocalTvStage.current?.item
    Row(modifier.fillMaxWidth().height(40.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
        if (item == null) return@Row
        Text(
            item.title,
            Modifier.weight(1f, fill = false),
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val about = listOfNotNull(
            item.subtitle()?.takeIf { item.kind != Kind.MOVIE && item.kind != Kind.SHOW },
            item.facts(year = item.kind != Kind.ALBUM).ifEmpty { null },
        ).joinToString("  ·  ")
        Text(
            about,
            Modifier.padding(start = 16.dp),
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.78f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
