package nl.g4d.girens.ui

import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import nl.g4d.girens.core.BridgeException

/** A page of a long list, and how many the server counts in all of it. */
class Answered<T>(val items: List<T>, val total: Int)

/**
 * A long list in pages, as far as they were fetched, and how long it is.
 * What was fetched is kept for when the user comes back to it.
 */
@Stable
class Listing<T>(val size: Int) {
    private val pages = mutableStateMapOf<Int, List<T>>()
    private val asked = mutableSetOf<Int>()

    /** How long the list is; nothing until the server told. */
    var total by mutableStateOf<Int?>(null)
        private set

    /** Which state of the list this is: another one after it was asked for again. */
    var round by mutableIntStateOf(0)
        private set

    operator fun get(index: Int): T? = pages[index / size]?.getOrNull(index % size)

    /** Whether the page of this place was fetched, also when nothing is on the place. */
    fun has(index: Int) = pages[index / size] != null

    /** Whether all of the list is there. */
    val whole get() = total?.let { all -> (0 until all step size).all { it / size in pages } } == true

    private fun length(page: Int, answer: Answered<T>, known: Int?): Int {
        // A page that is not full is the last, whatever the server counted.
        val end = page * size + answer.items.size
        return if (answer.items.size < size) minOf(end, known ?: end) else maxOf(answer.total, end)
    }

    /** Fetches the page this place is on, unless that was done. */
    internal suspend fun want(index: Int, ask: suspend (UInt, UInt) -> Answered<T>) {
        val page = index / size
        if (!asked.add(page)) return
        val mine = round
        try {
            val answer = ask((page * size).toUInt(), size.toUInt())
            // The list was asked for again meanwhile: this is of an older state.
            if (mine != round) return
            pages[page] = answer.items
            total = length(page, answer, total)
        } catch (err: BridgeException) {
            // Asked again when it comes in view again.
        } finally {
            // Also when the user left before the answer came.
            if (pages[page] == null) asked.remove(page)
        }
    }

    /**
     * Asks for the list again, or for the first time. What shows stays
     * until the new state of all of it is there.
     */
    internal suspend fun refresh(ask: suspend (UInt, UInt) -> Answered<T>) {
        val first = ask(0u, size.toUInt())
        var length = length(0, first, null)
        val shown = pages.keys.filter { it > 0 && it * size < length }
        val others = coroutineScope {
            shown.map { page ->
                async {
                    try {
                        page to ask((page * size).toUInt(), size.toUInt())
                    } catch (err: BridgeException) {
                        null
                    }
                }
            }.awaitAll().filterNotNull()
        }
        round++
        pages.clear()
        asked.clear()
        for ((page, answer) in others + (0 to first)) {
            pages[page] = answer.items
            asked += page
            if (page > 0) length = length(page, answer, length)
        }
        total = length
    }

    /** There is nothing to show, as the server gave no answer. */
    internal fun failed() {
        if (total == null) total = 0
    }
}

/** A [Listing] on a page, with how to fetch what of it comes in view. */
class Listed<T>(val listing: Listing<T>, private val fetch: suspend (Int) -> Unit) {
    val total get() = listing.total
    operator fun get(index: Int) = listing[index]

    /** Fetches what is on this place, once it is in view for more than a moment. */
    @Composable
    fun Wanted(index: Int) {
        if (listing.has(index)) return
        LaunchedEffect(listing, index / listing.size, listing.round) {
            delay(FLY_BY)
            fetch(index)
        }
    }
}

/** How long a place stays in view before what is on it is asked for. */
private const val FLY_BY = 120L

/**
 * The list that goes by the name [what], in pages of [size]. With [again]
 * it is asked for again when one of those changes and when the page comes
 * back; without, what was fetched holds.
 */
@Composable
fun <T> listed(
    what: String,
    vararg again: Any?,
    size: Int = 60,
    failed: (BridgeException) -> Unit = {},
    ask: suspend (UInt, UInt) -> Answered<T>,
): Listed<T> {
    val asking by rememberUpdatedState(ask)
    val listing = remember(what) {
        Answers.get<Listing<T>>("listing:$what") ?: Listing<T>(size).also { Answers.put("listing:$what", it) }
    }
    val scope = rememberCoroutineScope()
    LaunchedEffect(listing, *again) {
        if (again.isEmpty() && listing.total != null) return@LaunchedEffect
        try {
            listing.refresh { offset, count -> asking(offset, count) }
        } catch (err: BridgeException) {
            if (listing.total == null) failed(err)
            listing.failed()
        }
    }
    return remember(listing) {
        // Goes on when the place that asked is out of view again: the page may still be in it.
        Listed(listing) { index -> scope.launch { listing.want(index) { offset, count -> asking(offset, count) } } }
    }
}

/**
 * The places of a list in a grid: as many as there are, or as fill a
 * screen until that is known.
 */
fun <T> LazyGridScope.places(
    listed: Listed<T>,
    span: (LazyGridItemSpanScope.() -> GridItemSpan)? = null,
    key: ((T) -> Any)? = null,
    until: Int = 24,
    bone: @Composable (Int) -> Unit,
    content: @Composable (Int, T) -> Unit,
) {
    // Only when all of it is there: while parts are of an older state than
    // others, the same item can be on two places for a moment.
    val named = key?.takeIf { listed.listing.whole }
    items(
        listed.total ?: until,
        key = named?.let { name -> { index -> listed[index]?.let(name) ?: "place-$index" } },
        span = span?.let { { _ -> it() } },
    ) { index ->
        val item = listed[index]
        if (item != null) {
            content(index, item)
        } else if (!listed.listing.has(index)) {
            listed.Wanted(index)
            bone(index)
        }
    }
}
