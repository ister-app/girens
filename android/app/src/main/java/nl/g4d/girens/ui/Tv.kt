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

/**
 * For something to press that a page shows many of: the remote of a
 * television comes back to the one called `key` when the page shows again.
 */
fun Modifier.tvKey(key: String): Modifier = composed {
    val memory = LocalTvMemory.current ?: return@composed this
    val name = "${LocalTvRow.current}/$key"
    val requester = remember { FocusRequester() }
    LaunchedEffect(memory.arriving) {
        if (memory.arriving && memory.last == name && requester.requestFocus()) memory.arriving = false
    }
    focusRequester(requester).onFocusChanged { if (it.hasFocus) memory.last = name }
}

/** For what a page is mainly for: the remote of a television starts there, when it was not on the page before. */
fun Modifier.tvFirst(): Modifier = composed {
    val memory = LocalTvMemory.current ?: return@composed this
    val requester = remember { FocusRequester() }
    LaunchedEffect(memory.arriving) {
        val mine = memory.last == null || memory.last == FIRST
        if (memory.arriving && mine && requester.requestFocus()) memory.arriving = false
    }
    focusRequester(requester).onFocusChanged { if (it.hasFocus) memory.last = FIRST }
}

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
 * happens to lie nearest to where it came from.
 */
fun Modifier.tvEnter(at: FocusRequester): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val memory = LocalTvMemory.current
    // Not when the page puts the remote back where it was. What has `at`
    // may have scrolled out of the row: then the nearest takes it.
    focusProperties { onEnter = { if (memory?.arriving != true) runCatching { at.requestFocus() } } }.focusGroup()
}

/**
 * For a list beside something else: the remote of a television comes into
 * it at its beginning, the first thing in view, and not at what happens to
 * lie level with where it came from.
 */
fun Modifier.tvEnterTop(): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val memory = LocalTvMemory.current
    val whole = remember { FocusRequester() }
    // Asking the list itself to take the remote comes by here once more.
    val asking = remember { booleanArrayOf(false) }
    focusRequester(whole).focusProperties {
        onEnter = {
            if (!asking[0] && memory?.arriving != true) {
                asking[0] = true
                try {
                    whole.requestFocus()
                } finally {
                    asking[0] = false
                }
            }
        }
    }.focusGroup()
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

@Composable
fun rememberTvLead(): TvLead {
    val state = rememberLazyListState()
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
