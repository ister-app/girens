package nl.g4d.girens.ui

import androidx.compose.foundation.border
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.focus.FocusRequester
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
import androidx.compose.ui.graphics.Shape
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
        if (memory.arriving && memory.last == null && requester.requestFocus()) memory.arriving = false
    }
    focusRequester(requester)
}

/**
 * For a card: a rim around it while the remote of a television is on it,
 * or on something inside it. Goes before what clips the card.
 */
fun Modifier.tvFocus(shape: Shape): Modifier = composed {
    if (!LocalTv.current) return@composed this
    var focused by remember { mutableStateOf(false) }
    onFocusChanged { focused = it.hasFocus }
        .then(if (focused) Modifier.border(3.dp, MaterialTheme.colorScheme.primary, shape) else Modifier)
}
