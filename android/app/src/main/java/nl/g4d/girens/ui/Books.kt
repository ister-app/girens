package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.material3.TextButton
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.R
import nl.g4d.girens.Core
import nl.g4d.girens.core.BookFormat
import nl.g4d.girens.core.BookInfo
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.ComicLibrary
import nl.g4d.girens.core.ComicSeries
import nl.g4d.girens.core.Item
import kotlin.math.roundToInt

/** Whether there is something of the book to read in the app: not on a television, which is too far away to read from. */
fun BookInfo.reads() = !Core.tv && files.any { it.format != BookFormat.OTHER }

/** How far the user is, when that is somewhere between the covers. */
private fun BookInfo.underway(): Float? = progress?.toFloat()?.takeIf { !finished && it > 0f && it < 1f }

/** The cover of a series of comics. */
@Composable
private fun SeriesCover(series: ComicSeries, modifier: Modifier = Modifier) {
    val cover = series.cover
    FetchedPicture("series|${series.id}".takeIf { cover != null }, series.coverBlur, modifier) { size ->
        Core.bridge.cover(series.id, cover.orEmpty(), size.width.toUInt(), size.height.toUInt())
    }
}

/** The series of a library of comics, as far as the grid was scrolled. */
@Composable
fun ComicsTab(model: AppModel, library: ComicLibrary) {
    val series = remember(library.id) { mutableStateListOf<ComicSeries>() }
    var total by remember(library.id) { mutableStateOf<Int?>(null) }
    // How many are wanted: more once the end of what is there shows.
    var wanted by remember(library.id) { mutableIntStateOf(PAGE) }
    LaunchedEffect(library.id, wanted) {
        while (series.size < wanted && (total == null || series.size < (total ?: 0))) {
            val page = try {
                Core.bridge.comicSeries(library.id, series.size.toUInt(), PAGE.toUInt())
            } catch (err: BridgeException) {
                total = total ?: 0
                return@LaunchedEffect
            }
            total = page.total.toInt()
            if (page.series.isEmpty()) {
                total = series.size
                break
            }
            series.addAll(page.series)
        }
    }
    val known = total
    when {
        known == null -> LazyVerticalGrid(GridCells.Adaptive(132.dp), contentPadding = PaddingValues(12.dp), userScrollEnabled = false) {
            items(12) { SkeletonCard(Modifier.padding(4.dp)) }
        }
        series.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.empty))
        }
        else -> LazyVerticalGrid(
            GridCells.Adaptive(132.dp),
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(12.dp),
        ) {
            itemsIndexed(series, key = { _, one -> one.id }) { index, one ->
                if (index >= series.size - 6 && series.size < known) {
                    LaunchedEffect(series.size) { wanted = series.size + PAGE }
                }
                Column(
                    Modifier
                        .padding(4.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .clickable { model.open(Page.Series(one)) },
                ) {
                    SeriesCover(one, Modifier.fillMaxWidth().aspectRatio(2f / 3f).clip(RoundedCornerShape(8.dp)))
                    Text(
                        one.title,
                        Modifier.padding(top = 6.dp, start = 2.dp, end = 2.dp),
                        style = MaterialTheme.typography.bodyMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        one.year?.toString().orEmpty(),
                        Modifier.padding(start = 2.dp, bottom = 6.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

private const val PAGE = 60

/** A series of comics: what it is and its volumes, each to read. */
@Composable
fun SeriesScreen(model: AppModel, brief: ComicSeries, padding: PaddingValues) {
    val version = model.homeVersion
    val asked by produceState<ComicSeries?>(null, brief.id, version) {
        value = try {
            Core.bridge.comicSeriesDetails(brief.id)
        } catch (err: BridgeException) {
            value
        }
    }
    val series = asked ?: brief
    LazyVerticalGrid(
        GridCells.Adaptive(132.dp),
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = 12.dp,
            end = 12.dp,
            top = padding.calculateTopPadding() + 8.dp,
            bottom = padding.calculateBottomPadding() + 16.dp,
        ),
    ) {
        item(key = "head", span = { GridItemSpan(maxLineSpan) }) {
            Column(Modifier.padding(horizontal = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(series.title, style = MaterialTheme.typography.headlineSmall)
                series.year?.let {
                    Text(it.toString(), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                series.summary?.takeIf { it.isNotBlank() }?.let {
                    Text(it, style = MaterialTheme.typography.bodyMedium)
                }
                // Manga reads the other way; the server guesses, the reader knows.
                FilterChip(
                    selected = series.rightToLeft,
                    onClick = { model.change { Core.bridge.setComicDirection(series.id, !series.rightToLeft) } },
                    label = { Text(stringResource(R.string.right_to_left)) },
                    enabled = asked != null,
                )
            }
        }
        if (asked == null) {
            items(6) { SkeletonCard(Modifier.padding(4.dp)) }
        }
        items(series.books, key = { it.item.id }) { book ->
            Column(Modifier.padding(4.dp)) {
                ItemCard(book.item.copy(watched = book.finished)) {
                    if (book.reads()) model.read(book.copy(rightToLeft = series.rightToLeft))
                }
                book.underway()?.let {
                    LinearProgressIndicator(progress = { it }, Modifier.fillMaxWidth().padding(horizontal = 2.dp))
                }
                KeepBook(model, book.copy(rightToLeft = series.rightToLeft))
            }
        }
    }
}

/**
 * The button to read a book with, on the page of one that can be read;
 * nothing for anything else.
 */
@Composable
fun BookReading(model: AppModel, item: Item) {
    if (!item.id.startsWith("book-")) return
    val version = model.homeVersion
    val asked by produceState<BookInfo?>(null, item.id, version) {
        value = try {
            Core.bridge.bookInfo(item.id)
        } catch (err: BridgeException) {
            value
        }
    }
    val book = asked?.takeIf { it.reads() } ?: return
    val underway = book.underway()
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        MainButton(onClick = { model.read(book) }, Modifier.fillMaxWidth()) {
            Text(
                if (underway != null) {
                    stringResource(R.string.read_on, (underway * 100).roundToInt())
                } else {
                    stringResource(R.string.read)
                },
            )
        }
        underway?.let { LinearProgressIndicator(progress = { it }, Modifier.fillMaxWidth()) }
        KeepBook(model, book)
    }
}

/**
 * Keeps an e-book or a comic on this device, to read without the server,
 * or no longer; nothing for a book that cannot be kept.
 */
@Composable
fun KeepBook(model: AppModel, book: BookInfo) {
    // Nothing is read on a television, so nothing is kept to read there.
    if (Core.tv) return
    val file = book.files.firstOrNull { it.format == BookFormat.EPUB }
        ?: book.files.firstOrNull { it.format == BookFormat.CBZ || it.format == BookFormat.PDF }
    if (file != null) {
        var fetching by remember(file.id) { mutableStateOf(false) }
        val kept = remember(file.id, model.downloadsVersion) { Core.bridge.isBookKept(file.id) }
        when {
            fetching -> LinearProgressIndicator(Modifier.fillMaxWidth())
            kept -> TextButton(onClick = {
                Core.bridge.forgetBook(file.id)
                model.keptChanged()
            }) { Text(stringResource(R.string.stop_keeping)) }
            else -> TextButton(onClick = {
                fetching = true
                model.act {
                    try {
                        if (file.format != BookFormat.EPUB) {
                            Core.bridge.keepComic(
                                book.item.id,
                                file.id,
                                file.nodeUrl,
                                book.item.title,
                                book.item.parentTitle,
                                book.rightToLeft,
                                book.location,
                                book.progress,
                            )
                        } else Core.bridge.keepBook(
                            book.item.id,
                            file.id,
                            file.nodeUrl,
                            book.item.title,
                            book.item.parentTitle,
                            file.readAloud,
                            book.location,
                            book.progress,
                        )
                    } finally {
                        fetching = false
                        model.keptChanged()
                    }
                }
            }) { Text(stringResource(R.string.keep_offline)) }
        }
    }
}
