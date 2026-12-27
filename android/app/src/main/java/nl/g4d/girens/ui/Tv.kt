package nl.g4d.girens.ui

import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.material3.SheetState
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.focusProperties
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.restoreFocusedChild
import androidx.compose.ui.focus.saveFocusedChild
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import kotlin.math.roundToInt
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RippleConfiguration
import androidx.compose.material.ripple.RippleAlpha
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.unit.dp

/**
 * How anything that can be pressed shows that the remote of a television
 * is on it: a good deal lighter than under a finger, to be seen from a couch.
 */
val TvRipple = RippleConfiguration(
    rippleAlpha = RippleAlpha(draggedAlpha = 0.16f, focusedAlpha = 0.26f, hoveredAlpha = 0.08f, pressedAlpha = 0.16f),
)

/**
 * Where on a page the remote of a television was, to put it back there
 * when the page shows again: lists do not keep that by themselves.
 */
@Stable
class TvMemory(private val kept: MutableState<String?>) {
    /** What had the remote last, by the name it gave itself. */
    var last: String?
        get() = kept.value
        set(value) { kept.value = value }

    /** The page has just come on screen, and nothing on it has the remote yet. */
    var arriving by mutableStateOf(true)

    /** What of the page can take the remote now, by its name. */
    private val there = mutableMapOf<String, FocusRequester>()

    /** What had the remote last in each row, by the name of the row. */
    private val lastIn = mutableMapOf<String, String>()

    /** The row and the name of what has the remote, when that has a name. */
    private var on: Pair<String, String>? = null

    fun shows(name: String, requester: FocusRequester) {
        there[name] = requester
    }

    fun hides(name: String, requester: FocusRequester) {
        if (there[name] === requester) there.remove(name)
    }

    /** What is called `name` in `row` got the remote, or lost it. */
    fun has(row: String, name: String, focused: Boolean) {
        if (focused) {
            on = row to name
            last = name
            lastIn[row] = name
        } else if (on?.second == name) {
            on = null
        }
    }

    /** Whether the remote is on something with a name, in `row` or with `null` anywhere. */
    fun named(row: String?): Boolean = on != null && (row == null || on?.first == row)

    /** The remote left `row` from something without a name: the name it had there before is of no use. */
    fun forget(row: String) {
        lastIn.remove(row)
    }

    /** Gives the remote to what is called `name`, when that is on the page now. */
    fun to(name: String?): Boolean {
        val requester = there[name ?: return false] ?: return false
        return runCatching { requester.requestFocus() }.getOrDefault(false)
    }

    /** Gives the remote to what had it last in `row`, or with `null` on the page. */
    fun back(row: String?): Boolean = to(if (row == null) last else lastIn[row])
}

/** The memory of the page that shows; none where there is no television. */
val LocalTvMemory = compositionLocalOf<TvMemory?> { null }

/** The row a card is in: the same item may be in more than one. */
val LocalTvRow = compositionLocalOf { "" }

/** What is in `content` is in the row called `name`, for [tvKey]. */
@Composable
fun TvRow(name: String, content: @Composable () -> Unit) {
    if (LocalTvMemory.current == null) content() else CompositionLocalProvider(LocalTvRow provides name, content = content)
}

/** For something of a page with a name of its own in `row`: the remote can be sent back to it. */
private fun Modifier.tvNamed(row: String, name: String, mine: (TvMemory) -> Boolean): Modifier = composed {
    val memory = LocalTvMemory.current ?: return@composed this
    val requester = remember { FocusRequester() }
    DisposableEffect(memory, name) {
        memory.shows(name, requester)
        onDispose {
            memory.hides(name, requester)
            memory.has(row, name, false)
        }
    }
    LaunchedEffect(memory.arriving) {
        if (memory.arriving && mine(memory) && requester.requestFocus()) memory.arriving = false
    }
    focusRequester(requester).onFocusChanged { memory.has(row, name, it.hasFocus) }
}

/**
 * For something to press that a page shows many of: the remote of a
 * television comes back to the one called `key` when the page shows again,
 * and when it comes back into the row it is in.
 */
fun Modifier.tvKey(key: String): Modifier = composed {
    val row = LocalTvRow.current
    val name = "$row/$key"
    tvNamed(row, name) { it.last == name }
}

/** For what a page is mainly for: the remote of a television starts there, when it was not on the page before. */
fun Modifier.tvFirst(): Modifier = composed { tvNamed(LocalTvRow.current, FIRST) { it.last == null || it.last == FIRST } }

/** The name of what a page is mainly for, among those of [tvKey]. */
private const val FIRST = "first"

/**
 * For what holds fields to type in: a field keeps up and down for moving
 * within its text, which leaves the remote of a television stuck in it.
 * Here those go on to what is above and below the field.
 */
fun Modifier.tvFields(): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val focus = LocalFocusManager.current
    onPreviewKeyEvent { event ->
        val to = when (event.key) {
            Key.DirectionDown -> FocusDirection.Down
            Key.DirectionUp -> FocusDirection.Up
            else -> return@onPreviewKeyEvent false
        }
        // The same way as without this, for all that is not a field.
        event.type == KeyEventType.KeyDown && focus.moveFocus(to)
    }
}

/**
 * For what lies over a page, like a player: the remote of a television
 * stays in it, and does not wander off to the page underneath.
 */
fun Modifier.tvTrap(): Modifier = composed {
    if (!LocalTv.current) return@composed this
    focusProperties { onExit = { cancelFocusChange() } }.focusGroup()
}

/**
 * For a row of things to choose from: the remote of a television comes
 * into it at what has `at`, the one that is chosen, and not at what
 * happens to lie nearest to where it came from. With `ends` nothing is to
 * the right of the row: the remote stays on its last one.
 */
fun Modifier.tvEnter(at: FocusRequester, ends: Boolean = false): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val memory = LocalTvMemory.current
    // Asking for the chosen one comes by here once more.
    val asking = remember { booleanArrayOf(false) }
    // Not when the page puts the remote back where it was. What has `at`
    // may have scrolled out of the row: then the nearest takes it.
    focusProperties {
        onEnter = {
            if (!asking[0] && memory?.arriving != true) {
                asking[0] = true
                try {
                    runCatching { at.requestFocus() }
                } finally {
                    asking[0] = false
                }
            }
        }
        if (ends) onExit = { if (requestedFocusDirection == FocusDirection.Right) cancelFocusChange() }
    }.focusGroup()
}

/**
 * For a part of a page the remote of a television walks through, like a
 * row, a list or what stands beside one: the remote comes back into it
 * where it left it. The first time it comes in at `first`; without one at
 * the beginning of the part with `top`, or else at what lies nearest.
 * `row` is the name its cards go by ([TvRow]). With `ends` nothing is to
 * the right of it: the remote stays in it at its last card, and does not
 * jump to something that happens to lie further up or down the screen.
 * With `beside` the part has things standing at its left, which go by
 * that row name: left goes to the one of them the remote left, or the
 * first time to `besideFirst`. Those are not a part themselves: within a
 * part the remote looks no further than the part, so that right from the
 * lowest of them would find one higher up and not the list.
 */
fun Modifier.tvPart(
    row: String? = "",
    first: FocusRequester? = null,
    top: Boolean = false,
    ends: Boolean = false,
    self: FocusRequester? = null,
    beside: String? = null,
    besideFirst: FocusRequester? = null,
): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val memory = LocalTvMemory.current
    val whole = self ?: remember { FocusRequester() }
    // Asking something in the part to take the remote comes by here once more.
    val asking = remember { booleanArrayOf(false) }
    // Whether the remote left from something without a name, which the part itself keeps.
    val nameless = remember { booleanArrayOf(false) }
    focusRequester(whole).focusProperties {
        onEnter = {
            if (!asking[0] && memory?.arriving != true) {
                asking[0] = true
                try {
                    val back = if (nameless[0]) {
                        runCatching { whole.restoreFocusedChild() }.getOrDefault(false)
                    } else {
                        memory?.back(row) == true
                    }
                    if (!back) {
                        if (first != null) runCatching { first.requestFocus() } else if (top) runCatching { whole.requestFocus() }
                    }
                } finally {
                    asking[0] = false
                }
            }
        }
        onExit = {
            if (ends && requestedFocusDirection == FocusDirection.Right) {
                cancelFocusChange()
            } else {
                nameless[0] = memory?.named(row) != true && runCatching { whole.saveFocusedChild() }.getOrDefault(false)
                if (nameless[0] && row != null) memory?.forget(row)
                if (beside != null && requestedFocusDirection == FocusDirection.Left && memory?.back(beside) != true) {
                    runCatching { besideFirst?.requestFocus() }
                }
            }
        }
    }.focusGroup()
}

/** A row of cards called `name`: comes in where it was left, or at `first`, and ends at its last card. */
fun Modifier.tvRow(name: String, first: FocusRequester): Modifier = tvPart(name, first, ends = true)

/**
 * For a list beside something else: the remote of a television comes into
 * it where it left it, or at its beginning, the first thing in view, and
 * not at what happens to lie level with where it came from.
 */
fun Modifier.tvEnterTop(beside: String? = null, besideFirst: FocusRequester? = null): Modifier = composed {
    tvPart(LocalTvRow.current, top = true, ends = true, beside = beside, besideFirst = besideFirst)
}

/**
 * For something with nothing to the right of it: the remote of a
 * television stays on it, and does not jump to what happens to lie to the
 * right further up or down the screen.
 */
fun Modifier.tvEnds(): Modifier = composed {
    if (!LocalTv.current) return@composed this
    focusProperties { right = FocusRequester.Cancel }
}

/**
 * For a line as wide as its list, with or without something to press at
 * its end, like a menu: the remote of a television goes from the line into
 * that with right, and back with left. Nothing else is to the right of it.
 */
fun Modifier.tvInto(): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val focus = LocalFocusManager.current
    // On the line itself, or on what is in it.
    var own by remember { mutableStateOf(false) }
    var within by remember { mutableStateOf(false) }
    onFocusChanged {
        own = it.isFocused
        within = it.hasFocus && !it.isFocused
    }.onKeyEvent { event ->
        when {
            event.type != KeyEventType.KeyDown -> false
            event.key == Key.DirectionRight && own -> {
                focus.moveFocus(FocusDirection.Enter)
                true
            }
            event.key == Key.DirectionLeft && within -> focus.moveFocus(FocusDirection.Exit)
            else -> false
        }
    }
}

/**
 * A row of cards on a television, moved by the place of the card the
 * remote is on: that card is the first in view, as long as the row goes
 * on, and the remote comes into the row at its first card in view.
 */
@Stable
class TvLead(val state: LazyListState, private val scope: CoroutineScope) {
    /** For the row: where the remote comes into it. */
    val enter = FocusRequester()
    private val first by derivedStateOf { state.layoutInfo.visibleItemsInfo.firstOrNull { it.offset >= 0 }?.index ?: 0 }

    /** For the card at `index` of the row; `onRow` hears that the remote is in the row. */
    fun at(index: Int, onRow: (() -> Unit)? = null): Modifier =
        (if (index == first) Modifier.focusRequester(enter) else Modifier).onFocusChanged {
            if (it.hasFocus) {
                onRow?.invoke()
                scope.launch { state.animateScrollToItem(index) }
            }
        }
}

/**
 * Rows under each other on a television, all of them there from the
 * start: the row the remote comes in goes to the top, by where it lies in
 * the page. So it is there to the dot, whatever the card in it does, and
 * the page moves once and one way. What shows them does so in [TvStill].
 */
@Stable
class TvRows(val scroll: ScrollState, private val scope: CoroutineScope) {
    /** Where each row begins, as the page laid them out. */
    private val tops = mutableMapOf<Any, Int>()

    /** For what holds the row called `key`, straight in what scrolls. */
    fun place(key: Any): Modifier = Modifier.onGloballyPositioned { tops[key] = it.positionInParent().y.roundToInt() }

    /** What the row called `key` does when the remote comes in it. */
    fun top(key: Any): () -> Unit = {
        tops[key]?.let { to -> if (scroll.value != to || scroll.isScrollInProgress) scope.launch { scroll.animateScrollTo(to) } }
    }
}

@Composable
fun rememberTvRows(): TvRows {
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    return remember(scroll, scope) { TvRows(scroll, scope) }
}

@Composable
fun rememberTvLead(begins: Int = 0): TvLead {
    val state = rememberLazyListState(begins)
    val scope = rememberCoroutineScope()
    return remember(state, scope) { TvLead(state, scope) }
}

/**
 * For a card: a rim around it while the remote of a television is on it,
 * or on something inside it. Goes before what clips the card.
 */
fun Modifier.tvFocus(shape: Shape, colour: Color = Color.Unspecified): Modifier = composed {
    if (!LocalTv.current) return@composed this
    var focused by remember { mutableStateOf(false) }
    val rim = colour.takeOrElse { MaterialTheme.colorScheme.primary }
    onFocusChanged { focused = it.hasFocus }
        .then(if (focused) Modifier.border(3.dp, rim, shape) else Modifier)
}

/**
 * A sheet that comes up from below. With a remote it is open as far as it
 * goes and cannot be dragged: moving up through what it lists would drag it
 * down, out of sight, and its handle would be one more thing to pass.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(
    onDismissRequest: () -> Unit,
    sheetState: SheetState? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val tv = LocalTv.current
    ModalBottomSheet(
        onDismissRequest = onDismissRequest,
        sheetState = sheetState ?: rememberModalBottomSheetState(skipPartiallyExpanded = tv),
        sheetGesturesEnabled = !tv,
        dragHandle = if (tv) null else ({ BottomSheetDefaults.DragHandle() }),
        content = content,
    )
}
