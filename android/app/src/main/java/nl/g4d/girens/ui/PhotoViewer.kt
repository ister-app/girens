package nl.g4d.girens.ui

import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.foundation.focusable
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import kotlinx.coroutines.delay
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import android.net.Uri
import android.widget.MediaController
import android.widget.VideoView
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.ui.viewinterop.AndroidView
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Photo
import nl.g4d.girens.core.PhotoInfo
import nl.g4d.girens.core.PhotoKind
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

/** `2024-05-01T12:30:00` as a date and a time, the way the phone writes them. */
private fun moment(takenAt: String): String = try {
    LocalDateTime.parse(takenAt).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.LONG, FormatStyle.SHORT).withLocale(Locale.getDefault()))
} catch (err: Exception) {
    takenAt
}

/** How long a photo stays up in a slideshow. */
private const val SLIDE_MS = 5000L

/**
 * Photos one by one over the whole screen: a swipe goes to the next, two
 * fingers or a double tap look closer, a tap hides what is around it.
 */
@Composable
fun PhotoViewerScreen(model: AppModel, viewer: PhotoViewer) {
    val photos = viewer.photos
    if (photos.isEmpty()) {
        LaunchedEffect(Unit) { model.viewer = null }
        return
    }
    val pager = rememberPagerState(viewer.index.coerceIn(0, photos.lastIndex)) { photos.size }
    // On a television the photo comes first: its remote then goes through the photos.
    val tv = LocalTv.current
    var bars by remember { mutableStateOf(!tv) }
    var info by remember { mutableStateOf(false) }
    var picks by remember { mutableStateOf(false) }
    var trashes by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    // Whether a photo is zoomed in on: then a drag moves it and not the row of photos.
    var close by remember { mutableStateOf(false) }
    // The video that plays, by the id of its photo.
    var playing by remember { mutableStateOf<String?>(null) }
    // The hearts given or taken here, until the lists are asked again.
    val hearts = remember { mutableStateMapOf<String, Boolean>() }
    val photo = photos[pager.currentPage.coerceIn(0, photos.lastIndex)]
    val favorite = hearts[photo.id] ?: photo.favorite
    val album = viewer.album
    Immersive(hidden = !bars)

    // A slideshow: every photo stays up for a while, a video plays out.
    var slides by remember { mutableStateOf(false) }
    var played by remember { mutableStateOf<String?>(null) }
    val view = LocalView.current
    DisposableEffect(slides) {
        view.keepScreenOn = slides
        onDispose { view.keepScreenOn = false }
    }
    LaunchedEffect(slides, pager.currentPage, playing) {
        if (!slides || playing != null) return@LaunchedEffect
        if (photo.kind == PhotoKind.VIDEO && photo.videoFile != null && played != photo.id) {
            played = photo.id
            playing = photo.id
            return@LaunchedEffect
        }
        delay(if (played == photo.id) 1500 else SLIDE_MS)
        if (pager.currentPage >= photos.lastIndex) slides = false else pager.animateScrollToPage(pager.currentPage + 1)
    }

    /** Leaves the photo that shows out, after it went somewhere else. */
    fun drop() {
        val rest = photos.filter { it.id != photo.id }
        model.viewer = if (rest.isEmpty()) null else viewer.copy(photos = rest, index = pager.currentPage.coerceAtMost(rest.lastIndex))
    }

    // The remote of a television is on the photo while the bars are away:
    // left and right go through the photos, anything else brings the bars,
    // and then it is on the first button of those.
    val picture = remember { FocusRequester() }
    val first = remember { FocusRequester() }
    val scope = rememberCoroutineScope()
    val keys = if (!tv) Modifier else Modifier
        .tvTrap()
        .focusRequester(picture)
        .focusable()
        .onPreviewKeyEvent { event ->
            // Before Android 16 the button to go back comes here as a key,
            // and would only take the remote off the bars: it puts them
            // away first, and then the photo.
            if (event.key == Key.Back) {
                if (event.type == KeyEventType.KeyUp) {
                    if (bars) bars = false else model.viewer = null
                }
                return@onPreviewKeyEvent true
            }
            if (bars || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            when (event.key) {
                Key.DirectionRight -> scope.launch { pager.animateScrollToPage((pager.currentPage + 1).coerceAtMost(photos.lastIndex)) }
                Key.DirectionLeft -> scope.launch { pager.animateScrollToPage((pager.currentPage - 1).coerceAtLeast(0)) }
                Key.DirectionCenter, Key.Enter, Key.NumPadEnter, Key.DirectionUp, Key.DirectionDown -> {
                    slides = false
                    bars = true
                }
                else -> return@onPreviewKeyEvent false
            }
            true
        }
    if (tv) {
        LaunchedEffect(bars, playing) {
            val to = if (bars) first else picture
            repeat(10) {
                if (to.requestFocus()) return@LaunchedEffect
                delay(50)
            }
            picture.requestFocus()
        }
        // Back puts the bars away first.
        BackHandler(bars) { bars = false }
    }
    Box(Modifier.fillMaxSize().background(Color.Black).then(keys)) {
        HorizontalPager(pager, Modifier.fillMaxSize(), userScrollEnabled = !close, key = { photos[it].id }) { page ->
            val shown = photos[page]
            if (playing == shown.id && page == pager.currentPage) {
                PhotoVideo(shown, onTap = { bars = !bars }) { playing = null }
            } else {
                ZoomablePhoto(shown, onTap = { bars = !bars }, onClose = { if (page == pager.currentPage) close = it })
            }
        }
        AnimatedVisibility(bars, enter = fadeIn(), exit = fadeOut()) {
            CompositionLocalProvider(LocalContentColor provides Color.White) {
                Box(Modifier.fillMaxSize()) {
                    Row(
                        Modifier
                            .align(Alignment.TopCenter)
                            .fillMaxWidth()
                            .background(Color.Black.copy(alpha = 0.45f))
                            .safeDrawingPadding()
                            .padding(4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = { model.viewer = null }, Modifier.focusRequester(first)) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                        }
                        Column(Modifier.weight(1f)) {
                            Text(moment(photo.takenAt), style = MaterialTheme.typography.titleSmall, maxLines = 1)
                            if (photo.kind == PhotoKind.LIVE) {
                                Text(stringResource(R.string.live_photo), style = MaterialTheme.typography.labelSmall)
                            }
                        }
                        if (photos.size > 1) {
                            IconButton(onClick = {
                                slides = !slides
                                if (slides) bars = false
                            }) {
                                Icon(
                                    painterResource(if (slides) R.drawable.ic_pause else R.drawable.ic_play),
                                    stringResource(if (slides) R.string.stop_slideshow else R.string.slideshow),
                                )
                            }
                        }
                        if (!photo.trashed && album != null && (album.canManage || album.canContribute)) {
                            Box {
                                IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
                                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                                    if (album.canManage || album.isOwner) {
                                        DropdownMenuItem(
                                            text = { Text(stringResource(R.string.set_as_cover)) },
                                            onClick = {
                                                menu = false
                                                model.changePhotos { Core.bridge.setPhotoAlbumCover(album.id, photo.id) }
                                            },
                                        )
                                    }
                                    DropdownMenuItem(
                                        text = { Text(stringResource(R.string.remove_from_album)) },
                                        onClick = {
                                            menu = false
                                            model.changePhotos { Core.bridge.removePhotosFromAlbum(album.id, listOf(photo.id)) }
                                            drop()
                                        },
                                    )
                                }
                            }
                        }
                    }
                    if (photo.kind == PhotoKind.VIDEO && photo.videoFile != null && playing != photo.id) {
                        IconButton(
                            onClick = {
                                playing = photo.id
                                bars = false
                            },
                            Modifier
                                .align(Alignment.Center)
                                .size(72.dp)
                                .background(Color.Black.copy(alpha = 0.6f), CircleShape),
                        ) {
                            Icon(painterResource(R.drawable.ic_play), stringResource(R.string.play), Modifier.size(40.dp))
                        }
                    }
                    Row(
                        Modifier
                            .align(Alignment.BottomCenter)
                            .fillMaxWidth()
                            .background(Color.Black.copy(alpha = 0.45f))
                            .safeDrawingPadding()
                            .padding(4.dp),
                        horizontalArrangement = Arrangement.SpaceEvenly,
                    ) {
                        if (photo.trashed) {
                            IconButton(onClick = { model.changePhotos { Core.bridge.restorePhotos(listOf(photo.id)) }; drop() }) {
                                Icon(painterResource(R.drawable.ic_restore), stringResource(R.string.restore))
                            }
                            IconButton(onClick = { info = true }) { Icon(Icons.Default.Info, stringResource(R.string.info)) }
                            IconButton(onClick = { trashes = true }) { Icon(Icons.Default.Delete, stringResource(R.string.delete_forever)) }
                        } else {
                            IconButton(
                                onClick = {
                                    hearts[photo.id] = !favorite
                                    model.changePhotos { Core.bridge.setPhotosFavorite(listOf(photo.id), !favorite) }
                                },
                            ) {
                                Icon(
                                    painterResource(if (favorite) R.drawable.ic_heart else R.drawable.ic_heart_outline),
                                    stringResource(if (favorite) R.string.unfavorite else R.string.favorite),
                                    tint = if (favorite) MaterialTheme.colorScheme.primaryContainer else Color.White,
                                )
                            }
                            IconButton(onClick = { info = true }) { Icon(Icons.Default.Info, stringResource(R.string.info)) }
                            IconButton(onClick = { picks = true }) {
                                Icon(painterResource(R.drawable.ic_album_add), stringResource(R.string.add_to_album))
                            }
                            IconButton(onClick = { trashes = true }) { Icon(Icons.Default.Delete, stringResource(R.string.move_to_trash)) }
                        }
                    }
                }
            }
        }
    }
    if (info) PhotoInfoSheet(photo) { info = false }
    if (picks) {
        AlbumPicker(model, onClose = { picks = false }) { to ->
            model.changePhotos { Core.bridge.addPhotosToAlbum(to, listOf(photo.id)) }
        }
    }
    if (trashes) {
        val forever = photo.trashed
        ConfirmDialog(
            stringResource(if (forever) R.string.delete_forever else R.string.move_to_trash),
            if (forever) {
                stringResource(R.string.delete_forever_confirm)
            } else {
                stringResource(R.string.trash_note, model.photoConfig?.trashDays?.toInt() ?: 0)
            },
            stringResource(if (forever) R.string.delete_forever else R.string.move_to_trash),
            onClose = { trashes = false },
        ) {
            val id = photo.id
            model.changePhotos { if (forever) Core.bridge.purgePhotos(listOf(id)) else Core.bridge.trashPhotos(listOf(id)) }
            drop()
        }
    }
}

/**
 * A photo as large as the screen lets it be. Two fingers or a double tap
 * look closer; the sharper picture is fetched only then.
 */
@Composable
private fun ZoomablePhoto(photo: Photo, onTap: () -> Unit, onClose: (Boolean) -> Unit) {
    var zoom by remember { mutableFloatStateOf(1f) }
    var moved by remember { mutableStateOf(Offset.Zero) }
    LaunchedEffect(zoom > 1f) { onClose(zoom > 1f) }
    Box(
        Modifier
            .fillMaxSize()
            .pointerInput(photo.id) {
                detectTapGestures(
                    onTap = { onTap() },
                    onDoubleTap = {
                        zoom = if (zoom > 1f) 1f else 2.5f
                        moved = Offset.Zero
                    },
                )
            }
            .pointerInput(photo.id) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val event = awaitPointerEvent()
                        // One finger on a photo that fits is for the row of photos.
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
        PhotoPicture(photo, Modifier.fillMaxSize(), scale = ContentScale.Fit, plain = true)
        if (zoom > 1f) PhotoPicture(photo, Modifier.fillMaxSize(), full = true, scale = ContentScale.Fit, plain = true)
    }
}

@Composable
private fun InfoLine(name: String, value: String?) {
    if (value.isNullOrBlank()) return
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 6.dp)) {
        Text(name, Modifier.weight(0.4f), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Text(value, Modifier.weight(0.6f), style = MaterialTheme.typography.bodyMedium)
    }
}

/** What the camera and the server know about a photo. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PhotoInfoSheet(photo: Photo, onClose: () -> Unit) {
    val info by produceState<PhotoInfo?>(null, photo.id) {
        value = try {
            Core.bridge.photoInfo(photo.id)
        } catch (err: BridgeException) {
            null
        }
    }
    ModalBottomSheet(onDismissRequest = onClose) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
            Text(photo.fileName, Modifier.padding(horizontal = 24.dp, vertical = 8.dp), style = MaterialTheme.typography.titleMedium)
            InfoLine(stringResource(R.string.info_taken), moment(photo.takenAt))
            val size = if (photo.width != null && photo.height != null) "${photo.width} × ${photo.height}" else null
            val known = info
            if (known == null) {
                InfoLine(stringResource(R.string.info_size), size)
                SkeletonLines(2)
                return@Column
            }
            val megabytes = String.format(Locale.getDefault(), "%.1f MB", known.sizeBytes.toLong() / 1_000_000.0)
            InfoLine(stringResource(R.string.info_size), listOfNotNull(size, megabytes).joinToString(" · "))
            InfoLine(stringResource(R.string.info_place), known.place)
            InfoLine(stringResource(R.string.info_camera), known.camera)
            InfoLine(stringResource(R.string.info_lens), known.lens)
            InfoLine(
                stringResource(R.string.info_exposure),
                listOfNotNull(
                    known.fNumber?.let { "f/${it.toString().removeSuffix(".0")}" },
                    known.exposureTime?.let { "$it s" },
                    known.iso?.let { "ISO $it" },
                    known.focalLength?.let { "${it.toString().removeSuffix(".0")} mm" },
                ).joinToString(" · "),
            )
            InfoLine(stringResource(R.string.folder), known.folder)
            InfoLine(stringResource(R.string.info_uploaded_by), known.uploadedBy)
            InfoLine(stringResource(R.string.albums), known.albums.joinToString(", ") { it.name })
        }
    }
}

/** The video of a photo, played by the system from where the server has it. */
@Composable
private fun PhotoVideo(photo: Photo, onTap: () -> Unit, onEnd: () -> Unit) {
    val file = photo.videoFile ?: return
    val address by produceState<String?>(null, photo.id) {
        value = try {
            Core.bridge.photoVideo(file, photo.nodeUrl)
        } catch (err: BridgeException) {
            onEnd()
            null
        }
    }
    Box(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
        // The still shows until the first picture of the video is there.
        var started by remember(photo.id) { mutableStateOf(false) }
        val from = address
        if (from != null) {
            AndroidView(
                factory = { context ->
                    VideoView(context).apply {
                        setMediaController(MediaController(context).also { it.setAnchorView(this) })
                        setOnPreparedListener {
                            started = true
                            start()
                        }
                        setOnCompletionListener { onEnd() }
                        setOnErrorListener { _, _, _ ->
                            onEnd()
                            true
                        }
                        setOnClickListener { onTap() }
                        setVideoURI(Uri.parse(from))
                    }
                },
                modifier = Modifier.fillMaxSize(),
                onRelease = { it.stopPlayback() },
            )
        }
        if (!started) {
            PhotoPicture(photo, Modifier.fillMaxSize(), scale = ContentScale.Fit, plain = true)
            CircularProgressIndicator(color = Color.White)
        }
    }
}
