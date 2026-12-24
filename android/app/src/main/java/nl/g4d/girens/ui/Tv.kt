package nl.g4d.girens.ui

import androidx.compose.foundation.border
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
 * For a card: a rim around it while the remote of a television is on it,
 * or on something inside it. Goes before what clips the card.
 */
fun Modifier.tvFocus(shape: Shape): Modifier = composed {
    if (!LocalTv.current) return@composed this
    var focused by remember { mutableStateOf(false) }
    onFocusChanged { focused = it.hasFocus }
        .then(if (focused) Modifier.border(3.dp, MaterialTheme.colorScheme.primary, shape) else Modifier)
}
