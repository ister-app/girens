package nl.g4d.girens.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

private val handleHeight = 52.dp

/** How long the handle stays after the list came to rest. */
private const val LINGER = 1500L

/** What is on the same row as the first place in view. */
private fun LazyGridState.across(): Int {
    val seen = layoutInfo.visibleItemsInfo
    val row = seen.firstOrNull { it.index == firstVisibleItemIndex }?.row
    return seen.count { it.row == row }.coerceAtLeast(1)
}

/** The place at the top of the page, with how far it is out of view in the fraction. */
private fun LazyGridState.top(): Float {
    val high = layoutInfo.visibleItemsInfo.firstOrNull { it.index == firstVisibleItemIndex }?.size?.height ?: 0
    val gone = if (high > 0) (firstVisibleItemScrollOffset.toFloat() / high).coerceIn(0f, 1f) else 0f
    return firstVisibleItemIndex + gone * across()
}

/** The place at the top of the page when the list is at its end, by what is in view now. */
private fun LazyGridState.lastTop(): Float =
    (layoutInfo.totalItemsCount - layoutInfo.visibleItemsInfo.size + across()).coerceAtLeast(1).toFloat()

/** Brings the list to [part] of its length, from 0 to 1, where [last] is at the top at its end. */
private fun LazyGridState.goTo(part: Float, last: Float) {
    val total = layoutInfo.totalItemsCount
    if (total == 0) return
    if (part >= 1f) return requestScrollToItem(total - 1)
    val place = part * last
    val index = place.toInt().coerceIn(0, total - 1)
    // Within what is in view the list follows the finger by less than a row.
    val seen = layoutInfo.visibleItemsInfo
    val there = seen.firstOrNull { it.index == index }
    val within = there?.let { one ->
        val across = seen.count { it.row == one.row }.coerceAtLeast(1)
        ((one.column + place - index) / across).coerceIn(0f, 1f) * one.size.height
    }
    requestScrollToItem(index, within?.roundToInt() ?: 0)
}

/**
 * A handle at the side of a long [grid], to drag to any part of it at once.
 * It shows while the list moves and for a moment after that, and not for a
 * list that a few swipes go through. Goes over the grid, in the same box;
 * [padding] is what lies over the grid itself. While it is held, [label]
 * tells what is at the top, by the number of its place.
 */
@Composable
fun BoxScope.ScrollHandle(
    grid: LazyGridState,
    padding: PaddingValues = PaddingValues(),
    label: ((Int) -> String?)? = null,
) {
    // The remote of a television has nothing to drag with.
    if (LocalTv.current) return
    // The most that was in view at once: a page that begins with a large head shows little there.
    var most by remember(grid) { mutableIntStateOf(0) }
    LaunchedEffect(grid) { snapshotFlow { grid.layoutInfo.visibleItemsInfo.size }.collect { most = maxOf(most, it) } }
    val long by remember(grid) {
        derivedStateOf { grid.layoutInfo.totalItemsCount > maxOf(40, most * 4) }
    }
    var held by remember(grid) { mutableStateOf(false) }
    // Where the finger has the handle, also beyond the ends.
    var finger by remember(grid) { mutableFloatStateOf(0f) }
    var last by remember(grid) { mutableFloatStateOf(1f) }
    var shown by remember(grid) { mutableStateOf(false) }
    LaunchedEffect(grid) {
        snapshotFlow { grid.isScrollInProgress || held }.collectLatest { moves ->
            if (!moves) delay(LINGER)
            shown = moves
        }
    }
    var room by remember { mutableIntStateOf(0) }
    val free = (room - with(LocalDensity.current) { handleHeight.toPx() }).coerceAtLeast(1f)

    fun part(): Float = when {
        held -> finger.coerceIn(0f, 1f)
        !grid.canScrollBackward -> 0f
        !grid.canScrollForward -> 1f
        else -> (grid.top() / grid.lastTop()).coerceIn(0f, 1f)
    }

    Box(
        Modifier
            .align(Alignment.CenterEnd)
            .padding(padding)
            .padding(vertical = 4.dp)
            .fillMaxHeight()
            .onSizeChanged { room = it.height },
    ) {
        AnimatedVisibility(
            shown && long,
            Modifier.offset { IntOffset(0, (part() * free).roundToInt()) },
            enter = fadeIn(),
            exit = fadeOut(),
        ) {
            // Who has the screen read out goes through the list itself.
            Row(Modifier.clearAndSetSemantics {}, verticalAlignment = Alignment.CenterVertically) {
                if (held && label != null) {
                    val at by remember(grid) { derivedStateOf { grid.firstVisibleItemIndex } }
                    label(at)?.let { Label(it) }
                }
                Box(
                    Modifier
                        .size(44.dp, handleHeight)
                        // The edge of the screen is also where a swipe goes back.
                        .systemGestureExclusion()
                        .draggable(
                            rememberDraggableState { by ->
                                finger += by / free
                                grid.goTo(finger.coerceIn(0f, 1f), last)
                            },
                            Orientation.Vertical,
                            startDragImmediately = true,
                            onDragStarted = {
                                finger = part()
                                last = grid.lastTop()
                                held = true
                            },
                            onDragStopped = { held = false },
                        ),
                    contentAlignment = Alignment.CenterEnd,
                ) { Grip(held) }
            }
        }
    }
}

/** What there is to see of the handle, smaller than where a finger takes it. */
@Composable
private fun Grip(held: Boolean) {
    val colours = MaterialTheme.colorScheme
    Surface(
        Modifier.width(28.dp).height(handleHeight),
        shape = RoundedCornerShape(topStart = 14.dp, bottomStart = 14.dp),
        color = if (held) colours.primary else colours.surfaceContainerHighest,
        contentColor = if (held) colours.onPrimary else colours.onSurfaceVariant,
        shadowElevation = 3.dp,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            Icon(Icons.Default.KeyboardArrowUp, null, Modifier.size(20.dp))
            Icon(Icons.Default.KeyboardArrowDown, null, Modifier.size(20.dp))
        }
    }
}

@Composable
private fun Label(text: String) {
    Surface(
        Modifier.padding(end = 12.dp),
        shape = RoundedCornerShape(20.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHighest,
        shadowElevation = 3.dp,
    ) {
        Text(text, Modifier.padding(horizontal = 16.dp, vertical = 8.dp), style = MaterialTheme.typography.titleSmall, maxLines = 1)
    }
}
