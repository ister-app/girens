package nl.g4d.girens.ui

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import androidx.compose.animation.Crossfade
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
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
        return offset - lead - part * containerSize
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

/** A box that plays with little memory gets its backgrounds smaller. */
private fun Context.backdropScale(): Float {
    val memory = getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
    return if (memory == null || memory.isLowRamDevice || memory.memoryClass < 192) 2f / 3f else 1f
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
    val scale = LocalContext.current.backdropScale()
    Box(Modifier.fillMaxSize().background(page)) {
        Crossfade(shown, Modifier.fillMaxSize(), animationSpec = tween(500), label = "backdrop") { picture ->
            if (picture != null) {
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
        }
        Box(
            Modifier.fillMaxSize().drawBehind {
                // Dark where the words are, at the left; the picture is at its clearest top right.
                drawRect(
                    Brush.horizontalGradient(
                        0f to page.copy(alpha = 0.94f),
                        0.3f to page.copy(alpha = 0.72f),
                        0.62f to page.copy(alpha = 0.18f),
                        1f to Color.Transparent,
                    ),
                )
                // And into the page below, where its rows are.
                drawRect(
                    Brush.verticalGradient(
                        0f to page.copy(alpha = 0.35f),
                        0.14f to Color.Transparent,
                        0.36f to Color.Transparent,
                        0.62f to page.copy(alpha = 0.86f),
                        1f to page,
                    ),
                )
                if (veil > 0f) drawRect(page, alpha = veil)
            },
        )
    }
}
