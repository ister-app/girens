package nl.g4d.girens.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.LocalPinnableContainer
import androidx.compose.ui.layout.PinnableContainer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Item
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign

/** How high a line of the queue is: all the same, so that a drag can be counted in lines. */
val QUEUE_LINE = 60.dp

/** How long a line takes to slide to its place, in milliseconds. */
private const val SLIDE = 160

/** The key of the line at `index` of the queue in its list, by which the list finds it back. */
fun queueKey(index: Int): String = "queued-$index"

/**
 * What is being done to the lines of the queue: one is dragged to another
 * place, the lines it passes making room; one is slid aside, to take it
 * out; or one was taken out, and the lines under it close the gap. The
 * lines slide to where they will be first, and only then is the queue
 * itself changed: nothing is seen to move at that moment.
 */
class QueueDrag(private val model: AppModel, private val scope: CoroutineScope, private val list: LazyListState) {
    /** The line that is dragged, how far it is from its own place, and where it would land. */
    var index by mutableStateOf<Int?>(null)
        private set
    var offset by mutableFloatStateOf(0f)
        private set
    private var to by mutableIntStateOf(0)

    /** The line that is slid aside, and how far. */
    var slid by mutableStateOf<Int?>(null)
        private set
    var across by mutableFloatStateOf(0f)
        private set

    /** The line that was taken out, while the ones under it close the gap. */
    var gone by mutableStateOf<Int?>(null)
        private set

    /** The line the remote of a television is to be on, after it moved one. */
    var focus by mutableStateOf<Int?>(null)

    /** Called when a line was taken out, to offer to put it back. */
    var onRemoved: () -> Unit = {}

    /** Which way the places in the queue count down the screen: -1 among what played, of which the last comes first. */
    private var way = 1

    /** Let go of: it slides to where it lands. */
    private var dropped = false
    private var line = 0f
    private var among = 0..0
    private var pinned: PinnableContainer.PinnedHandle? = null
    private var rolling: Job? = null

    val busy: Boolean get() = index != null || slid != null || gone != null

    /** How far the line at `at` is out of its place to make room, when it is not the one that is held. */
    fun room(at: Int, line: Float): Float {
        gone?.let { return if ((at - it) * way > 0) -line else 0f }
        val from = index ?: return 0f
        return when (at) {
            in (from + 1)..to -> -line * way
            in to until from -> line * way
            else -> 0f
        }
    }

    private fun wayAt(at: Int): Int = if (at < (model.player?.queueIndex?.toInt() ?: 0)) -1 else 1

    // Dragging by the grip.

    fun lift(at: Int, line: Float, among: IntRange, pin: PinnableContainer?) {
        if (busy) return
        this.line = line
        this.among = among
        way = wayAt(at)
        index = at
        to = at
        offset = 0f
        dropped = false
        // A list lets go of a line that is out of sight, and of the finger on it with it.
        pinned = pin?.pin()
        rolling = scope.launch { roll() }
    }

    fun carry(at: Int, by: Float) {
        val from = index
        if (from != at || dropped || line == 0f) return
        val (top, bottom) = if (way > 0) among.first to among.last else among.last to among.first
        offset = (offset + by).coerceIn((top - from) * way * line, (bottom - from) * way * line)
        to = from + (offset / line).roundToInt() * way
    }

    /** Rolls the list while the line is held at its top or its bottom. */
    private suspend fun roll() {
        while (true) {
            withFrameNanos { }
            val from = index ?: return
            if (dropped) return
            val layout = list.layoutInfo
            val own = layout.visibleItemsInfo.firstOrNull { it.key == queueKey(from) } ?: continue
            val top = own.offset + offset
            val over = (top + own.size - layout.viewportEndOffset).coerceAtLeast(0f) -
                (layout.viewportStartOffset - top).coerceAtLeast(0f)
            if (over == 0f) continue
            val rolled = list.scrollBy(sign(over) * (abs(over) / 6f + 2f).coerceAtMost(28f))
            carry(from, rolled)
        }
    }

    fun drop(at: Int, back: Boolean = false) {
        val from = index
        if (from != at || dropped) return
        dropped = true
        rolling?.cancel()
        if (back) to = from
        val target = to
        scope.launch {
            animate(offset, (target - from) * way * line, animationSpec = tween(SLIDE)) { value, _ -> offset = value }
            if (target != from) change { Core.bridge.moveQueued(from.toUInt(), target.toUInt()) }
            clear()
        }
    }

    /** One place up or down the screen, the line it changes places with sliding the other way. */
    fun step(at: Int, by: Int, line: Float, among: IntRange) {
        val target = at + by * wayAt(at)
        if (busy || at !in among || target !in among) return
        this.line = line
        this.among = among
        way = wayAt(at)
        index = at
        to = target
        offset = 0f
        dropped = true
        scope.launch {
            animate(0f, by * line, animationSpec = tween(SLIDE)) { value, _ -> offset = value }
            change { Core.bridge.moveQueued(at.toUInt(), target.toUInt()) }
            clear()
            focus = target
        }
    }

    // Sliding a line aside.

    fun slide(at: Int) {
        if (busy) return
        way = wayAt(at)
        slid = at
        across = 0f
        dropped = false
    }

    fun aside(at: Int, by: Float) {
        if (slid == at && !dropped) across += by
    }

    /** Let go of: out when it was slid far enough, back otherwise. */
    fun release(at: Int, width: Float, line: Float, far: Float) {
        if (slid != at || dropped) return
        dropped = true
        scope.launch {
            if (abs(across) >= far) {
                animate(across, sign(across) * width, animationSpec = tween(SLIDE)) { value, _ -> across = value }
                leave(at, line)
            } else {
                animate(across, 0f, animationSpec = tween(SLIDE)) { value, _ -> across = value }
                clear()
            }
        }
    }

    /** Takes the line at `at` out. */
    fun takeOut(at: Int, line: Float) {
        if (busy) return
        way = wayAt(at)
        scope.launch { leave(at, line) }
    }

    private suspend fun leave(at: Int, line: Float) {
        this.line = line
        gone = at
        slid = null
        delay(SLIDE.toLong())
        change { Core.bridge.removeQueued(at.toUInt()) }
        clear()
        // On the line that came in its place, or the last one.
        focus = if (way < 0) (at - 1).coerceAtLeast(0) else at.coerceAtMost((model.player?.queue?.size ?: 1) - 1)
        onRemoved()
    }

    /** Has the core change the queue, and waits until it is told anew. */
    private suspend fun change(work: suspend () -> Unit) {
        val was = model.player?.queue
        model.act(work)
        withTimeoutOrNull(800) { snapshotFlow { model.player?.queue }.first { it != was } }
    }

    private fun clear() {
        index = null
        slid = null
        gone = null
        across = 0f
        offset = 0f
        dropped = false
        pinned?.release()
        pinned = null
    }
}

/**
 * One line of the queue: to jump to at a touch, to put in another place
 * by dragging its grip, within `among`, and to take out by sliding it
 * aside. Holding it brings the same as a menu, which is how the remote of
 * a television does it. Without `among` it stays where it is.
 */
@OptIn(ExperimentalFoundationApi::class, ExperimentalMaterial3Api::class)
@Composable
fun QueueLine(
    model: AppModel,
    item: Item,
    index: Int,
    plays: Boolean,
    drag: QueueDrag,
    among: IntRange?,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val line = with(density) { QUEUE_LINE.toPx() }
    val far = with(density) { 96.dp.toPx() }
    val tv = LocalTv.current
    val haptics = LocalHapticFeedback.current
    val pins = LocalPinnableContainer.current
    val colour = LocalContentColor.current
    val editable = !plays && model.player?.queueEditable == true
    val movable = editable && among != null && index in among
    // What played is listed the last of it first: up the screen is further in the queue.
    val upwards = if (index < (model.player?.queueIndex?.toInt() ?: 0)) 1 else -1
    val canUp = movable && index + upwards in among
    val canDown = movable && index - upwards in among
    val lifted = drag.index == index
    var menu by remember { mutableStateOf(false) }

    // Out of its place while another line passes, or closes a gap; in it without sliding once the queue is told anew.
    val room = drag.room(index, line)
    val shift = remember { Animatable(0f) }
    LaunchedEffect(room, drag.busy, lifted) {
        if (!drag.busy || lifted) shift.snapTo(0f) else shift.animateTo(room, tween(SLIDE))
    }

    val requester = remember { FocusRequester() }
    LaunchedEffect(drag.focus) {
        if (drag.focus == index) {
            // Only a remote has a place to be on.
            if (tv) runCatching { requester.requestFocus() }
            drag.focus = null
        }
    }

    val up = stringResource(R.string.move_up)
    val down = stringResource(R.string.move_down)
    val out = stringResource(R.string.remove_from_queue)
    val actions = buildList {
        if (canUp) add(CustomAccessibilityAction(up) { drag.step(index, -1, line, among); true })
        if (canDown) add(CustomAccessibilityAction(down) { drag.step(index, 1, line, among); true })
        if (editable) add(CustomAccessibilityAction(out) { drag.takeOut(index, line); true })
    }

    Box(
        modifier
            .fillMaxWidth()
            .height(QUEUE_LINE)
            .zIndex(if (lifted) 1f else 0f)
            .graphicsLayer {
                translationY = when {
                    lifted -> drag.offset
                    drag.busy -> shift.value
                    else -> 0f
                }
                alpha = if (drag.gone == index) 0f else 1f
            },
    ) {
        // What sliding a line aside does shows where the line was.
        if (drag.slid == index) {
            Icon(
                Icons.Default.Delete,
                null,
                Modifier.align(if (drag.across > 0) Alignment.CenterStart else Alignment.CenterEnd).padding(horizontal = 20.dp),
                tint = MaterialTheme.colorScheme.error,
            )
        }
        Row(
            Modifier
                .fillMaxSize()
                .graphicsLayer {
                    if (drag.slid == index) {
                        translationX = drag.across
                        alpha = (1f - abs(drag.across) / size.width).coerceIn(0f, 1f)
                    }
                }
                .background(if (lifted) colour.copy(alpha = 0.16f) else Color.Transparent)
                .pointerInput(index, editable, tv) {
                    if (!editable || tv) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { drag.slide(index) },
                        onDragEnd = { drag.release(index, size.width.toFloat(), line, far) },
                        onDragCancel = { drag.release(index, size.width.toFloat(), line, Float.MAX_VALUE) },
                    ) { change, by ->
                        change.consume()
                        drag.aside(index, by)
                    }
                }
                .focusRequester(requester)
                .then(if (tv && editable) Modifier.tvInto() else Modifier)
                .combinedClickable(
                    onLongClick = if (editable) ({ menu = true }) else null,
                    onClick = { model.act { Core.bridge.playIndex(index.toUInt()) } },
                )
                .semantics { customActions = actions }
                .padding(start = 16.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Cover(item, Modifier.size(44.dp).clip(RoundedCornerShape(6.dp)))
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    item.title,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = if (plays) FontWeight.Bold else null,
                    color = if (plays) MaterialTheme.colorScheme.primary else colour,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                item.subtitle()?.let {
                    Text(
                        it,
                        style = MaterialTheme.typography.bodySmall,
                        color = colour.copy(alpha = 0.65f),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            item.durationMs?.let {
                Text(
                    clock(it.toLong()),
                    Modifier.padding(start = 12.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = colour.copy(alpha = 0.65f),
                )
            }
            when {
                // A remote has nothing to drag or slide with: what can be done is behind a button.
                tv && editable -> IconButton(onClick = { menu = true }) {
                    Icon(Icons.Default.MoreVert, stringResource(R.string.more), tint = colour.copy(alpha = 0.65f))
                }
                movable -> Icon(
                    painterResource(R.drawable.ic_drag),
                    stringResource(R.string.move),
                    Modifier
                        .size(44.dp)
                        .padding(10.dp)
                        .pointerInput(index, among) {
                            detectDragGestures(
                                onDragStart = {
                                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                    drag.lift(index, line, among, pins)
                                },
                                onDragEnd = { drag.drop(index) },
                                onDragCancel = { drag.drop(index, back = true) },
                            ) { change, by ->
                                change.consume()
                                drag.carry(index, by.y)
                            }
                        },
                    tint = colour.copy(alpha = 0.65f),
                )
                else -> Spacer(Modifier.width(12.dp))
            }
        }
    }

    if (menu) {
        Sheet(onDismissRequest = { menu = false }) {
            val colours = ListItemDefaults.colors(containerColor = Color.Transparent)
            Text(
                item.title,
                Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (canUp) {
                ListItem(
                    headlineContent = { Text(up) },
                    leadingContent = { Icon(Icons.Default.KeyboardArrowUp, null) },
                    colors = colours,
                    modifier = Modifier.combinedClickable {
                        menu = false
                        drag.step(index, -1, line, among)
                    },
                )
            }
            if (canDown) {
                ListItem(
                    headlineContent = { Text(down) },
                    leadingContent = { Icon(Icons.Default.KeyboardArrowDown, null) },
                    colors = colours,
                    modifier = Modifier.combinedClickable {
                        menu = false
                        drag.step(index, 1, line, among)
                    },
                )
            }
            ListItem(
                headlineContent = { Text(out) },
                leadingContent = { Icon(Icons.Default.Close, null) },
                colors = colours,
                modifier = Modifier.combinedClickable {
                    menu = false
                    drag.takeOut(index, line)
                },
            )
            Spacer(Modifier.height(16.dp))
        }
    }
}
