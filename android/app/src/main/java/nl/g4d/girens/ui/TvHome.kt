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
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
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
    val rows = rememberScrollState()
    val scope = rememberCoroutineScope()
    // Where each row begins, as the page laid them out.
    val tops = remember { mutableStateMapOf<Int, Int>() }
    // The row the remote comes in goes to the top of the rows, by where it
    // lies in the page: so it is there to the dot, whatever the card does.
    fun top(row: Int): () -> Unit = { scope.launch { tops[row]?.let { rows.animateScrollTo(it) } } }
    fun Modifier.row(index: Int) = onGloballyPositioned { tops[index] = it.positionInParent().y.roundToInt() }
    // What the user is in the middle of may come after the libraries, when the
    // remote is on one of those already: it goes to the first row then, the
    // one the page begins with. Not once the user has pressed anything.
    val waited = remember { onDeck == null }
    var pressed by remember { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().padding(top = padding.calculateTopPadding()).onPreviewKeyEvent {
            pressed = true
            false
        },
    ) {
        TvFeatured(stage?.item, waits = onDeck == null, Modifier.fillMaxWidth().height(FEATURED))
        // All the rows are there from the start, not only those in view: the
        // remote can go on to the next one while the page still moves, however
        // fast it is pressed.
        TvStill {
            Column(Modifier.fillMaxSize().verticalScroll(rows)) {
                Box(Modifier.row(0)) {
                    TvShelf(
                        stringResource(R.string.continue_watching),
                        onDeck,
                        DECK,
                        wide = true,
                        bones = 16f / 9f,
                        onRow = top(0),
                        claims = waited && !pressed,
                    ) { model.open(Page.Details(it)) }
                }
                model.sections.forEachIndexed { index, section ->
                    key(section.id) {
                        val newest by answered("newest:${section.id}:$NEWEST", version) {
                            Core.bridge.sectionNewest(section.id, section.kind, NEWEST)
                        }
                        Box(Modifier.row(index + 1)) {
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
                    }
                }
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
                Box(Modifier.row(model.sections.size + 1)) {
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
                // Room for the last row to come to the top as well.
                Spacer(Modifier.height(280.dp))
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
    claims: Boolean = false,
    onMore: (() -> Unit)? = null,
    action: (@Composable () -> Unit)? = null,
    onClick: (Item) -> Unit,
) {
    if (items != null && items.isEmpty() && action == null) return
    // The card the remote comes on is the first of its row, as long as the
    // row goes on, and its row the first of the rows.
    val lead = rememberTvLead()
    // The row takes the remote when it comes later than the rest and is to be the first.
    if (claims && !items.isNullOrEmpty()) {
        LaunchedEffect(Unit) {
            repeat(10) {
                if (runCatching { lead.enter.requestFocus() }.getOrDefault(false)) return@LaunchedEffect
                delay(60)
            }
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
                Modifier.tvEnter(lead.enter),
                lead.state,
                // The card the remote is on is larger than its place.
                contentPadding = PaddingValues(horizontal = EDGE, vertical = GROWS),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                userScrollEnabled = items != null,
            ) {
                if (items == null) {
                    items(8) { Box(Modifier.width(height * bones).height(height).bone(tvCorner)) }
                } else {
                    itemsIndexed(items, key = { _, it -> it.id }) { index, item ->
                        TvRow(title) { TvCard(item, height, wide, lead.at(index, onRow)) { onClick(item) } }
                    }
                    if (onMore != null) {
                        item(key = "more") {
                            TvRow(title) {
                                Column(
                                    lead.at(items.size, onRow)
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
