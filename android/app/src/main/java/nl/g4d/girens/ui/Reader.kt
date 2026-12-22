package nl.g4d.girens.ui

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.net.Uri
import android.view.GestureDetector
import android.view.MotionEvent
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.suspendCancellableCoroutine
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BookFile
import nl.g4d.girens.core.BookFormat
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.EpubBook
import nl.g4d.girens.core.EpubSpoken
import java.io.ByteArrayInputStream
import java.util.Locale
import kotlin.coroutines.resume
import kotlin.math.roundToInt

/** A book that fills the screen: its text, or its pages as pictures. */
@Composable
fun ReaderScreen(model: AppModel, reading: Reading) {
    // The screen stays on over a page that takes a while.
    val view = LocalView.current
    DisposableEffect(Unit) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
    when (reading.file.format) {
        BookFormat.EPUB -> EpubReader(model, reading)
        else -> ComicReader(model, reading)
    }
}

/** Writes down where the user is in a book; the lists then show it. */
private fun AppModel.readTo(reading: Reading, location: String, progress: Double) {
    change { Core.bridge.setReadingProgress(reading.book.item.id, location, progress) }
}

/** The values of a position a reader wrote down as `<kind>;key=value;…`, when it is of this kind. */
private fun position(location: String?, kind: String): Map<String, String>? {
    if (location == null || !location.startsWith("$kind;")) return null
    return location.removePrefix("$kind;").split(';').mapNotNull { part ->
        val at = part.indexOf('=')
        if (at <= 0) null else part.substring(0, at) to part.substring(at + 1)
    }.toMap()
}

@Composable
private fun ReaderNotice(model: AppModel, text: String?) {
    Box(
        Modifier
            .fillMaxSize()
            .background(MaterialTheme.colorScheme.surface)
            // Nothing of a touch reaches the page underneath.
            .pointerInput(Unit) { detectTapGestures { } }
            .safeDrawingPadding(),
    ) {
        IconButton(onClick = { model.reading = null }, Modifier.align(Alignment.TopStart).padding(4.dp)) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
        }
        if (text == null) {
            CircularProgressIndicator(Modifier.align(Alignment.Center))
        } else {
            Text(text, Modifier.align(Alignment.Center).padding(24.dp))
        }
    }
}

// Comics: the pages as pictures, one at a time.

private const val COMIC = "ister-comic:v1"

/** The widths a page is asked in, so that what was fetched is found again. */
private fun pageWidth(across: Int): UInt = (listOf(480, 720, 1080, 1440, 2160).firstOrNull { it >= across } ?: 0).toUInt()

@Composable
private fun ComicPicture(file: BookFile, index: Int, full: Boolean, modifier: Modifier = Modifier) {
    FetchedPicture("comic|${file.id}|$index|$full", null, modifier, ContentScale.Fit, plain = true) { size ->
        Core.bridge.comicPage(file.id, file.nodeUrl, index.toUInt(), if (full) 0u else pageWidth(size.width))
    }
}

@Composable
private fun ComicReader(model: AppModel, reading: Reading) {
    val file = reading.file
    val count by produceState(file.pages?.toInt(), file.id) {
        if (value == null) {
            value = try {
                Core.bridge.comicPages(file.id, file.nodeUrl).toInt()
            } catch (err: BridgeException) {
                0
            }
        }
    }
    when (val pages = count) {
        null -> ReaderNotice(model, null)
        0 -> ReaderNotice(model, stringResource(R.string.cannot_read))
        else -> ComicPages(model, reading, pages)
    }
}

@Composable
private fun ComicPages(model: AppModel, reading: Reading, pages: Int) {
    val book = reading.book
    val start = remember(reading.file.id) {
        val saved = position(book.location, COMIC)?.get("page")?.toIntOrNull()
        when {
            // A book that was read to the end starts over.
            book.finished -> 0
            saved != null -> saved
            else -> ((book.progress ?: 0.0) * pages).toInt()
        }.coerceIn(0, pages - 1)
    }
    val pager = rememberPagerState(start) { pages }
    val scope = rememberCoroutineScope()
    var bars by remember { mutableStateOf(true) }
    // Whether a page is zoomed in on: then a drag moves it and not the row of pages.
    var close by remember { mutableStateOf(false) }
    Immersive(hidden = !bars)

    fun save(page: Int) {
        val fraction = (page + 1).toDouble() / pages
        model.readTo(reading, String.format(Locale.ROOT, "%s;page=%d;pct=%.6f", COMIC, page, fraction), fraction)
    }
    // Not every page that is leafed past is written down.
    var saved by remember { mutableIntStateOf(start) }
    LaunchedEffect(pager.currentPage) {
        if (pager.currentPage == saved) return@LaunchedEffect
        delay(1500)
        saved = pager.currentPage
        save(saved)
    }
    DisposableEffect(Unit) {
        onDispose { if (pager.currentPage != saved) save(pager.currentPage) }
    }

    fun turn(by: Int) {
        val to = (pager.currentPage + by).coerceIn(0, pages - 1)
        scope.launch { pager.animateScrollToPage(to) }
    }

    Box(Modifier.fillMaxSize().background(Color.Black)) {
        HorizontalPager(
            pager,
            Modifier.fillMaxSize(),
            reverseLayout = book.rightToLeft,
            userScrollEnabled = !close,
            beyondViewportPageCount = 1,
            key = { it },
        ) { page ->
            ZoomablePage(
                page,
                onTap = { where ->
                    // The sides turn the page, the middle shows the bars.
                    val forward = if (book.rightToLeft) where < 0.3f else where > 0.7f
                    val backward = if (book.rightToLeft) where > 0.7f else where < 0.3f
                    when {
                        forward -> turn(1)
                        backward -> turn(-1)
                        else -> bars = !bars
                    }
                },
                onClose = { if (page == pager.currentPage) close = it },
            ) { zoomed ->
                ComicPicture(reading.file, page, false, Modifier.fillMaxSize())
                if (zoomed) ComicPicture(reading.file, page, true, Modifier.fillMaxSize())
            }
        }
        AnimatedVisibility(bars, enter = fadeIn(), exit = fadeOut()) {
            CompositionLocalProvider(LocalContentColor provides Color.White) {
                Box(Modifier.fillMaxSize()) {
                    Row(
                        Modifier
                            .align(Alignment.TopCenter)
                            .fillMaxWidth()
                            .background(Color.Black.copy(alpha = 0.6f))
                            .safeDrawingPadding()
                            .padding(4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = { model.reading = null }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                        }
                        Column(Modifier.weight(1f)) {
                            Text(book.item.title, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            book.series?.let {
                                Text(it, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                    Column(
                        Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .background(Color.Black.copy(alpha = 0.6f))
                            .safeDrawingPadding()
                            .padding(horizontal = 16.dp, vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        if (pages > 1) {
                            // The slider runs the way the pages turn.
                            val shown = pager.currentPage.toFloat().let { if (book.rightToLeft) pages - 1 - it else it }
                            val state = remember(pages) { SliderState(value = shown, trackRange = 0f..(pages - 1).toFloat()) }
                            if (!state.isDragging) state.value = shown
                            Slider(
                                state,
                                onValueChange = {
                                    state.value = it
                                    val to = it.roundToInt().coerceIn(0, pages - 1)
                                    scope.launch { pager.scrollToPage(if (book.rightToLeft) pages - 1 - to else to) }
                                },
                                onValueChangeFinished = {},
                            )
                        }
                        Text(stringResource(R.string.page_of, pager.currentPage + 1, pages), style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
        }
    }
}

/**
 * A page to pinch and double tap into. `onTap` gets where across the page
 * it was tapped, from 0 at the left to 1 at the right; `content` whether
 * it is zoomed in on.
 */
@Composable
private fun ZoomablePage(
    key: Int,
    onTap: (Float) -> Unit,
    onClose: (Boolean) -> Unit,
    content: @Composable (Boolean) -> Unit,
) {
    var zoom by remember { mutableFloatStateOf(1f) }
    var moved by remember { mutableStateOf(Offset.Zero) }
    LaunchedEffect(zoom > 1f) { onClose(zoom > 1f) }
    Box(
        Modifier
            .fillMaxSize()
            .pointerInput(key) {
                detectTapGestures(
                    onTap = { if (zoom > 1f) onTap(0.5f) else onTap(it.x / size.width.coerceAtLeast(1)) },
                    onDoubleTap = {
                        zoom = if (zoom > 1f) 1f else 2.5f
                        moved = Offset.Zero
                    },
                )
            }
            .pointerInput(key) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val event = awaitPointerEvent()
                        // One finger on a page that fits is for the row of pages.
                        if (event.changes.size > 1 || zoom > 1f) {
                            zoom = (zoom * event.calculateZoom()).coerceIn(1f, 6f)
                            val reach = Offset(size.width * (zoom - 1) / 2, size.height * (zoom - 1) / 2)
                            val to = moved + event.calculatePan()
                            moved = if (zoom == 1f) Offset.Zero else Offset(to.x.coerceIn(-reach.x, reach.x), to.y.coerceIn(-reach.y, reach.y))
                            event.changes.forEach { if (it.positionChanged()) it.consume() }
                        }
                    } while (event.changes.any { it.pressed })
                }
            }
            .graphicsLayer {
                scaleX = zoom
                scaleY = zoom
                translationX = moved.x
                translationY = moved.y
            },
    ) {
        content(zoom > 1f)
    }
}

// Epubs: the text of the book, a chapter at a time in a web view.

private const val EPUB = "ister:v1"

/** The made-up place the files of the book are asked at; nothing else is let through. */
private const val BOOK_HOST = "book.girens.invalid"

/** What counts as a block of text, to name a place in a chapter by. */
private const val BLOCKS = "p,h1,h2,h3,h4,h5,h6,li,blockquote,pre,figure,table"

private fun mime(path: String): String = when (path.substringAfterLast('.', "").lowercase(Locale.ROOT)) {
    "xhtml", "xht" -> "application/xhtml+xml"
    "html", "htm" -> "text/html"
    "css" -> "text/css"
    "js" -> "text/javascript"
    "svg" -> "image/svg+xml"
    "jpg", "jpeg" -> "image/jpeg"
    "png" -> "image/png"
    "gif" -> "image/gif"
    "webp" -> "image/webp"
    "ttf" -> "font/ttf"
    "otf" -> "font/otf"
    "woff" -> "font/woff"
    "woff2" -> "font/woff2"
    "mp3" -> "audio/mpeg"
    "m4a", "mp4" -> "audio/mp4"
    "ncx", "opf", "xml", "smil" -> "application/xml"
    else -> "application/octet-stream"
}

private fun hex(color: Color): String = String.format(Locale.ROOT, "#%06X", color.toArgb() and 0xFFFFFF)

/** The address a file of the book is asked at. */
private fun address(path: String, fragment: String? = null): String {
    val encoded = path.split('/').joinToString("/") { Uri.encode(it) }
    return "https://$BOOK_HOST/$encoded" + if (fragment != null) "#${Uri.encode(fragment)}" else ""
}

/**
 * What the web view and the screen around it both go by. The web view asks
 * for files on a thread of its own, hence the volatile fields.
 */
private class EpubPosition(var chapter: Int, var within: Float, var block: Int?, var fragment: String?) {
    @Volatile
    var style: String = ""

    /** The block that was at the top when it was last looked at. */
    var seen: Int = 0

    /** The sentence that is being read aloud, to mark again in a chapter that just opened. */
    var spoken: String? = null
}

/**
 * The sound of a book that is read aloud. It plays from a place in a file
 * and is asked where it is; when to stop or go on is for whoever knows the
 * sentences.
 */
private class Voice {
    private var player: MediaPlayer? = null
    private var url: String? = null

    /** Whether the file was played to its end. */
    @Volatile
    var ended = false
        private set

    val at: Long get() = player?.currentPosition?.toLong() ?: 0

    /** Plays `from` from `begin` on; false when that cannot be played. */
    suspend fun play(from: String, begin: Long): Boolean {
        ended = false
        val going = player
        if (going != null && url == from) {
            // The next sentence mostly starts where the last one stopped.
            if (kotlin.math.abs(going.currentPosition - begin) > 400) seek(going, begin)
            if (!going.isPlaying) going.start()
            return true
        }
        release()
        val made = MediaPlayer()
        made.setAudioAttributes(
            AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
        )
        val ready = suspendCancellableCoroutine { waiting ->
            made.setOnPreparedListener { if (waiting.isActive) waiting.resume(true) }
            made.setOnErrorListener { _, _, _ ->
                if (waiting.isActive) waiting.resume(false) else ended = true
                true
            }
            waiting.invokeOnCancellation { made.release() }
            try {
                made.setDataSource(from)
                made.prepareAsync()
            } catch (err: Exception) {
                if (waiting.isActive) waiting.resume(false)
            }
        }
        if (!ready) {
            made.release()
            return false
        }
        made.setOnCompletionListener { ended = true }
        player = made
        url = from
        if (begin > 0) seek(made, begin)
        made.start()
        return true
    }

    private suspend fun seek(player: MediaPlayer, to: Long) = suspendCancellableCoroutine { waiting ->
        player.setOnSeekCompleteListener { if (waiting.isActive) waiting.resume(Unit) }
        player.seekTo(to, MediaPlayer.SEEK_CLOSEST)
    }

    fun pause() {
        try {
            player?.takeIf { it.isPlaying }?.pause()
        } catch (err: IllegalStateException) {
            release()
        }
    }

    fun release() {
        player?.release()
        player = null
        url = null
    }
}

/** Marks the sentence that is being read aloud, and brings it on the screen; null marks none. */
private fun marked(fragment: String?): String =
    "(function(){var o=document.querySelectorAll('.girens-spoken');" +
        "for(var i=0;i<o.length;i++)o[i].classList.remove('girens-spoken');" +
        (if (fragment == null) {
            ""
        } else {
            "var e=document.getElementById(${org.json.JSONObject.quote(fragment)});if(e){e.classList.add('girens-spoken');" +
                "var r=e.getBoundingClientRect();" +
                "if(r.top<130||r.bottom>window.innerHeight-110)e.scrollIntoView({block:'center',behavior:'smooth'});}"
        }) + "})()"

/** Which of the sentences that are read aloud is at a place on the screen; -1 for none. */
private fun spokenAt(spoken: List<EpubSpoken>, x: Float, y: Float): String =
    "(function(){var ids=${org.json.JSONArray(spoken.map { it.fragment })};" +
        "var e=document.elementFromPoint($x,$y);" +
        "while(e){if(e.id){var i=ids.indexOf(e.id);if(i>=0)return i}e=e.parentElement}return -1})()"

/** Which of the sentences that are read aloud is the first on the screen. */
private suspend fun WebView.firstSpoken(spoken: List<EpubSpoken>): Int = suspendCancellableCoroutine { waiting ->
    val ids = org.json.JSONArray(spoken.map { it.fragment })
    val script = "(function(){var ids=$ids;for(var i=0;i<ids.length;i++){var e=document.getElementById(ids[i]);" +
        "if(e&&e.getBoundingClientRect().bottom>130)return i;}return 0;})()"
    evaluateJavascript(script) { answer -> if (waiting.isActive) waiting.resume(answer?.toIntOrNull() ?: 0) }
}

private fun styleOf(text: Color, back: Color, link: Color, mark: Color, onMark: Color, percent: Int): String =
    "html{font-size:$percent% !important;background:${hex(back)} !important;scroll-padding-top:112px}" +
        "body{background:${hex(back)} !important;color:${hex(text)} !important;" +
        "margin:0 !important;padding:112px 20px 96px !important;line-height:1.55;overflow-wrap:break-word}" +
        "p,div,span,li,td,th,h1,h2,h3,h4,h5,h6,blockquote{color:${hex(text)} !important;background-color:transparent !important}" +
        "a,a *{color:${hex(link)} !important}" +
        ".girens-spoken,.girens-spoken *{background-color:${hex(mark)} !important;color:${hex(onMark)} !important}" +
        "img,svg,video{max-width:100% !important;height:auto !important}"

/** Puts the style of the reader in a chapter before it is shown, so that it never shows without. */
private fun styled(bytes: ByteArray, style: String): ByteArray {
    val text = bytes.toString(Charsets.UTF_8)
    val at = text.indexOf("</head>", ignoreCase = true)
    if (at < 0) return bytes
    return (text.substring(0, at) + "<style id=\"girens-style\">$style</style>" + text.substring(at)).toByteArray(Charsets.UTF_8)
}

private fun restyle(style: String): String =
    "(function(){var s=document.getElementById('girens-style');" +
        "if(!s){s=document.createElementNS('http://www.w3.org/1999/xhtml','style');s.id='girens-style';" +
        "(document.head||document.documentElement).appendChild(s);}" +
        "s.textContent='${style.replace("'", "\\'")}';})()"

private const val FIRST_BLOCK =
    "(function(){var b=document.querySelectorAll('$BLOCKS');" +
        "for(var i=0;i<b.length;i++){if(b[i].getBoundingClientRect().bottom>1)return i;}return 0;})()"

private fun toBlock(index: Int): String =
    "(function(){var b=document.querySelectorAll('$BLOCKS');if(b[$index])b[$index].scrollIntoView();})()"

private suspend fun WebView.firstBlock(): Int = suspendCancellableCoroutine { waiting ->
    evaluateJavascript(FIRST_BLOCK) { answer -> if (waiting.isActive) waiting.resume(answer?.toIntOrNull() ?: 0) }
}

/** Fewer pixels than this to scroll is a chapter that fits on the screen: rounding leaves a few. */
private const val SLACK = 24

/** How far down a chapter can be scrolled, in pixels. */
private fun WebView.range(): Int = (contentHeight * resources.displayMetrics.density).toInt() - height

@Composable
private fun EpubReader(model: AppModel, reading: Reading) {
    val file = reading.file
    val opened by produceState<Result<EpubBook>?>(null, file.id) {
        value = try {
            Result.success(Core.bridge.epubOpen(file.id, file.nodeUrl))
        } catch (err: BridgeException) {
            Result.failure(err)
        }
    }
    val book = opened?.getOrNull()
    when {
        opened == null -> ReaderNotice(model, null)
        book == null || book.chapters.isEmpty() -> ReaderNotice(model, stringResource(R.string.cannot_read))
        else -> EpubPages(model, reading, book)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@Composable
private fun EpubPages(model: AppModel, reading: Reading, book: EpubBook) {
    val file = reading.file
    val chapters = book.chapters
    val context = LocalContext.current
    val kept = remember { context.getSharedPreferences("reader", Context.MODE_PRIVATE) }
    var percent by remember { mutableIntStateOf(kept.getInt("text", 100)) }

    val position = remember(file.id) {
        val saved = position(reading.book.location, EPUB)
        val named = saved?.get("spine")?.let { Uri.decode(it) }?.let { id -> chapters.indexOfFirst { it.id == id } } ?: -1
        val whole = ((reading.book.progress ?: 0.0) * chapters.size).coerceIn(0.0, chapters.size - 0.001)
        when {
            // A book that was read to the end starts over.
            reading.book.finished -> EpubPosition(0, 0f, null, null)
            saved != null && named >= 0 -> {
                val scroll = saved["scroll"]?.toFloatOrNull()
                EpubPosition(named, scroll ?: 0f, if (scroll == null) saved["block"]?.toIntOrNull() else null, null)
            }
            // Written down by another reader: the part of the book it was at.
            else -> EpubPosition(whole.toInt(), (whole - whole.toInt()).toFloat(), null, null)
        }
    }
    var chapter by remember { mutableIntStateOf(position.chapter) }
    var within by remember { mutableFloatStateOf(position.within) }
    var bars by remember { mutableStateOf(true) }
    var contents by remember { mutableStateOf(false) }
    var web by remember { mutableStateOf<WebView?>(null) }
    Immersive(hidden = !bars)

    val colors = MaterialTheme.colorScheme
    val style = styleOf(colors.onSurface, colors.surface, colors.primary, colors.primaryContainer, colors.onPrimaryContainer, percent)
    position.style = style

    /** Opens a chapter at its start, at a place in it or at a part of it. */
    fun open(index: Int, fragment: String? = null, at: Float = 0f) {
        position.chapter = index.coerceIn(0, chapters.lastIndex)
        position.within = at
        position.block = null
        position.fragment = fragment
        within = at
        if (chapter == position.chapter) {
            web?.loadUrl(address(chapters[chapter].path, fragment))
        } else {
            chapter = position.chapter
        }
    }

    fun fraction(): Double {
        val last = chapter == chapters.lastIndex && within >= 0.98f
        return if (last) 1.0 else ((chapter + within.coerceIn(0f, 1f)) / chapters.size).toDouble()
    }

    fun location(block: Int): String = String.format(
        Locale.ROOT,
        "%s;spine=%s;block=%d;pct=%.6f;scroll=%.4f",
        EPUB,
        Uri.encode(chapters[chapter].id),
        block,
        fraction(),
        within.coerceIn(0f, 1f),
    )

    // Where the user is, written down a moment after they stopped scrolling.
    var saved by remember { mutableStateOf(chapter to (within * 200).roundToInt()) }
    LaunchedEffect(chapter, (within * 200).roundToInt()) {
        val now = chapter to (within * 200).roundToInt()
        if (now == saved) return@LaunchedEffect
        delay(1500)
        position.seen = web?.firstBlock() ?: 0
        saved = now
        model.readTo(reading, location(position.seen), fraction())
    }
    DisposableEffect(Unit) {
        onDispose {
            if (chapter to (within * 200).roundToInt() != saved) model.readTo(reading, location(position.seen), fraction())
        }
    }
    LaunchedEffect(chapter, web) { web?.loadUrl(address(chapters[chapter].path, position.fragment)) }

    // Reading aloud: the sentences of this chapter that come with sound (null
    // while that is being asked), whether they are being read, and which one.
    var spoken by remember { mutableStateOf<List<EpubSpoken>?>(null) }
    var speaking by remember { mutableStateOf(false) }
    var sentence by remember { mutableIntStateOf(-1) }
    // Counts the times the user chose a sentence to go on from.
    var from by remember { mutableIntStateOf(0) }
    val voice = remember { Voice() }
    DisposableEffect(Unit) {
        onDispose { voice.release() }
    }
    // A book is read aloud to someone who looks at it.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { speaking = false }
    LaunchedEffect(chapter) {
        spoken = null
        sentence = -1
        spoken = chapters[chapter].readAloud?.let { path ->
            try {
                Core.bridge.epubReadAloud(file.id, file.nodeUrl, path)
            } catch (err: BridgeException) {
                null
            }
        }.orEmpty()
    }
    fun mark(fragment: String?) {
        position.spoken = fragment
        web?.evaluateJavascript(marked(fragment), null)
    }
    LaunchedEffect(speaking, spoken, from) {
        web?.keepScreenOn = speaking
        if (!speaking) {
            voice.pause()
            mark(null)
            return@LaunchedEffect
        }
        val lines = spoken ?: return@LaunchedEffect
        if (lines.isEmpty()) {
            // A chapter nobody reads: the reading stops at it.
            speaking = false
            return@LaunchedEffect
        }
        // What else plays has to be quiet for it.
        model.act { Core.bridge.pause() }
        var index = sentence.takeIf { it in lines.indices } ?: (web?.firstSpoken(lines) ?: 0)
        while (index < lines.size) {
            val line = lines[index]
            sentence = index
            mark(line.fragment)
            if (!voice.play(line.audioUrl, line.beginMs.toLong())) {
                speaking = false
                return@LaunchedEffect
            }
            val end = line.endMs.toLong()
            while (!voice.ended && (end <= 0 || voice.at < end)) delay(40)
            index++
        }
        sentence = -1
        if (chapter < chapters.lastIndex) {
            open(chapter + 1)
        } else {
            speaking = false
        }
    }
    LaunchedEffect(style) { web?.evaluateJavascript(restyle(style), null) }
    DisposableEffect(Unit) {
        onDispose { web?.destroy() }
    }

    Box(Modifier.fillMaxSize().background(colors.surface)) {
        AndroidView(
            factory = { ctx ->
                WebView(ctx).apply {
                    setBackgroundColor(colors.surface.toArgb())
                    // The page of a book may move: a script of it reaches nothing
                    // but the book itself, see the client below.
                    settings.javaScriptEnabled = true
                    settings.allowFileAccess = false
                    settings.allowContentAccess = false
                    settings.builtInZoomControls = false
                    isHorizontalScrollBarEnabled = false
                    val taps = GestureDetector(ctx, object : GestureDetector.SimpleOnGestureListener() {
                        override fun onSingleTapConfirmed(event: MotionEvent): Boolean {
                            val lines = spoken
                            if (!speaking || lines.isNullOrEmpty()) {
                                bars = !bars
                                return false
                            }
                            // While it reads aloud, a tap on a sentence goes on from there.
                            val density = resources.displayMetrics.density
                            evaluateJavascript(spokenAt(lines, event.x / density, event.y / density)) { answer ->
                                val index = answer?.toIntOrNull() ?: -1
                                if (index in lines.indices && speaking) {
                                    sentence = index
                                    from++
                                } else {
                                    bars = !bars
                                }
                            }
                            return false
                        }
                    })
                    setOnTouchListener { _, event ->
                        taps.onTouchEvent(event)
                        false
                    }
                    setOnScrollChangeListener { _, _, down, _, _ ->
                        // A chapter that is still being laid out has no length yet: where
                        // the user is in it is found once it settled.
                        val range = range()
                        if (range > SLACK) within = (down.toFloat() / range).coerceIn(0f, 1f)
                    }
                    webViewClient = object : WebViewClient() {
                        private fun refused() = WebResourceResponse("text/plain", "utf-8", 404, "Not found", emptyMap(), ByteArrayInputStream(ByteArray(0)))

                        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                            val url = request.url
                            if (url.scheme != "https" && url.scheme != "http") return null
                            // A book gets its own files and nothing from anywhere else.
                            if (url.host != BOOK_HOST) return refused()
                            val path = url.path.orEmpty().trimStart('/')
                            return try {
                                val bytes = runBlocking { Core.bridge.epubResource(file.id, file.nodeUrl, path) }
                                val kind = mime(path)
                                val page = kind == "application/xhtml+xml" || kind == "text/html"
                                WebResourceResponse(
                                    kind,
                                    if (page || kind.startsWith("text/")) "utf-8" else null,
                                    ByteArrayInputStream(if (page) styled(bytes, position.style) else bytes),
                                )
                            } catch (err: BridgeException) {
                                refused()
                            }
                        }

                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                            val url = request.url
                            // A link out of the book leads nowhere here.
                            if (url.host != BOOK_HOST) return true
                            val path = url.path.orEmpty().trimStart('/')
                            val index = chapters.indexOfFirst { it.path == path }
                            if (index < 0) return true
                            // Within the chapter the web view finds the place itself.
                            if (index == position.chapter) return false
                            open(index, url.fragment)
                            return true
                        }

                        override fun onPageFinished(view: WebView, url: String?) {
                            position.spoken?.let { view.evaluateJavascript(marked(it), null) }
                            settle(view, 8)
                        }

                        /** Goes to where the user was, once the chapter is long enough for it. */
                        private fun settle(view: WebView, tries: Int) {
                            val block = position.block
                            if (position.fragment != null) {
                                position.fragment = null
                                return
                            }
                            if (block != null) {
                                position.block = null
                                view.evaluateJavascript(toBlock(block), null)
                                return
                            }
                            val wanted = position.within
                            val range = view.range()
                            if (range <= SLACK) {
                                // Not laid out yet, or a chapter that fits on the screen: that one is read as it shows.
                                if (tries > 0) {
                                    view.postDelayed({ settle(view, tries - 1) }, 100)
                                } else if (view.contentHeight > 0) {
                                    within = 1f
                                }
                                return
                            }
                            if (wanted <= 0f) return
                            position.within = 0f
                            view.scrollTo(0, (wanted * range).toInt())
                        }
                    }
                    web = this
                }
            },
            modifier = Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.displayCutout),
        )
        AnimatedVisibility(bars, enter = fadeIn(), exit = fadeOut()) {
            Box(Modifier.fillMaxSize()) {
                Row(
                    Modifier
                        .align(Alignment.TopCenter)
                        .fillMaxWidth()
                        .background(colors.surfaceContainer)
                        .safeDrawingPadding()
                        .padding(4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = { model.reading = null }) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                    }
                    Text(
                        book.title ?: reading.book.item.title,
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    fun size(to: Int) {
                        percent = to.coerceIn(70, 220)
                        kept.edit().putInt("text", percent).apply()
                    }
                    if (chapters.any { it.readAloud != null }) {
                        IconButton(onClick = { speaking = !speaking }, enabled = speaking || spoken?.isNotEmpty() == true) {
                            Icon(
                                painterResource(if (speaking) R.drawable.ic_pause else R.drawable.ic_play),
                                stringResource(if (speaking) R.string.pause_reading_aloud else R.string.read_aloud),
                            )
                        }
                    }
                    IconButton(onClick = { size(percent - 10) }, enabled = percent > 70) {
                        Icon(painterResource(R.drawable.ic_remove), stringResource(R.string.smaller_text))
                    }
                    IconButton(onClick = { size(percent + 10) }, enabled = percent < 220) {
                        Icon(Icons.Default.Add, stringResource(R.string.larger_text))
                    }
                    IconButton(onClick = { contents = true }) {
                        Icon(Icons.AutoMirrored.Filled.List, stringResource(R.string.contents))
                    }
                }
                Row(
                    Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .background(colors.surfaceContainer)
                        .safeDrawingPadding()
                        .padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(onClick = { open(chapter - 1) }, enabled = chapter > 0) {
                        Text(stringResource(R.string.previous))
                    }
                    Text(
                        stringResource(R.string.chapter_of, chapter + 1, chapters.size) + " • " + (fraction() * 100).roundToInt() + "%",
                        Modifier.weight(1f).padding(horizontal = 8.dp),
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    TextButton(onClick = { open(chapter + 1) }, enabled = chapter < chapters.lastIndex) {
                        Text(stringResource(R.string.next))
                    }
                }
            }
        }
    }

    if (contents) {
        ModalBottomSheet(onDismissRequest = { contents = false }) {
            Text(
                stringResource(R.string.contents),
                Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                style = MaterialTheme.typography.titleMedium,
            )
            LazyColumn(Modifier.fillMaxWidth()) {
                if (book.contents.isEmpty()) {
                    // A book that lists nothing still has its chapters.
                    itemsIndexed(chapters) { index, _ ->
                        ContentsLine(stringResource(R.string.chapter_number, index + 1), 0, index == chapter) {
                            contents = false
                            open(index)
                        }
                    }
                } else {
                    itemsIndexed(book.contents) { _, entry ->
                        val index = chapters.indexOfFirst { it.path == entry.path }
                        ContentsLine(entry.title, entry.depth.toInt(), index == chapter && entry.fragment == null) {
                            contents = false
                            if (index >= 0) open(index, entry.fragment)
                        }
                    }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
    }
}

@Composable
private fun ContentsLine(title: String, depth: Int, here: Boolean, onClick: () -> Unit) {
    Text(
        title,
        Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(start = (16 + 16 * depth.coerceAtMost(4)).dp, end = 16.dp, top = 12.dp, bottom = 12.dp),
        style = MaterialTheme.typography.bodyLarge,
        fontWeight = if (here) FontWeight.Bold else null,
        color = if (here) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
    )
}
