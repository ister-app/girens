package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.key
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Section
import android.content.Context
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.produceState
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import nl.g4d.girens.core.Discover
import nl.g4d.girens.core.Sort

private const val PAGE = 60

/** The pages of a library that were fetched, and how long it is. */
private class Listing {
    val pages = mutableStateMapOf<Int, List<Item>>()
    val asked = mutableSetOf<Int>()
    val total = mutableStateOf<Int?>(null)
}

/**
 * A library as a grid of covers, or a list when it is browsed by its
 * tracks, fetched a page at a time. `of` is the kind of items to show when
 * that is not what the library holds itself.
 */
@Composable
fun LibraryScreen(model: AppModel, section: Section, padding: PaddingValues, of: Kind? = null, sort: String? = null) {
    val shown = listOf(section.id, of, sort, model.libraryVersion)
    // The library in pages of [PAGE], each asked for when one of its places
    // comes in view: the grid is as long as the library from the start.
    // What was fetched is kept for when the user comes back to the library.
    val listing = remember(shown) {
        Answers.get<Listing>("grid:$shown") ?: Listing().also { Answers.put("grid:$shown", it) }
    }
    val pages = listing.pages
    val asked = listing.asked
    val total = listing.total
    val scope = rememberCoroutineScope()

    fun want(page: Int) {
        if (!asked.add(page)) return
        scope.launch {
            try {
                val answer = Core.bridge.sectionItems(section.id, of, (page * PAGE).toUInt(), PAGE.toUInt(), sort)
                pages[page] = answer.items
                // A page that is not full is the last, whatever the server counted.
                val end = page * PAGE + answer.items.size
                val counted = answer.total.toInt()
                total.value = when {
                    answer.items.size < PAGE -> minOf(end, total.value ?: end)
                    else -> maxOf(counted, end)
                }
            } catch (err: BridgeException) {
                asked.remove(page)
                if (total.value == null) {
                    model.messages.tryEmit(err.message.orEmpty())
                    total.value = 0
                }
            } finally {
                // Left before the answer came: asked again when the user is back.
                if (pages[page] == null) asked.remove(page)
            }
        }
    }
    LaunchedEffect(shown) { want(0) }

    val all = total.value
    if (all == 0) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(stringResource(R.string.empty)) }
        return
    }
    // Tracks are told apart by their names: a line each.
    val lines = of == Kind.TRACK
    val wide = section.kind == Kind.CLIP || of == Kind.EPISODE
    val ratio = when {
        wide -> 16f / 9f
        // Books come as albums, with a cover that stands upright.
        section.id.startsWith("book-") -> 2f / 3f
        section.kind == Kind.ARTIST || section.kind == Kind.ALBUM || section.kind == Kind.TRACK -> 1f
        section.kind == Kind.PHOTO -> 1f
        else -> 2f / 3f
    }
    val tv = LocalTv.current
    // On a television the pictures stand alone, and what the remote is on is told above them.
    val alone = tv && !lines && section.kind != Kind.PHOTO
    Column(Modifier.fillMaxSize().padding(padding)) {
    if (alone) TvFocusLine()
    LazyVerticalGrid(
        // Clips and episodes have wide pictures, which want more room than posters.
        GridCells.Adaptive(
            when {
                lines -> 340.dp
                alone -> if (wide) 180.dp else 118.dp
                wide -> 156.dp
                else -> 104.dp
            },
        ),
        // On a television the remote comes into it where it left it, or at its beginning.
        Modifier.fillMaxSize().tvEnterTop(),
        // A line keeps its own distance.
        contentPadding = PaddingValues(if (lines) 0.dp else 16.dp),
        horizontalArrangement = Arrangement.spacedBy(if (lines) 0.dp else if (alone) 14.dp else 12.dp),
        verticalArrangement = Arrangement.spacedBy(if (lines) 0.dp else if (alone) 14.dp else 12.dp),
        userScrollEnabled = all != null,
    ) {
        // Until the server told how many there are: a screen of bones.
        items(all ?: 24) { index ->
            val page = index / PAGE
            val held = pages[page]
            val item = held?.getOrNull(index % PAGE)
            when {
                item != null && lines -> ItemLine(item, numbered = false, menu = { LineMenu(model, item) }) { model.play(item) }
                item != null && alone -> TvPicture(item, wide, Modifier.fillMaxWidth().aspectRatio(item.tvRatio(wide))) {
                    model.open(Page.Details(item))
                }
                item != null -> ItemCard(item, still = true) { model.open(Page.Details(item)) }
                held == null -> {
                    // Not for places that only fly by.
                    LaunchedEffect(shown, page) {
                        delay(120)
                        want(page)
                    }
                    if (lines) SkeletonLine() else if (alone) Box(Modifier.fillMaxWidth().aspectRatio(ratio).bone(tvCorner)) else SkeletonCard(ratio = ratio)
                }
            }
        }
    }
    }
}


/** What the items of this kind are called together. */
@Composable
private fun Kind.shownTitle() = stringResource(
    when (this) {
        Kind.ARTIST -> R.string.artists
        Kind.ALBUM -> R.string.albums
        Kind.TRACK -> R.string.tracks
        Kind.EPISODE -> R.string.episodes
        else -> R.string.shows
    },
)

/** The name of an order to sort by: ours for the ones every server has. */
@Composable
private fun Sort.shownTitle() = when (key) {
    "titleSort" -> stringResource(R.string.sort_title)
    "originallyAvailableAt", "year" -> stringResource(R.string.sort_year)
    "addedAt" -> stringResource(R.string.sort_added)
    else -> title
}

/**
 * The bar of the library tab: looking in the library, playing it shuffled,
 * the order to browse it in and asking the server again.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryTopBar(model: AppModel) {
    val section = model.librarySection ?: model.sections.firstOrNull()
    var menu by remember { mutableStateOf(false) }
    val of = section?.let(model::browsedBy)
    val sorts by produceState(emptyList<Sort>(), section?.id, of) {
        value = try {
            section?.let { Core.bridge.sectionSorts(it.id, of) }.orEmpty()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    // Who runs the server may have it follow another podcast.
    var adds by remember { mutableStateOf(false) }
    val admin by produceState(false, section?.id) {
        value = section?.id?.startsWith("podcast-") == true && try {
            Core.bridge.isAdmin()
        } catch (err: BridgeException) {
            false
        }
    }
    if (adds) AddPodcastSheet(model) { adds = false }
    TopAppBar(
        colors = barColours(),
        title = { Text(stringResource(R.string.library)) },
        actions = {
            if (section == null || model.inPhotos || model.inComics != null) return@TopAppBar
            if (admin) {
                IconButton(onClick = { adds = true }) {
                    Icon(Icons.Default.Add, stringResource(R.string.add_podcast))
                }
            }
            IconButton(onClick = { model.searchIn(section) }) {
                Icon(Icons.Default.Search, stringResource(R.string.search))
            }
            if (model.canViews && Core.bridge.viewKinds(section.id).isNotEmpty()) {
                IconButton(onClick = { model.showsViews = section }) {
                    Icon(Icons.AutoMirrored.Filled.List, stringResource(R.string.views))
                }
            }
            IconButton(onClick = { model.shuffle(section) }) {
                Icon(painterResource(R.drawable.ic_shuffle), stringResource(R.string.shuffle_library))
            }
            if (model.browsing && sorts.isNotEmpty()) {
                val current = model.sortOf(section)
                IconButton(onClick = { menu = true }) {
                    Icon(painterResource(R.drawable.ic_sort), stringResource(R.string.sort))
                }
                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                    for (sort in sorts) {
                        val chosen = current?.substringBefore(':') == sort.key
                        val descending = if (chosen) current.endsWith(":desc") else sort.descendingByDefault
                        DropdownMenuItem(
                            text = { Text(sort.shownTitle()) },
                            trailingIcon = {
                                if (chosen) {
                                    Icon(
                                        if (descending) Icons.Default.KeyboardArrowDown else Icons.Default.KeyboardArrowUp,
                                        stringResource(if (descending) R.string.descending else R.string.ascending),
                                    )
                                }
                            },
                            // Choosing the order that is in use turns it around.
                            onClick = {
                                menu = false
                                val down = if (chosen) !descending else sort.descendingByDefault
                                model.sort(section, "${sort.key}:${if (down) "desc" else "asc"}")
                            },
                        )
                    }
                }
            }
            IconButton(onClick = model::refreshLibrary) {
                Icon(Icons.Default.Refresh, stringResource(R.string.refresh))
            }
        },
    )
}

/**
 * The library tab: the libraries of the server to choose from, and of one
 * of them what there is to discover or all it holds.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryTab(model: AppModel, server: String, padding: PaddingValues) {
    val section = model.librarySection ?: model.sections.firstOrNull()
    // A library opens on what there is to discover in it. Not again when the
    // tab shows once more, back from an item: the user is where they were.
    LaunchedEffect(server) {
        if (model.libraryServer != server) {
            model.libraryServer = server
            model.browsing = false
        }
    }
    // What the library was browsed by last, and in which order.
    LaunchedEffect(section?.uuid, section?.let(model::browsedBy)) { section?.let { model.recallView(it) } }
    Column(Modifier.fillMaxSize().padding(padding)) {
        // The remote of a television comes among them at the one that shows.
        val shown = remember { FocusRequester() }
        fun Modifier.shown(mine: Boolean) = if (mine) focusRequester(shown) else this
        LazyRow(
            Modifier.tvEnter(shown, ends = true),
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(model.sections, key = { it.id }) { one ->
                FilterChip(
                    modifier = Modifier.shown(one.id == section?.id && !model.inPhotos && model.inComics == null),
                    selected = one.id == section?.id && !model.inPhotos && model.inComics == null,
                    onClick = {
                        if (one.id != section?.id) model.browsing = false
                        model.librarySection = one
                        model.inPhotos = false
                        model.inComics = null
                    },
                    label = { Text(one.title) },
                )
            }
            items(model.comicLibraries, key = { "comics-${it.id}" }) { comics ->
                FilterChip(
                    modifier = Modifier.shown(model.inComics?.id == comics.id),
                    selected = model.inComics?.id == comics.id,
                    onClick = {
                        model.inComics = comics
                        model.inPhotos = false
                    },
                    label = { Text(comics.title) },
                )
            }
            if (model.photoConfig?.available == true) {
                item(key = "photos") {
                    FilterChip(
                        modifier = Modifier.shown(model.inPhotos),
                        selected = model.inPhotos,
                        onClick = {
                            model.inPhotos = true
                            model.inComics = null
                        },
                        label = { Text(stringResource(R.string.photos)) },
                    )
                }
            }
        }
        if (model.inPhotos) {
            PhotosTab(model)
            return@Column
        }
        model.inComics?.let {
            ComicsTab(model, it)
            return@Column
        }
        // One row chooses what shows below it: what the library suggests,
        // or the library itself by one of the kinds it can be browsed by.
        val kinds = section?.kinds?.ifEmpty { listOf(section.kind) }.orEmpty()
        val by = section?.let { model.browsedBy(it) ?: it.kind }
        val chosen = remember { FocusRequester() }
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).tvEnter(chosen, ends = true)) {
            SegmentedButton(
                modifier = if (!model.browsing) Modifier.focusRequester(chosen) else Modifier,
                selected = !model.browsing,
                onClick = { model.browsing = false },
                shape = SegmentedButtonDefaults.itemShape(0, kinds.size + 1),
                // No mark: four names side by side need the room.
                icon = {},
            ) { Text(stringResource(R.string.discover), maxLines = 1, overflow = TextOverflow.Ellipsis) }
            for ((index, kind) in kinds.withIndex()) {
                SegmentedButton(
                    modifier = if (model.browsing && kind == by) Modifier.focusRequester(chosen) else Modifier,
                    selected = model.browsing && kind == by,
                    onClick = {
                        section?.let { model.browseBy(it, kind) }
                        model.browsing = true
                    },
                    shape = SegmentedButtonDefaults.itemShape(index + 1, kinds.size + 1),
                    icon = {},
                ) {
                    Text(
                        if (section?.kinds.isNullOrEmpty()) stringResource(R.string.all_of) else kind.shownTitle(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        when {
            section == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.empty))
            }
            // Until it is known what to browse it by there is nothing to ask for.
            model.browsing && section.uuid !in model.views -> Unit
            model.browsing ->
                LibraryScreen(model, section, PaddingValues(0.dp), model.browsedBy(section), model.sortOf(section))
            else -> DiscoverScreen(model, section)
        }
    }
}

/** How many items a row of the discover view asks for. */
private const val ROW = 16u

/**
 * What a library suggests: where the user can go on, what was added last
 * and what the user played last, played most and rated highest.
 */
@Composable
private fun DiscoverScreen(model: AppModel, section: Section) {
    val shown = section.id to model.libraryVersion + model.homeVersion
    suspend fun asked(ask: suspend () -> List<Item>): List<Item> = try {
        ask()
    } catch (err: BridgeException) {
        emptyList()
    }
    val onDeck by answered("deck:${section.id}", shown) { Core.bridge.sectionOnDeck(section.id) }
    val newest by answered("newest:${section.id}:$ROW", shown) {
        Core.bridge.sectionNewest(section.id, section.kind, ROW)
    }
    // What the server found last time shows at once: it takes its time over this
    // one, and until it answers these rows are not there to go to.
    val own by produceState(Answers.get<Discover>("discover:${section.id}"), shown) {
        try {
            value = Core.bridge.sectionDiscover(section.id, section.kind, ROW).also { Answers.put("discover:${section.id}", it) }
        } catch (err: BridgeException) {
            // What was shown stays; without it there is nothing to wait for.
            if (value == null) value = Discover(emptyList(), emptyList(), emptyList())
        }
    }
    val bones = if (section.kind == Kind.CLIP) 16f / 9f else section.ratio()
    val lists = own
    val rows = listOf(
        R.string.continue_watching to onDeck,
        R.string.recently_added to newest,
        R.string.recently_played to lists?.recentlyPlayed,
        R.string.most_played to lists?.mostPlayed,
        R.string.highest_rated to lists?.highestRated,
    ).filter { it.second?.isNotEmpty() != false }
    if (rows.isEmpty()) {
        Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.nothing_to_discover))
        }
        return
    }
    if (LocalTv.current) {
        // On a television all the rows are there, not only those in view: the
        // remote can go on to the next one while the page still moves.
        // Room below, so that the last row comes as high as the others.
        // The row the remote comes in is the first in view.
        // Moved by the row alone, not by the card in it besides: the page
        // would go to the card first and then back to the heading of its row.
        val under = rememberTvRows()
        TvStill {
            Column(Modifier.fillMaxSize().verticalScroll(under.scroll).padding(bottom = 300.dp)) {
                for ((title, items) in rows) key(title) {
                    Box(under.place(title)) {
                        ItemRow(stringResource(title), items, bones = bones, onRow = under.top(title)) { model.open(Page.Details(it)) }
                    }
                }
            }
        }
        return
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        items(rows, key = { it.first }) { (title, items) ->
            ItemRow(stringResource(title), items, bones = bones) { model.open(Page.Details(it)) }
        }
    }
}
