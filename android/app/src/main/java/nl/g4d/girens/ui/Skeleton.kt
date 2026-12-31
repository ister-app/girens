package nl.g4d.girens.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private val boneCorner = RoundedCornerShape(6.dp)

/**
 * Paints the place of something that is still being asked for: a quiet
 * surface a light moves over, in the shape of what comes.
 */
fun Modifier.bone(shape: Shape = boneCorner): Modifier = composed {
    val moving = rememberInfiniteTransition(label = "bone")
    val at by moving.animateFloat(
        0f,
        1f,
        infiniteRepeatable(tween(1300, easing = LinearEasing), RepeatMode.Restart),
        label = "bone",
    )
    val quiet = MaterialTheme.colorScheme.surfaceContainerHigh
    val light = MaterialTheme.colorScheme.surfaceContainerLow
    clip(shape).drawBehind {
        // The light is as wide as the bone and crosses it from left to right.
        val start = (at * 3 - 1.5f) * size.width
        drawRect(
            Brush.linearGradient(
                listOf(quiet, light, quiet),
                start = Offset(start, 0f),
                end = Offset(start + size.width, size.height / 2),
            ),
        )
    }
}

/** A line of text that is not there yet. */
@Composable
internal fun TextBone(width: Dp, height: Dp, modifier: Modifier = Modifier) {
    Box(modifier.width(width).height(height).bone())
}

/** The place of an [ItemCard]: as high as one, so that nothing moves when it comes. */
@Composable
fun SkeletonCard(modifier: Modifier = Modifier, ratio: Float = 2f / 3f) {
    Column(modifier.clearAndSetSemantics {}) {
        Box(Modifier.fillMaxWidth().aspectRatio(ratio).bone(RoundedCornerShape(8.dp)))
        TextBone(72.dp, 12.dp, Modifier.padding(top = 10.dp, start = 2.dp))
        TextBone(44.dp, 10.dp, Modifier.padding(top = 8.dp, start = 2.dp, bottom = 6.dp))
    }
}

/** The place of an [ItemRow] that is being asked for. */
@Composable
fun SkeletonRow(title: String? = null, cardWidth: Dp = 116.dp, ratio: Float = 2f / 3f) {
    Column {
        if (title != null) {
            Heading(title)
        } else {
            TextBone(140.dp, 16.dp, Modifier.padding(start = 16.dp, top = 24.dp, bottom = 14.dp))
        }
        // More cards than fit: the row runs off the screen like a real one.
        Row(
            Modifier.fillMaxWidth().wrapContentWidth(Alignment.Start, unbounded = true).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            repeat(5) { SkeletonCard(Modifier.requiredWidth(cardWidth), ratio) }
        }
    }
}

/** The place of an [ItemLine]. */
@Composable
fun SkeletonLine(ratio: Float = 1f) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clearAndSetSemantics {},
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.height(56.dp).aspectRatio(ratio).bone(RoundedCornerShape(8.dp)))
        Spacer(Modifier.width(12.dp))
        Column {
            TextBone(180.dp, 14.dp)
            TextBone(96.dp, 10.dp, Modifier.padding(top = 8.dp))
        }
    }
}

/** A few lines, for a list that is being asked for. */
@Composable
fun SkeletonLines(count: Int = 5, ratio: Float = 1f) {
    Column { repeat(count) { SkeletonLine(ratio) } }
}

/**
 * The place of an [ItemLine] with a number: a track of an album. With
 * `about` it has a line under its name, as an episode of a podcast has.
 */
@Composable
fun SkeletonNumberedLine(index: Int, about: Boolean = false) {
    Row(
        // As high as the button of the menu at the end of a real one.
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).height(48.dp).clearAndSetSemantics {},
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TextBone(12.dp, 12.dp)
        Spacer(Modifier.width(20.dp))
        Column(Modifier.weight(1f)) {
            // Names are not all as long.
            TextBone(listOf(180.dp, 130.dp, 210.dp, 150.dp)[index % 4], 14.dp)
            if (about) TextBone(96.dp, 10.dp, Modifier.padding(top = 8.dp))
        }
        TextBone(30.dp, 10.dp, Modifier.padding(start = 12.dp))
        Spacer(Modifier.width(48.dp))
    }
}

/** Lines of text without a picture, as the settings have. */
@Composable
fun SkeletonTexts(count: Int = 4) {
    Column(Modifier.clearAndSetSemantics {}) {
        repeat(count) { index ->
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp)) {
                TextBone(listOf(180.dp, 130.dp, 210.dp, 150.dp)[index % 4], 14.dp, Modifier.padding(top = 5.dp))
                TextBone(96.dp, 10.dp, Modifier.padding(top = 8.dp, bottom = 3.dp))
            }
        }
    }
}

/** The place of a [SettingsGroup] that is being asked for. */
@Composable
fun SkeletonGroup(count: Int = 4) {
    SettingsGroup { SkeletonTexts(count) }
}
