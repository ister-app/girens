package nl.g4d.girens.ui

import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

/** `1:02:03` or `2:03`. */
fun clock(milliseconds: Long): String {
    val seconds = milliseconds / 1000
    val (hours, minutes, rest) = Triple(seconds / 3600, seconds / 60 % 60, seconds % 60)
    return if (hours > 0) "%d:%02d:%02d".format(hours, minutes, rest) else "%d:%02d".format(minutes, rest)
}

fun Item.isVideo() = kind == Kind.MOVIE || kind == Kind.EPISODE || kind == Kind.CLIP

/** Whether the picture of the item is square, like the sleeve of an album. */
fun Item.isSquare() = !isBook() && (kind == Kind.ARTIST || kind == Kind.ALBUM || kind == Kind.TRACK || kind == Kind.PLAYLIST)

/** A book, a comic or a chapter of one: its cover stands upright, unlike that of an album. */
fun Item.isBook() = id.startsWith("book-") || id.startsWith("chapter-")

/** Width over height of the picture of the item. */
fun Item.coverRatio() = when {
    isSquare() || kind == Kind.PHOTO -> 1f
    kind == Kind.CLIP -> 16f / 9f
    else -> 2f / 3f
}

/** What to write under the title in a list or on a card. */
fun Item.subtitle(): String? = when (kind) {
    Kind.EPISODE -> listOfNotNull(grandparentTitle, seasonEpisode).joinToString(" · ").ifEmpty { null }
    Kind.TRACK -> grandparentTitle ?: parentTitle
    Kind.ALBUM -> listOfNotNull(parentTitle, year?.toString()).joinToString(" · ").ifEmpty { null }
    Kind.SEASON -> parentTitle
    else -> year?.toString()
}

/** How far the user is in the item, from 0 to 1; `null` when not begun. */
fun Item.progress(): Float? {
    val duration = durationMs?.toLong() ?: return null
    val offset = viewOffsetMs.toLong()
    return if (offset > 0 && duration > 0) (offset.toFloat() / duration).coerceIn(0f, 1f) else null
}
