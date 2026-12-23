package nl.g4d.girens.ui

import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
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

/**
 * How far the user is in the item, from 0 to 1; `null` when not begun. A
 * chapter of a book tells how far the user is in the whole book.
 */
fun Item.progress(): Float? {
    wholeProgress?.let { whole -> return if (whole > 0) whole.toFloat().coerceIn(0f, 1f) else null }
    return ownProgress()
}

/** How far the user is in the item itself, also when it is a chapter of a book. */
fun Item.ownProgress(): Float? {
    val duration = durationMs?.toLong() ?: return null
    val offset = viewOffsetMs.toLong()
    return if (offset > 0 && duration > 0) (offset.toFloat() / duration).coerceIn(0f, 1f) else null
}

/** A chapter of a book: where it continues it goes by the name of its book. */
fun Item.isChapter() = id.startsWith("chapter-")

/** Something one keeps up with, like an episode of a podcast or a chapter of a book. */
fun Item.isFollowed() = id.startsWith("podcast") || isChapter()

/** The day the item came out, written as the user is used to; `null` when the server does not tell. */
fun Item.released(): String? = originallyAvailableAt?.let { day ->
    runCatching { LocalDate.parse(day.take(10)).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)) }.getOrNull()
}

/** How much of a begun item is still to come, in milliseconds; `null` when it is not begun. */
fun Item.leftMs(): Long? {
    val duration = durationMs?.toLong() ?: return null
    val offset = viewOffsetMs.toLong()
    return if (offset in 1 until duration) duration - offset else null
}

/** The name of a kind of device as it is written: "Android", but "iOS" and "macOS". */
fun platformName(platform: String): String {
    val lower = platform.lowercase()
    return mapOf("ios" to "iOS", "ipados" to "iPadOS", "macos" to "macOS", "tvos" to "tvOS")[lower]
        ?: lower.replaceFirstChar(Char::uppercase)
}
