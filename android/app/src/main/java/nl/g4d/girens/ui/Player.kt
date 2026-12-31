package nl.g4d.girens.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import nl.g4d.girens.ExoPage
import android.graphics.Rect
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import kotlin.math.roundToInt
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.material3.LocalContentColor
import android.os.Build
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.material3.FilterChip
import androidx.compose.ui.draw.blur
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import nl.g4d.girens.core.Kind
import androidx.compose.material3.SliderDefaults
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Android
import nl.g4d.girens.core.Skippable
import nl.g4d.girens.core.Start
import nl.g4d.girens.core.Stream

/**
 * Where the video is drawn: by mpv, which fits it in itself, or by the
 * player of Android, which fills what it gets, so that this is then given
 * the shape of the video.
 */
@Composable
fun VideoSurface(modifier: Modifier = Modifier) {
    val aspect = ExoPage.aspect.takeIf { ExoPage.active }
    DisposableEffect(Unit) { onDispose { SmallWindow.from = null } }
    // Where the video is on the screen: a small window grows out of there.
    val placed = Modifier.onGloballyPositioned { at ->
        val bounds = at.boundsInWindow()
        val now = Rect(bounds.left.roundToInt(), bounds.top.roundToInt(), bounds.right.roundToInt(), bounds.bottom.roundToInt())
        if (now != SmallWindow.from) SmallWindow.from = now
    }
    BoxWithConstraints(modifier.clipToBounds().then(placed), contentAlignment = Alignment.Center) {
        val shaped = when {
            aspect == null || maxHeight.value <= 0f -> Modifier.fillMaxSize()
            // Wider than the screen is tall: bars above and below, unless
            // it is to fill the screen, with its sides cut off.
            (aspect > maxWidth.value / maxHeight.value) != ExoPage.fills ->
                Modifier.requiredWidth(maxWidth).requiredHeight(maxWidth / aspect)
            else -> Modifier.requiredHeight(maxHeight).requiredWidth(maxHeight * aspect)
        }
        AndroidView(
            factory = { context ->
                SurfaceView(context).apply {
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            ExoPage.setSurface(holder.surface)
                        }

                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                            ExoPage.setSurfaceSize(width, height)
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            ExoPage.setSurface(null)
                        }
                    })
                }
            },
            modifier = shaped,
        )
    }
}

/** The subtitles the player of Android shows: mpv draws its own. */
@Composable
fun PlayerSubtitles(modifier: Modifier = Modifier) {
    val lines = ExoPage.lines
    if (!ExoPage.active || lines.isEmpty()) return
    BoxWithConstraints(modifier) {
        for (line in lines) {
            val picture = line.picture
            if (picture != null) {
                Image(
                    picture.bitmap.asImageBitmap(),
                    null,
                    Modifier
                        .offset(maxWidth * picture.left, maxHeight * picture.top)
                        .size(maxWidth * picture.width, maxHeight * picture.height),
                )
            }
        }
        val text = lines.mapNotNull { it.text }.joinToString("\n")
        if (text.isNotEmpty()) {
            // In a small window above other apps the letters are small with it.
            val tiny = maxHeight < 240.dp
            val size = (maxHeight.value / 20f).coerceIn(if (tiny) 7f else 16f, 44f).sp
            val style = TextStyle(fontSize = size, lineHeight = size * 1.25f, textAlign = TextAlign.Center)
            Box(Modifier.align(Alignment.BottomCenter).padding(horizontal = if (tiny) 8.dp else 32.dp).padding(bottom = maxHeight / 14)) {
                // An edge around the letters, so that they read on any picture.
                Text(text, style = style.copy(drawStyle = Stroke(width = size.value / 4, join = StrokeJoin.Round)), color = Color.Black)
                Text(text, style = style, color = Color.White)
            }
        }
    }
}

/** The slider with the position, which follows the finger while it drags. */
@Composable
private fun Timeline(model: AppModel, playing: Playing) {
    val duration = (playing.item.durationMs?.toLong() ?: 0L).coerceAtLeast(1L)
    // Where the finger left the slider, until the player tells where it is.
    var dragged by remember { mutableStateOf<Float?>(null) }
    LaunchedEffect(playing.positionMs) { dragged = null }
    val position = dragged ?: playing.positionMs.toFloat().coerceIn(0f, duration.toFloat())
    val state = remember(duration) { SliderState(value = position, trackRange = 0f..duration.toFloat()) }
    if (!state.isDragging) state.value = position
    Column {
        Slider(
            state,
            onValueChange = {
                state.value = it
                dragged = it
            },
            onValueChangeFinished = {
                val target = state.value
                model.act { Core.bridge.seekTo(target.toLong().toULong()) }
            },
            // Both players are dark: yellow for what was played, on white.
            colors = SliderDefaults.colors(
                thumbColor = MaterialTheme.colorScheme.primaryContainer,
                activeTrackColor = MaterialTheme.colorScheme.primaryContainer,
                inactiveTrackColor = Color.White.copy(alpha = 0.3f),
            ),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(clock(position.toLong()), style = MaterialTheme.typography.labelMedium)
            Text(clock(duration), style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun Transport(model: AppModel, playing: Playing, video: Boolean) {
    val state = model.player
    Row(
        if (video) Modifier.fillMaxWidth() else Modifier,
        horizontalArrangement = Arrangement.spacedBy(if (video) 20.dp else 8.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (video) {
            IconButton(onClick = { model.act { Core.bridge.seekBy(-10) } }) {
                Icon(painterResource(R.drawable.ic_replay), stringResource(R.string.back_10), Modifier.size(30.dp))
            }
        } else {
            IconButton(onClick = { model.act { Core.bridge.previous() } }) {
                Icon(painterResource(R.drawable.ic_skip_previous), stringResource(R.string.previous), Modifier.size(34.dp))
            }
        }
        IconButton(onClick = { model.act { Core.bridge.playPause() } }, Modifier.size(72.dp)) {
            if (playing.loading) {
                CircularProgressIndicator(color = LocalContentColor.current)
            } else {
                Icon(
                    painterResource(if (playing.paused) R.drawable.ic_play else R.drawable.ic_pause),
                    stringResource(if (playing.paused) R.string.play else R.string.pause),
                    Modifier.size(56.dp),
                )
            }
        }
        if (video) {
            IconButton(onClick = { model.act { Core.bridge.seekBy(30) } }) {
                Icon(painterResource(R.drawable.ic_forward), stringResource(R.string.forward_30), Modifier.size(30.dp))
            }
        }
        if (!video || state?.hasNext == true) {
            IconButton(onClick = { model.act { Core.bridge.next() } }, enabled = state?.hasNext == true) {
                Icon(painterResource(R.drawable.ic_skip_next), stringResource(R.string.next), Modifier.size(34.dp))
            }
        }
    }
}

/** The player over the whole screen: the video with its controls, or the cover of what sounds. */
@Composable
fun PlayerScreen(model: AppModel, playing: Playing) {
    val video = playing.video || (playing.loading && playing.item.isVideo())
    val view = LocalView.current
    DisposableEffect(video) {
        view.keepScreenOn = video
        onDispose { view.keepScreenOn = false }
    }
    // A Chromecast or another player shows the picture: here is its cover and what to steer it with.
    if (video && model.elsewhere() == null) VideoPlayer(model, playing) else SoundPlayer(model, playing)
}

/**
 * The player of what only sounds: its cover before a blur of itself, what
 * it is, the stars to rate it with and the buttons, and below those, a
 * scroll away, what played before and what plays next. It comes up from
 * the bottom and is dragged back down from its top.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SoundPlayer(model: AppModel, playing: Playing) {
    var sleeps by remember { mutableStateOf(false) }
    var more by remember { mutableStateOf(false) }
    var casts by remember { mutableStateOf(false) }
    val receiver = model.elsewhere()
    // Which of the two lists below shows: what plays next, or what played.
    var before by remember { mutableStateOf(false) }
    val item = playing.item
    val state = model.player
    val queue = state?.queue.orEmpty()
    val current = (state?.queueIndex?.toInt() ?: 0).coerceIn(0, (queue.size - 1).coerceAtLeast(0))
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val drag = remember { QueueDrag(model, scope, list) }
    // What was taken out of the queue can be put back for a moment.
    val undo = remember { SnackbarHostState() }
    val removed = stringResource(R.string.removed_from_queue)
    val back = stringResource(R.string.undo)
    val tvHere = LocalTv.current
    drag.onRemoved = {
        if (!tvHere) {
            scope.launch {
                undo.currentSnackbarData?.dismiss()
                val answer = undo.showSnackbar(removed, actionLabel = back, duration = SnackbarDuration.Short)
                if (answer == SnackbarResult.ActionPerformed) model.act { Core.bridge.restoreQueued() }
            }
        }
    }
    // How far down the player is: all of its height when it opens, by the finger after that.
    var height by remember { mutableFloatStateOf(0f) }
    var hidden by remember { mutableFloatStateOf(1f) }
    var down by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(Unit) { animate(1f, 0f, animationSpec = tween(320)) { value, _ -> hidden = value } }
    val close: () -> Unit = {
        scope.launch {
            animate(down, height, animationSpec = tween(200)) { value, _ -> down = value }
            model.playerOpen = false
        }
    }
    // Let go of: away when it is far or fast enough, back up otherwise.
    val settle: suspend (Float) -> Unit = { speed ->
        if (down > height * 0.3f || speed > 1500f) {
            animate(down, height, speed, tween(200)) { value, _ -> down = value }
            model.playerOpen = false
        } else {
            animate(down, 0f) { value, _ -> down = value }
        }
    }
    // A drag down at the top of the list moves the player, and so does the way back up.
    val sheet = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (down <= 0f || available.y >= 0f) return Offset.Zero
                val to = (down + available.y).coerceAtLeast(0f)
                val used = to - down
                down = to
                return Offset(0f, used)
            }

            override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                if (available.y <= 0f || source != NestedScrollSource.UserInput) return Offset.Zero
                down += available.y
                return Offset(0f, available.y)
            }

            override suspend fun onPreFling(available: Velocity): Velocity {
                if (down <= 0f) return Velocity.Zero
                settle(available.y)
                return available
            }
        }
    }
    val goTo: (String) -> Unit = { id ->
        model.act {
            val target = Core.bridge.item(id)
            model.playerOpen = false
            model.open(Page.Details(target))
        }
    }
    // The remote of a television starts at the button to pause with.
    val tv = LocalTv.current
    val pause = remember { FocusRequester() }
    if (tv) {
        LaunchedEffect(Unit) {
            repeat(10) {
                if (pause.requestFocus()) return@LaunchedEffect
                delay(50)
            }
        }
    }
    Box(
        Modifier
            .fillMaxSize()
            .tvTrap()
            .onSizeChanged { height = it.height.toFloat() }
            .graphicsLayer { translationY = hidden * size.height + down }
            .background(Color.Black)
            // Nothing of a touch reaches the page underneath.
            .pointerInput(Unit) { detectTapGestures { } },
    ) {
        val blurred = if (Build.VERSION.SDK_INT >= 31) Modifier.blur(60.dp) else Modifier
        Cover(item, Modifier.fillMaxSize().then(blurred))
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f)))
        CompositionLocalProvider(LocalContentColor provides Color.White) {
            BoxWithConstraints(Modifier.fillMaxSize()) {
                // Beside each other where the screen is wider than high.
                val wide = maxWidth > maxHeight
                // The lists scroll on under the bar at the bottom of the system; the player itself stays clear of it.
                val bars = WindowInsets.safeDrawing.asPaddingValues()
                val above = Modifier.padding(top = bars.calculateTopPadding())
                val below = PaddingValues(bottom = bars.calculateBottomPadding())
                val page = maxHeight - bars.calculateTopPadding() - bars.calculateBottomPadding()
                val top: @Composable () -> Unit = {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = close) {
                            Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.close), Modifier.size(32.dp))
                        }
                        Spacer(Modifier.weight(1f))
                        // Where it plays, when that is not here, and the way to change it.
                        if (receiver != null) {
                            Row(
                                Modifier
                                    .clip(RoundedCornerShape(50))
                                    .background(MaterialTheme.colorScheme.primaryContainer)
                                    .clickable { casts = true }
                                    .padding(horizontal = 12.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                val dark = MaterialTheme.colorScheme.onPrimaryContainer
                                Icon(painterResource(R.drawable.ic_cast), null, Modifier.size(18.dp), tint = dark)
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    stringResource(R.string.cast_playing_on, receiver),
                                    color = dark,
                                    style = MaterialTheme.typography.labelLarge,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Spacer(Modifier.width(8.dp))
                        } else if (!tv) {
                            CastButton(model, light = true)
                        }
                    }
                }
                val cover: @Composable (Modifier) -> Unit = { modifier ->
                    Cover(item, modifier.aspectRatio(1f).clip(RoundedCornerShape(20.dp)))
                }
                val controls: @Composable () -> Unit = {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            (item.performers ?: item.grandparentTitle).orEmpty(),
                            Modifier.clip(RoundedCornerShape(4.dp)).clickable(enabled = item.grandparentId != null) {
                                item.grandparentId?.let(goTo)
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            color = Color.White.copy(alpha = 0.75f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            item.title,
                            Modifier.padding(vertical = 4.dp),
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold,
                            maxLines = 2,
                            textAlign = TextAlign.Center,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            item.parentTitle.orEmpty(),
                            Modifier.clip(RoundedCornerShape(4.dp)).clickable(enabled = item.parentId != null) {
                                item.parentId?.let(goTo)
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            color = Color.White.copy(alpha = 0.75f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (item.kind == Kind.TRACK) RatingStars(model, item, Modifier.padding(top = 8.dp), light = true)
                        Spacer(Modifier.height(8.dp))
                        Timeline(model, playing)
                        Spacer(Modifier.height(4.dp))
                        Row(
                            Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceEvenly,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            IconButton(onClick = { model.act { Core.bridge.previous() } }, Modifier.size(56.dp)) {
                                Icon(painterResource(R.drawable.ic_skip_previous), stringResource(R.string.previous), Modifier.size(40.dp))
                            }
                            // The one button that stands out: dark on the yellow of the timeline.
                            Box(
                                Modifier
                                    .size(72.dp)
                                    .focusRequester(pause)
                                    .tvFocus(CircleShape, Color.White)
                                    .clip(CircleShape)
                                    .background(MaterialTheme.colorScheme.primaryContainer)
                                    .clickable { model.act { Core.bridge.playPause() } },
                                contentAlignment = Alignment.Center,
                            ) {
                                val dark = MaterialTheme.colorScheme.onPrimaryContainer
                                if (playing.loading) {
                                    CircularProgressIndicator(Modifier.size(36.dp), color = dark)
                                } else {
                                    Icon(
                                        painterResource(if (playing.paused) R.drawable.ic_play else R.drawable.ic_pause),
                                        stringResource(if (playing.paused) R.string.play else R.string.pause),
                                        Modifier.size(48.dp),
                                        tint = dark,
                                    )
                                }
                            }
                            IconButton(
                                onClick = { model.act { Core.bridge.next() } },
                                Modifier.size(56.dp),
                                enabled = state?.hasNext == true,
                            ) {
                                Icon(
                                    painterResource(R.drawable.ic_skip_next),
                                    stringResource(R.string.next),
                                    Modifier.size(40.dp),
                                    tint = Color.White.copy(alpha = if (state?.hasNext == true) 1f else 0.3f),
                                )
                            }
                        }
                    }
                }
                // What is used less, in a row at the bottom: the first of it brings the queue up.
                val bar: @Composable () -> Unit = {
                    Row(
                        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
                        horizontalArrangement = Arrangement.SpaceEvenly,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        // On a television the queue stands beside the player: nothing to bring
                        // up. There the button to stop has its place: the way back only puts the player away.
                        if (tv) {
                            Toggle(R.drawable.ic_stop, R.string.stop, on = false) { model.stop() }
                        } else {
                            Toggle(R.drawable.ic_queue, R.string.show_queue, on = false) {
                                scope.launch { list.animateScrollToItem(1) }
                            }
                        }
                        Toggle(R.drawable.ic_repeat, R.string.repeat, model.repeat) {
                            model.act { Core.bridge.setRepeat(!model.repeat) }
                        }
                        IconButton(onClick = { more = true }) {
                            Icon(Icons.Default.MoreVert, stringResource(R.string.more), tint = Color.White.copy(alpha = 0.6f))
                        }
                        Toggle(R.drawable.ic_sleep, R.string.sleep_timer, model.sleeps) { sleeps = true }
                        Toggle(R.drawable.ic_shuffle, R.string.shuffle, state?.shuffled == true) {
                            model.act { Core.bridge.setShuffle(state?.shuffled != true) }
                        }
                    }
                }
                // What played, the last of it first, or what plays next: each with its place in the queue.
                val lines = if (before) (current - 1 downTo 0).toList() else (current + 1..queue.lastIndex).toList()
                // Each is moved within its own list.
                val among = if (before) 0 until current else current + 1..queue.lastIndex
                val lists: LazyListScope.() -> Unit = {
                    item(key = "tabs") {
                        Column(Modifier.height(QUEUE_TABS)) {
                            Row(Modifier.padding(horizontal = 4.dp)) {
                                QueueTab(R.string.back_to, before) { before = true }
                                QueueTab(R.string.up_next, !before) { before = false }
                            }
                            HorizontalDivider(color = Color.White.copy(alpha = 0.24f))
                        }
                    }
                    items(lines.size, key = { queueKey(lines[it]) }) { at ->
                        val index = lines[at]
                        QueueLine(model, queue[index], index, plays = false, drag, among)
                    }
                    // As high as the screen, so that the tabs come to rest at its top.
                    item(key = "rest") {
                        val rest = if (tv) {
                            if (lines.isEmpty()) 160.dp else 24.dp
                        } else {
                            (page - QUEUE_TABS - QUEUE_LINE * lines.size).coerceAtLeast(32.dp)
                        }
                        Box(Modifier.fillMaxWidth().height(rest), contentAlignment = Alignment.Center) {
                            if (lines.isEmpty()) {
                                Text(
                                    stringResource(if (before) R.string.no_previous else R.string.no_up_next),
                                    color = Color.White.copy(alpha = 0.4f),
                                )
                            }
                        }
                    }
                }
                if (tv) {
                    // On a television nothing of the player moves: the cover with all
                    // there is to press under it, and beside that the queue, which
                    // scrolls by itself. Away from the edges, which a television may not show.
                    Row(Modifier.fillMaxSize().padding(horizontal = 48.dp, vertical = 28.dp), horizontalArrangement = Arrangement.spacedBy(40.dp)) {
                        Column(Modifier.weight(0.46f).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally) {
                            Box(Modifier.weight(1f).padding(bottom = 16.dp), contentAlignment = Alignment.Center) {
                                cover(Modifier.fillMaxHeight())
                            }
                            controls()
                            Spacer(Modifier.height(4.dp))
                            bar()
                        }
                        LazyColumn(Modifier.weight(0.54f).fillMaxHeight().tvEnterTop(), state = list) { lists() }
                    }
                } else if (wide) {
                    Row(Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
                        // The cover does not scroll: a drag on it moves the player itself.
                        Column(
                            Modifier.weight(0.45f).fillMaxHeight().then(above).padding(below).draggable(
                                rememberDraggableState { down = (down + it).coerceAtLeast(0f) },
                                Orientation.Vertical,
                                onDragStopped = { settle(it) },
                            ),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            top()
                            Box(Modifier.weight(1f).padding(start = 40.dp, end = 40.dp, bottom = 32.dp), contentAlignment = Alignment.Center) {
                                cover(Modifier.fillMaxHeight())
                            }
                        }
                        LazyColumn(Modifier.weight(0.55f).then(above).nestedScroll(sheet), state = list, contentPadding = below) {
                            item(key = "player") {
                                Column(Modifier.height(page), horizontalAlignment = Alignment.CenterHorizontally) {
                                    Box(Modifier.weight(1f).widthIn(max = 560.dp).padding(horizontal = 32.dp), contentAlignment = Alignment.Center) {
                                        controls()
                                    }
                                    Box(Modifier.widthIn(max = 560.dp)) { bar() }
                                }
                            }
                            lists()
                        }
                    }
                } else {
                    LazyColumn(
                        Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).then(above).nestedScroll(sheet),
                        state = list,
                        contentPadding = below,
                    ) {
                        item(key = "player") {
                            Column(Modifier.height(page), horizontalAlignment = Alignment.CenterHorizontally) {
                                top()
                                Spacer(Modifier.weight(1f))
                                cover(Modifier.padding(horizontal = 32.dp).widthIn(max = 380.dp).fillMaxWidth())
                                Spacer(Modifier.weight(1f))
                                Box(Modifier.padding(horizontal = 24.dp)) { controls() }
                                Spacer(Modifier.height(12.dp))
                                bar()
                            }
                        }
                        lists()
                    }
                }
            }
        }
        SnackbarHost(undo, Modifier.align(Alignment.BottomCenter).windowInsetsPadding(WindowInsets.safeDrawing))
    }
    if (sleeps) SleepDialog(model) { sleeps = false }
    if (casts) CastDialog(model) { casts = false }
    if (more) {
        Sheet(onDismissRequest = { more = false }) {
            val track = item.kind == Kind.TRACK
            item.grandparentId?.let { id ->
                ListItem(
                    headlineContent = { Text(if (track) stringResource(R.string.go_to_artist) else item.grandparentTitle.orEmpty()) },
                    supportingContent = if (track) ({ Text(item.grandparentTitle.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) }) else null,
                    leadingContent = { Icon(Icons.Default.Person, null) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable {
                        more = false
                        goTo(id)
                    },
                )
            }
            item.guests.forEach { guest ->
                ListItem(
                    headlineContent = { Text(stringResource(R.string.go_to_artist)) },
                    supportingContent = { Text(guest.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingContent = { Icon(Icons.Default.Person, null) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable {
                        more = false
                        goTo(guest.id)
                    },
                )
            }
            item.parentId?.let { id ->
                ListItem(
                    headlineContent = { Text(if (track) stringResource(R.string.go_to_album) else item.parentTitle.orEmpty()) },
                    supportingContent = if (track) ({ Text(item.parentTitle.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis) }) else null,
                    leadingContent = { Icon(painterResource(R.drawable.ic_library), null) },
                    colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                    modifier = Modifier.clickable {
                        more = false
                        goTo(id)
                    },
                )
            }
            ListItem(
                headlineContent = { Text(stringResource(R.string.stop)) },
                leadingContent = { Icon(painterResource(R.drawable.ic_stop), null) },
                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                modifier = Modifier.clickable {
                    more = false
                    model.stop()
                },
            )
            Spacer(Modifier.height(16.dp))
        }
    }
}

/** How high the two tabs above the queue are. */
private val QUEUE_TABS = 49.dp

/** One of the two tabs above the queue: underlined when it is the one that shows. */
@Composable
private fun QueueTab(name: Int, on: Boolean, onClick: () -> Unit) {
    Box(Modifier.height(48.dp).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Text(
            stringResource(name).uppercase(),
            Modifier.padding(horizontal = 20.dp),
            style = MaterialTheme.typography.labelMedium,
            fontWeight = if (on) FontWeight.Bold else null,
            letterSpacing = 1.5.sp,
            color = Color.White.copy(alpha = if (on) 1f else 0.45f),
        )
        if (on) Box(Modifier.align(Alignment.BottomCenter).matchParentSize().padding(top = 46.dp).background(Color.White))
    }
}

/** A button that is on or off, like repeating and shuffling. */
@Composable
private fun Toggle(icon: Int, name: Int, on: Boolean, onClick: () -> Unit) {
    IconButton(onClick = onClick) {
        Icon(
            painterResource(icon),
            stringResource(name),
            tint = if (on) MaterialTheme.colorScheme.primaryContainer else Color.White.copy(alpha = 0.6f),
        )
    }
}

/** The bar at the bottom of the pages that shows what plays. */
@Composable
fun MiniPlayer(model: AppModel, playing: Playing, lowest: Boolean) {
    Surface(color = MaterialTheme.colorScheme.surfaceContainerHigh, modifier = Modifier.clickable { model.playerOpen = true }) {
        // Above the bar with the tabs that bar keeps clear of the system.
        Column(if (lowest) Modifier.navigationBarsPadding() else Modifier) {
            val duration = playing.item.durationMs?.toLong() ?: 0L
            if (duration > 0) {
                LinearProgressIndicator(
                    progress = { (playing.positionMs.toFloat() / duration).coerceIn(0f, 1f) },
                    Modifier.fillMaxWidth().height(2.dp),
                )
            }
            Row(Modifier.padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Cover(playing.item, Modifier.size(44.dp).clip(RoundedCornerShape(6.dp)))
                Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                    Text(playing.item.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                    // Where it plays, when that is not here, before who made it.
                    val receiver = model.elsewhere()
                    if (receiver != null) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(painterResource(R.drawable.ic_cast_connected), null, Modifier.size(14.dp), tint = MaterialTheme.colorScheme.primary)
                            Spacer(Modifier.width(6.dp))
                            Text(
                                stringResource(R.string.cast_playing_on, receiver),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                    } else {
                        playing.item.subtitle()?.let {
                            Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
                IconButton(onClick = { model.act { Core.bridge.playPause() } }) {
                    Icon(
                        painterResource(if (playing.paused) R.drawable.ic_play else R.drawable.ic_pause),
                        stringResource(if (playing.paused) R.string.play else R.string.pause),
                    )
                }
                IconButton(onClick = { model.act { Core.bridge.next() } }, enabled = model.player?.hasNext == true) {
                    Icon(painterResource(R.drawable.ic_skip_next), stringResource(R.string.next))
                }
            }
        }
    }
}

/** Asks where to start something that was partly watched. */
@Composable
fun ResumeDialog(model: AppModel) {
    val item = model.asksResume ?: return
    AlertDialog(
        onDismissRequest = { model.answerResume(null) },
        title = { Text(item.title) },
        text = { Text(stringResource(R.string.resume_title)) },
        confirmButton = {
            TextButton(onClick = { model.answerResume(Start.Resume) }) {
                Text(stringResource(R.string.resume_from, clock(item.viewOffsetMs.toLong())))
            }
        },
        dismissButton = {
            TextButton(onClick = { model.answerResume(Start.Beginning) }) {
                Text(stringResource(R.string.from_beginning))
            }
        },
    )
}
