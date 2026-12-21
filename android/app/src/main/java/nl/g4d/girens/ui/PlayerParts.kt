package nl.g4d.girens.ui

import android.graphics.BitmapFactory
import android.os.SystemClock
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.res.stringResource
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.zIndex
import nl.g4d.girens.R
import nl.g4d.girens.core.SubtitlePictures
import java.net.URL
import kotlin.math.roundToInt

/**
 * What plays next, on a sheet: to jump to, to take out, and to put in
 * another order by dragging the handle of a line.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QueueSheet(model: AppModel, onClose: () -> Unit) {
    val state = model.player
    val queue = state?.queue.orEmpty()
    val current = state?.queueIndex?.toInt() ?: 0
    // Opens where what plays is.
    val list = rememberLazyListState(initialFirstVisibleItemIndex = (current - 1).coerceAtLeast(0))
    // The line that is being dragged, and how far from its place.
    var dragged by remember { mutableStateOf<Int?>(null) }
    var offset by remember { mutableFloatStateOf(0f) }
    val line = with(LocalDensity.current) { QUEUE_LINE.toPx() }
    ModalBottomSheet(onDismissRequest = onClose) {
        Text(
            stringResource(R.string.queue),
            Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            style = MaterialTheme.typography.titleMedium,
        )
        LazyColumn(Modifier.fillMaxWidth(), state = list) {
            itemsIndexed(queue) { index, item ->
                val plays = index == current
                Row(
                    Modifier
                        .fillMaxWidth()
                        .height(QUEUE_LINE)
                        .zIndex(if (dragged == index) 1f else 0f)
                        .graphicsLayer { translationY = if (dragged == index) offset else 0f }
                        .background(if (dragged == index) MaterialTheme.colorScheme.surfaceContainerHighest else Color.Transparent)
                        .clickable { model.act { Core.bridge.playIndex(index.toUInt()) } }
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
                            color = if (plays) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        item.subtitle()?.let {
                            Text(
                                it,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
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
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    if (!plays) {
                        IconButton(onClick = { model.act { Core.bridge.removeQueued(index.toUInt()) } }) {
                            Icon(Icons.Default.Close, stringResource(R.string.remove_from_queue), Modifier.size(18.dp))
                        }
                    } else {
                        Spacer(Modifier.width(48.dp))
                    }
                    Icon(
                        painterResource(R.drawable.ic_drag),
                        stringResource(R.string.move),
                        Modifier
                            .size(44.dp)
                            .padding(10.dp)
                            .pointerInput(index, queue.size) {
                                detectDragGestures(
                                    onDragStart = {
                                        dragged = index
                                        offset = 0f
                                    },
                                    onDragEnd = {
                                        val to = (index + (offset / line).roundToInt()).coerceIn(0, queue.lastIndex)
                                        if (to != index) model.act { Core.bridge.moveQueued(index.toUInt(), to.toUInt()) }
                                        dragged = null
                                    },
                                    onDragCancel = { dragged = null },
                                ) { change, by ->
                                    change.consume()
                                    offset += by.y
                                }
                            },
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            item { Spacer(Modifier.height(24.dp)) }
        }
    }
}

/** How high a line of the queue is: all the same, so that a drag can be counted in lines. */
private val QUEUE_LINE = 60.dp

/** After how long playback is to pause by itself. */
@Composable
fun SleepDialog(model: AppModel, onClose: () -> Unit) {
    val scroll = rememberScrollState()
    // What is left, counted down while the dialog shows.
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(1000)
            now = SystemClock.elapsedRealtime()
        }
    }
    val left = model.sleepAt?.let { (it - now).coerceAtLeast(0) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.sleep_timer)) },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.close)) } },
        text = {
            Column(Modifier.verticalScroll(scroll)) {
                if (left != null) {
                    Text(
                        stringResource(R.string.sleep_left, clock(left)),
                        Modifier.padding(bottom = 8.dp),
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                val counted = model.sleepItems
                if (counted != null) {
                    Text(
                        pluralStringResource(R.plurals.sleep_items_left, counted, counted),
                        Modifier.padding(bottom = 8.dp),
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                Choice(stringResource(R.string.sleep_off), !model.sleeps) { model.sleepIn(null) }
                for (minutes in SLEEP_MINUTES) {
                    Choice(stringResource(R.string.sleep_minutes, minutes), selected = false) {
                        model.sleepIn(minutes)
                        onClose()
                    }
                }
                for (items in SLEEP_ITEMS) {
                    Choice(pluralStringResource(R.plurals.sleep_after_items, items, items), selected = false) {
                        model.sleepAfter(items)
                        onClose()
                    }
                }
            }
        },
    )
}

/** After how many minutes, or items, the timer offers to pause. */
val SLEEP_MINUTES = listOf(15, 30, 45, 60, 90)
val SLEEP_ITEMS = listOf(1, 2, 3, 5)

/** One of the things to choose between in a dialog. */
@Composable
fun Choice(title: String, selected: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(selected, onClick = onClick)
        Text(title, Modifier.padding(end = 8.dp))
    }
}

/** The speeds to play at. */
val SPEEDS = listOf(0.5, 0.75, 1.0, 1.25, 1.5, 2.0)

/** A speed as it is written: 1.5×. */
fun speedName(speed: Double): String = "${speed.toString().removeSuffix(".0")}×"

/** The sheets subtitles are cut out of, by their address. */
private val sheets = LruCache<String, ImageBitmap>(6)

private suspend fun sheet(url: String): ImageBitmap? {
    sheets.get(url)?.let { return it }
    return withContext(Dispatchers.IO) {
        runCatching { URL(url).openStream().use(BitmapFactory::decodeStream)?.asImageBitmap() }
            .getOrNull()
            ?.also { sheets.put(url, it) }
    }
}

/**
 * The subtitles that are pictures, over the video: each cut out of its
 * sheet and put where it is on the frame, which is fitted in the screen
 * like the video is.
 */
@Composable
fun SubtitleOverlay(subtitles: SubtitlePictures?, modifier: Modifier = Modifier) {
    val pictures = subtitles?.pictures.orEmpty()
    val urls = pictures.map { it.sheetUrl }.distinct()
    val loaded by produceState(emptyMap<String, ImageBitmap>(), urls) {
        value = urls.mapNotNull { url -> sheet(url)?.let { url to it } }.toMap()
    }
    if (subtitles == null || pictures.isEmpty()) return
    Canvas(modifier.fillMaxSize()) {
        // The video keeps its shape within the screen.
        val aspect = subtitles.aspect.toFloat().takeIf { it > 0f } ?: (subtitles.canvasWidth / subtitles.canvasHeight)
        val width = minOf(size.width, size.height * aspect)
        val height = width / aspect
        val left = (size.width - width) / 2
        val top = (size.height - height) / 2
        val (scaleX, scaleY) = width / subtitles.canvasWidth to height / subtitles.canvasHeight
        for (picture in pictures) {
            val image = loaded[picture.sheetUrl] ?: continue
            drawImage(
                image,
                srcOffset = IntOffset(picture.sheetX.roundToInt(), picture.sheetY.roundToInt()),
                srcSize = IntSize(picture.width.roundToInt(), picture.height.roundToInt()),
                dstOffset = IntOffset((left + picture.x * scaleX).roundToInt(), (top + picture.y * scaleY).roundToInt()),
                dstSize = IntSize((picture.width * scaleX).roundToInt(), (picture.height * scaleY).roundToInt()),
            )
        }
    }
}
