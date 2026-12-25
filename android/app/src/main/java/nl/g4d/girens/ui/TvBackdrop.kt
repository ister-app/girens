package nl.g4d.girens.ui

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import android.graphics.Bitmap
import androidx.compose.animation.core.animate
import androidx.compose.foundation.Image
import androidx.compose.runtime.key
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.abs
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.core.Item

/**
 * What a television shows behind its pages: the wide picture of the item
 * the remote is on, or of the one a page is about.
 */
@Stable
class TvStage {
    /** The item whose picture shows; none leaves the colour of the page. */
    var item by mutableStateOf<Item?>(null)

    /** How far the page covers the picture, from 0 (all of it shows) to 1. */
    var veil by mutableFloatStateOf(0f)

    /** A page that is about one item keeps its picture, whatever the remote is on. */
    var pinned by mutableStateOf(false)
}

/** The background of the television; none where there is no television. */
val LocalTvStage = compositionLocalOf<TvStage?> { null }

/**
 * For a card on a television: a little larger and with a rim around it
 * while the remote is on it, and then the picture of `item` is the one
 * behind the page. Goes before what clips the card.
 */
fun Modifier.tvCard(shape: Shape, item: Item? = null): Modifier = composed {
    if (!LocalTv.current) return@composed this
    val stage = LocalTvStage.current
    var focused by remember { mutableStateOf(false) }
    val grown by animateFloatAsState(if (focused) 1.07f else 1f, tween(140), label = "card")
    zIndex(if (focused) 1f else 0f)
        .onFocusChanged {
            focused = it.hasFocus
            if (focused && item != null && stage != null && !stage.pinned) stage.item = item
        }
        .graphicsLayer {
            scaleX = grown
            scaleY = grown
        }
        .then(if (focused) Modifier.border(3.dp, Color.White, shape) else Modifier)
}

/**
 * How a list on a television follows the remote: what it comes on goes to
 * a fixed place, `lead` from where the list begins and `part` of its size
 * further, and the list moves under it. So the eye stays where it is while
 * the remote walks on. With `settled` what is in view already stays where
 * it is: the head of a page is not moved for a button on it.
 */
class TvPivot(private val lead: Float, private val part: Float, private val settled: Boolean) : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        if (settled && offset >= 0f && offset + size <= containerSize) return 0f
        val far = offset - lead - part * containerSize
        // A card grows while the remote is on it, and its edge moves with
        // that: the list does not follow so little, or it would shake.
        return if (abs(far) <= size * 0.08f + 2f) 0f else far
    }
}

/** What is in `content` scrolls as [TvPivot] says; as ever where there is no television. */
@Composable
fun TvPivoted(lead: Dp = 0.dp, part: Float = 0f, settled: Boolean = false, content: @Composable () -> Unit) {
    if (!LocalTv.current) {
        content()
        return
    }
    val spec = with(LocalDensity.current) { remember(lead, part, settled) { TvPivot(lead.toPx(), part, settled) } }
    CompositionLocalProvider(LocalBringIntoViewSpec provides spec, content = content)
}

/** A list that does not follow the remote by itself. */
private object Still : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float = 0f
}

/**
 * What is in `content` is not moved for what the remote comes on: who
 * shows it moves it, to a place that does not depend on how large a card
 * is at that moment.
 */
@Composable
fun TvStill(content: @Composable () -> Unit) = CompositionLocalProvider(LocalBringIntoViewSpec provides Still, content = content)

/** A row of cards on a television: the card the remote is on is the first in view, as long as the row goes on. */
@Composable
fun TvRowPivot(content: @Composable () -> Unit) = TvPivoted(lead = 16.dp, content = content)

/**
 * The picture behind the pages for an item, and the colours to show until
 * it is there. `soft` is a cover that is not made to fill a screen: it
 * shows as its colours alone.
 */
private data class Backdrop(val id: String, val key: String?, val blur: String?, val soft: Boolean = false)

/**
 * The wide picture of an item, or of an episode without one its own; of
 * what has neither (an album, a book) the colours of its cover.
 */
private fun Item.backdrop(): Backdrop? = when {
    art != null -> Backdrop(id, art, artBlur)
    still != null -> Backdrop(id, still, stillBlur)
    cover != null -> Backdrop(id, cover, coverBlur, soft = true)
    else -> null
}

/**
 * How large the pictures behind the pages are asked for, against the
 * screen: a box with little memory, as most that hang behind a television
 * are, gets them smaller. They lie under a veil, where that is not seen.
 */
private fun Context.backdropScale(): Float {
    val manager = getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager ?: return 2f / 3f
    val memory = ActivityManager.MemoryInfo().also(manager::getMemoryInfo)
    val small = manager.isLowRamDevice || manager.memoryClass < 192 || memory.totalMem < 3L * 1024 * 1024 * 1024
    return if (small) 2f / 3f else 1f
}

/**
 * The background of a television, behind all its pages: the picture of
 * [TvStage.item] over the whole screen, running out into the colour of the
 * page at the left and below, where the page has its words and its rows.
 */
@Composable
fun TvBackdrop(stage: TvStage) {
    val page = MaterialTheme.colorScheme.surface
    // Not every card the remote passes: only the one it stays on.
    val wanted = stage.item?.backdrop()
    var shown by remember { mutableStateOf(wanted) }
    LaunchedEffect(wanted) {
        if (shown != null) delay(350)
        shown = wanted
    }
    val veil by animateFloatAsState(stage.veil, tween(400), label = "veil")
    val context = LocalContext.current
    val scale = remember { context.backdropScale() }
    val scrim = remember(page) { scrim(page) }
    // Painted once and kept as one picture, veil and all: every frame of a
    // card that grows would otherwise paint the screen several times over.
    Box(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.background(page)) {
        TvCrossfade(shown, Modifier.fillMaxSize(), millis = 400, over = true) { picture ->
            if (picture == null) {
                Box(Modifier.fillMaxSize().background(page))
                return@TvCrossfade
            }
            // Nothing of its own under it: until it is there, the one before it shows.
            Box(Modifier.fillMaxSize()) {
                picture.blur?.let { BlurHash(it, Modifier.fillMaxSize()) }
                if (picture.key != null && picture.soft) {
                    // A few dots of the cover, spread over the screen: its colours, and no more.
                    val smooth = if (Build.VERSION.SDK_INT >= 31) Modifier.blur(48.dp) else Modifier
                    FetchedPicture("${picture.id}|${picture.key}|soft", null, Modifier.fillMaxSize().then(smooth), ContentScale.Crop, plain = true) {
                        Core.bridge.cover(picture.id, picture.key, 48u, 48u)
                    }
                    Box(Modifier.fillMaxSize().background(page.copy(alpha = 0.35f)))
                } else if (picture.key != null) {
                    FetchedPicture("${picture.id}|${picture.key}|tv", null, Modifier.fillMaxSize(), ContentScale.Crop, plain = true) { size ->
                        Core.bridge.cover(
                            picture.id,
                            picture.key,
                            (size.width * scale).toInt().toUInt(),
                            (size.height * scale).toInt().toUInt(),
                        )
                    }
                }
            }
        }
        Image(scrim, null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds, filterQuality = FilterQuality.Low)
        if (veil > 0f) Box(Modifier.fillMaxSize().drawBehind { drawRect(page, alpha = veil) })
    }
}

/**
 * What lies over the picture behind the pages, in the colour of the page:
 * dark where the words are, at the left, and into the page below, where
 * its rows are; the picture is at its clearest top right. Small, and
 * stretched over the screen: so it is one layer of paint and not two.
 */
private fun scrim(page: Color): ImageBitmap {
    val width = 96
    val height = 54
    fun between(at: Float, stops: List<Pair<Float, Float>>): Float {
        val next = stops.indexOfFirst { it.first >= at }.coerceAtLeast(1)
        val (from, low) = stops[next - 1]
        val (to, high) = stops[next]
        return low + (high - low) * ((at - from) / (to - from)).coerceIn(0f, 1f)
    }
    val across = listOf(0f to 0.94f, 0.3f to 0.72f, 0.62f to 0.18f, 1f to 0f)
    val down = listOf(0f to 0.35f, 0.14f to 0f, 0.36f to 0f, 0.62f to 0.86f, 1f to 1f)
    val colour = page.toArgb() and 0xFFFFFF
    val pixels = IntArray(width * height) { index ->
        val x = (index % width) / (width - 1f)
        val y = (index / width) / (height - 1f)
        // As two veils over each other.
        val covered = 1f - (1f - between(x, across)) * (1f - between(y, down))
        ((covered * 255 + 0.5f).toInt().coerceIn(0, 255) shl 24) or colour
    }
    return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

/**
 * Shows `content` for `target`, and lets it run into the next when that
 * changes. Each is painted fainter as it is, without a place of its own to
 * be painted in first: a small box cannot spare that for a whole screen.
 * With `over` the new one comes over the old, which stays as it is under it.
 */
@Composable
fun <T> TvCrossfade(target: T, modifier: Modifier = Modifier, millis: Int, over: Boolean = false, content: @Composable (T) -> Unit) {
    // What shows, the newest last: that one is on its way in, the others on their way out.
    var shown by remember { mutableStateOf(listOf(target)) }
    var there by remember { mutableFloatStateOf(1f) }
    LaunchedEffect(target) {
        if (target == shown.last()) return@LaunchedEffect
        // In one go, so that no frame shows the one without the other.
        there = 0f
        shown = (shown - target + target).takeLast(3)
        animate(0f, 1f, animationSpec = tween(millis)) { value, _ -> there = value }
        shown = listOf(target)
    }
    Box(modifier) {
        // Each keeps its place while it goes from the newest to one that
        // leaves: a picture that had to be read again would be gone a moment.
        for (one in shown) key(one) {
            val newest = one == shown.last()
            Box(
                Modifier.matchParentSize().graphicsLayer {
                    alpha = if (newest) there else if (over) 1f else 1f - there
                    compositingStrategy = CompositingStrategy.ModulateAlpha
                },
            ) { content(one) }
        }
    }
}
