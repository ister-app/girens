package nl.g4d.girens.ui

import android.app.Activity
import android.content.pm.ActivityInfo
import android.content.Context
import android.media.AudioManager
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.focusable
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.PlaybackPrefs
import nl.g4d.girens.R
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Skippable
import nl.g4d.girens.core.Stream
import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sign

/** What a gesture on the picture is doing, to show while it lasts. */
private sealed interface Feedback {
    data class Words(val text: String) : Feedback
    data class Level(val icon: Int, val level: Float) : Feedback
}

/** How long the controls stay without a touch while it plays. */
private const val HIDE_AFTER = 3000L
private const val HIDE_AFTER_TV = 6000L

/** How far a double tap on a side of the picture goes, in seconds. */
private const val DOUBLE_TAP = 10

/** The furthest a drag over the whole width goes, in seconds. */
private const val FURTHEST = 600f

/**
 * How far a drag of `dx` over a picture `width` wide goes, in seconds:
 * a little for a short drag, to place it exactly, and much for a long one.
 */
private fun dragSeconds(dx: Float, width: Float): Float {
    if (width <= 0f || dx == 0f) return 0f
    return dx.sign * FURTHEST * (abs(dx) / width).coerceIn(0f, 1f).pow(1.8f)
}

/**
 * The video over the whole screen. A tap shows or hides the controls; a
 * double tap on a side goes ten seconds back or on; a drag sideways goes
 * through the video and a drag up or down changes the light of the screen
 * (on the left) or the volume (on the right).
 */
@Composable
fun VideoPlayer(model: AppModel, playing: Playing) {
    var controls by remember { mutableStateOf(true) }
    var tracks by remember { mutableStateOf(false) }
    var sleeps by remember { mutableStateOf(false) }
    var seeking by remember { mutableStateOf(false) }
    var fill by rememberSaveable { mutableStateOf(false) }
    var feedback by remember { mutableStateOf<Feedback?>(null) }
    // Counts the touches of the controls: each postpones their leaving.
    var touched by remember { mutableStateOf(0) }

    val tv = LocalTv.current
    // In a small window above other apps there is the picture and nothing
    // else: Android puts its own buttons over it.
    val small = model.small
    val mayHide = !playing.paused && !playing.loading && !tracks && !sleeps && !seeking
    LaunchedEffect(controls, mayHide, touched) {
        if (controls && mayHide) {
            // A remote takes longer to get somewhere than a finger.
            delay(if (tv) HIDE_AFTER_TV else HIDE_AFTER)
            controls = false
        }
    }
    // The remote of a television is on the picture while the controls are
    // away, and on the button to pause with when they come.
    val picture = remember { FocusRequester() }
    val pause = remember { FocusRequester() }
    val skip = remember { FocusRequester() }
    val skippable = playing.skippable != null
    // Back puts the controls away first, and then ends the film: there is
    // no small player to go on in behind a page on a television.
    val back = { if (controls && mayHide) controls = false else model.stop() }
    if (tv) {
        LaunchedEffect(controls, playing.loading, skippable) {
            val to = when {
                controls && !playing.loading -> pause
                skippable && !controls -> skip
                else -> picture
            }
            // What takes it may not be on screen yet.
            repeat(10) {
                if (to.requestFocus()) return@LaunchedEffect
                delay(50)
            }
            picture.requestFocus()
        }
        BackHandler(onBack = back)
    }
    LaunchedEffect(playing.paused) { if (playing.paused) controls = true }
    // Also when a drag ends: what it showed last is still there then.
    LaunchedEffect(feedback, seeking) {
        if (feedback != null && !seeking) {
            delay(600)
            feedback = null
        }
    }
    LaunchedEffect(fill, playing.item.id) { model.act { Core.bridge.setVideoFill(fill) } }
    Immersive(hidden = !controls)

    val context = LocalContext.current
    val aspect = videoAspect(playing)
    // A video lies on its side, either way up, unless the user has it
    // turn with the device.
    val rotates = tv || PlaybackPrefs.videoRotates
    DisposableEffect(rotates) {
        val activity = context as? Activity
        if (!rotates) activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        onDispose { if (!rotates) activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
    // The light of the screen goes back to what the system chose.
    DisposableEffect(Unit) {
        onDispose {
            (context as? Activity)?.window?.let { window ->
                window.attributes = window.attributes.apply { screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE }
            }
        }
    }
    val position by rememberUpdatedState(playing.positionMs)
    val duration by rememberUpdatedState(playing.item.durationMs?.toLong() ?: 0L)
    val guard = with(LocalDensity.current) { 24.dp.toPx() }

    val keys = if (!tv) Modifier else Modifier
        .focusRequester(picture)
        .focusable()
        .onPreviewKeyEvent { event ->
            // Before Android 16 the button to go back comes here as a key,
            // and would only take the remote off the controls.
            if (event.key == Key.Back) {
                if (event.type == KeyEventType.KeyUp) back()
                return@onPreviewKeyEvent true
            }
            if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            touched++
            // The longer a button is held, the further each step goes.
            val held = event.nativeKeyEvent.repeatCount
            val step = when {
                held < 5 -> 10
                held < 15 -> 30
                else -> 60
            }
            val go = { seconds: Int ->
                model.act { Core.bridge.seekBy(seconds) }
                feedback = Feedback.Words(if (seconds < 0) "−${-seconds} s" else "+$seconds s")
            }
            val key = event.key
            when {
                key == Key.MediaFastForward -> go(step.coerceAtLeast(30))
                key == Key.MediaRewind -> go(-step.coerceAtLeast(30))
                // With the controls there the buttons of the remote are for those.
                controls -> return@onPreviewKeyEvent false
                key == Key.DirectionRight -> go(step)
                key == Key.DirectionLeft -> go(-step)
                key == Key.DirectionUp || key == Key.DirectionDown -> controls = true
                key == Key.DirectionCenter || key == Key.Enter || key == Key.NumPadEnter -> if (skippable) {
                    model.act { Core.bridge.skipPart() }
                } else {
                    controls = true
                    model.act { Core.bridge.playPause() }
                }
                else -> return@onPreviewKeyEvent false
            }
            true
        }
    Box(Modifier.fillMaxSize().background(Color.Black).tvTrap().then(keys)) {
        VideoSurface(Modifier.fillMaxSize())
        // The picture of the item stays until the video has one of its own.
        if (playing.loading) {
            if (tv) TvLoading(playing.item) else Cover(playing.item, Modifier.fillMaxSize(), art = playing.item.kind == Kind.MOVIE)
        }
        SubtitleOverlay(model.subtitles)
        PlayerSubtitles(Modifier.fillMaxSize())
        if (!small) Box(
            Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    detectTapGestures(
                        onTap = { controls = !controls },
                        onDoubleTap = { at ->
                            val back = at.x < size.width / 2
                            model.act { Core.bridge.seekBy(if (back) -DOUBLE_TAP else DOUBLE_TAP) }
                            feedback = Feedback.Words(if (back) "−$DOUBLE_TAP s" else "+$DOUBLE_TAP s")
                        },
                    )
                }
                .pointerInput(Unit) {
                    var from = 0L
                    var moved = 0f
                    var target = 0L
                    var allowed = false
                    detectHorizontalDragGestures(
                        onDragStart = { at ->
                            // Not from the edges: those are for the gestures of the system.
                            allowed = at.x >= guard && at.x <= size.width - guard && duration > 0
                            from = position
                            target = from
                            moved = 0f
                            seeking = allowed
                        },
                        onDragEnd = {
                            if (allowed) model.act { Core.bridge.seekTo(target.toULong()) }
                            seeking = false
                        },
                        onDragCancel = {
                            seeking = false
                            feedback = null
                        },
                    ) { _, dx ->
                        if (!allowed) return@detectHorizontalDragGestures
                        moved += dx
                        val seconds = dragSeconds(moved, size.width - 2 * guard)
                        target = (from + (seconds * 1000).toLong()).coerceIn(0L, duration)
                        val by = (target - from) / 1000
                        feedback = Feedback.Words("${if (by < 0) "−" else "+"}${abs(by)} s (${clock(target)})")
                    }
                }
                .pointerInput(Unit) {
                    var level = 0f
                    var light = false
                    var allowed = false
                    val sound = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
                    val loudest = sound.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
                    val window = (context as? Activity)?.window
                    detectVerticalDragGestures(
                        onDragStart = { at ->
                            allowed = at.x >= guard && at.x <= size.width - guard
                            light = at.x < size.width / 2
                            level = if (light) {
                                window?.attributes?.screenBrightness?.takeIf { it >= 0f } ?: 0.5f
                            } else {
                                sound.getStreamVolume(AudioManager.STREAM_MUSIC).toFloat() / loudest
                            }
                        },
                    ) { _, dy ->
                        if (!allowed) return@detectVerticalDragGestures
                        level = (level - dy / size.height).coerceIn(0f, 1f)
                        if (light) {
                            window?.let { it.attributes = it.attributes.apply { screenBrightness = level.coerceAtLeast(0.01f) } }
                            feedback = Feedback.Level(R.drawable.ic_brightness, level)
                        } else {
                            sound.setStreamVolume(AudioManager.STREAM_MUSIC, (level * loudest).roundToInt(), 0)
                            feedback = Feedback.Level(R.drawable.ic_volume, level)
                        }
                    }
                },
        )
        if (playing.loading) CircularProgressIndicator(Modifier.align(Alignment.Center), color = MaterialTheme.colorScheme.primaryContainer)

        AnimatedVisibility(controls && !small, enter = fadeIn(tween(300)), exit = fadeOut(tween(300))) {
            CompositionLocalProvider(LocalContentColor provides Color.White) {
                Box(Modifier.fillMaxSize()) {
                    Scrim(top = true, Modifier.align(Alignment.TopCenter))
                    Scrim(top = false, Modifier.align(Alignment.BottomCenter))
                    Box(Modifier.fillMaxSize().safeDrawingPadding()) {
                        Row(Modifier.align(Alignment.TopStart).fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
                            IconButton(onClick = { model.playerOpen = false }) {
                                Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.collapse))
                            }
                            Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                                val episode = playing.item.kind == Kind.EPISODE
                                Text(
                                    if (episode) playing.item.grandparentTitle ?: playing.item.title else playing.item.title,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    style = MaterialTheme.typography.titleMedium,
                                )
                                val under = if (episode) {
                                    listOfNotNull(playing.item.seasonEpisode, playing.item.title).joinToString(" · ")
                                } else {
                                    playing.item.subtitle()
                                }
                                if (!under.isNullOrEmpty()) {
                                    Text(under, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
                                }
                            }
                            if (model.player?.following == true) {
                                Text(
                                    stringResource(R.string.following_now),
                                    Modifier
                                        .background(Color.White.copy(alpha = 0.2f), RoundedCornerShape(50))
                                        .padding(horizontal = 10.dp, vertical = 4.dp),
                                    style = MaterialTheme.typography.labelMedium,
                                )
                            }
                            val activity = context as? Activity
                            if (activity != null && SmallWindow.can(activity, tv)) {
                                IconButton(onClick = { SmallWindow.enter(activity, aspect) }) {
                                    Icon(painterResource(R.drawable.ic_small_window), stringResource(R.string.to_small_window))
                                }
                            }
                            IconButton(onClick = model::stop) { Icon(painterResource(R.drawable.ic_stop), stringResource(R.string.stop)) }
                        }
                        // Not in the way of the cover while there is nothing to pause yet.
                        if (!playing.loading) {
                            Row(
                                Modifier.align(Alignment.Center),
                                horizontalArrangement = Arrangement.spacedBy(24.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                val state = model.player
                                IconButton(
                                    onClick = { touched++; model.act { Core.bridge.previous() } },
                                    Modifier.size(52.dp),
                                ) { Icon(painterResource(R.drawable.ic_skip_previous), stringResource(R.string.previous), Modifier.size(36.dp)) }
                                IconButton(
                                    onClick = { touched++; model.act { Core.bridge.playPause() } },
                                    Modifier.size(76.dp).focusRequester(pause),
                                ) {
                                    Icon(
                                        painterResource(if (playing.paused) R.drawable.ic_play else R.drawable.ic_pause),
                                        stringResource(if (playing.paused) R.string.play else R.string.pause),
                                        Modifier.size(56.dp),
                                    )
                                }
                                IconButton(
                                    onClick = { touched++; model.act { Core.bridge.next() } },
                                    Modifier.size(52.dp),
                                    enabled = state?.hasNext == true,
                                ) {
                                    Icon(
                                        painterResource(R.drawable.ic_skip_next),
                                        stringResource(R.string.next),
                                        Modifier.size(36.dp),
                                        tint = if (state?.hasNext == true) Color.White else Color.White.copy(alpha = 0.35f),
                                    )
                                }
                            }
                        }
                        Column(Modifier.align(Alignment.BottomCenter).padding(horizontal = 12.dp).padding(bottom = 4.dp)) {
                            val shown = SeekBar(model, playing) { seeking = it }
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    "${clock(shown)} / ${clock(playing.item.durationMs?.toLong() ?: 0L)}",
                                    Modifier.padding(start = 8.dp),
                                    style = MaterialTheme.typography.labelMedium,
                                )
                                Spacer(Modifier.weight(1f))
                                if (model.speed != 1.0) {
                                    Text(speedName(model.speed), Modifier.padding(end = 8.dp), style = MaterialTheme.typography.labelMedium)
                                }
                                IconButton(onClick = { sleeps = true }) {
                                    Icon(
                                        painterResource(R.drawable.ic_sleep),
                                        stringResource(R.string.sleep_timer),
                                        tint = if (model.sleeps) MaterialTheme.colorScheme.primaryContainer else Color.White,
                                    )
                                }
                                IconButton(onClick = { touched++; fill = !fill }) {
                                    Icon(
                                        painterResource(if (fill) R.drawable.ic_fill else R.drawable.ic_fit),
                                        stringResource(if (fill) R.string.fit_screen else R.string.fill_screen),
                                    )
                                }
                                IconButton(onClick = { tracks = true }) {
                                    Icon(painterResource(R.drawable.ic_subtitles), stringResource(R.string.sound_and_subtitles))
                                }
                            }
                        }
                    }
                }
            }
        }

        if (!small) playing.skippable?.let { part ->
            val onward = part == Skippable.CREDITS && model.player?.hasNext == true
            FilledTonalButton(
                onClick = { model.act { Core.bridge.skipPart() } },
                Modifier
                    .align(Alignment.BottomEnd)
                    .safeDrawingPadding()
                    .padding(end = 24.dp, bottom = if (controls) 110.dp else 32.dp)
                    .focusRequester(skip),
            ) {
                Icon(painterResource(if (onward) R.drawable.ic_skip_next else R.drawable.ic_forward), null, Modifier.size(18.dp))
                Spacer(Modifier.width(8.dp))
                Text(
                    stringResource(
                        when {
                            onward -> R.string.next_episode
                            part == Skippable.INTRO -> R.string.skip_intro
                            else -> R.string.skip_credits
                        },
                    ),
                )
            }
        }

        if (!small) feedback?.let { shown ->
            Row(
                Modifier
                    .align(Alignment.TopCenter)
                    .safeDrawingPadding()
                    .padding(top = 72.dp)
                    .background(Color.Black.copy(alpha = 0.6f), RoundedCornerShape(50))
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                when (shown) {
                    is Feedback.Words -> Text(shown.text, color = Color.White, style = MaterialTheme.typography.titleMedium)
                    is Feedback.Level -> {
                        Icon(painterResource(shown.icon), null, tint = Color.White)
                        Spacer(Modifier.width(12.dp))
                        LinearProgressIndicator(
                            progress = { shown.level },
                            Modifier.width(140.dp),
                            color = MaterialTheme.colorScheme.primaryContainer,
                            trackColor = Color.White.copy(alpha = 0.3f),
                        )
                    }
                }
            }
        }
    }
    if (tracks && !small) TracksSheet(model) { tracks = false }
    if (sleeps && !small) SleepDialog(model) { sleeps = false }
}

/** Darkens the edge of the picture the controls are on, so that they can be read. */
@Composable
private fun Scrim(top: Boolean, modifier: Modifier) {
    val dark = Color.Black.copy(alpha = 0.65f)
    Box(
        modifier
            .fillMaxWidth()
            .height(if (top) 120.dp else 160.dp)
            .background(Brush.verticalGradient(if (top) listOf(dark, Color.Transparent) else listOf(Color.Transparent, dark))),
    )
}

/**
 * The bar to go through the video with. The video goes to where the finger
 * lets go, not to every place it passes. Gives the position it shows.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SeekBar(model: AppModel, playing: Playing, onDragging: (Boolean) -> Unit): Long {
    val duration = (playing.item.durationMs?.toLong() ?: 0L).coerceAtLeast(1L)
    // Where the finger left the bar, until the player tells where it is.
    var left by remember { mutableStateOf<Float?>(null) }
    LaunchedEffect(playing.positionMs) { left = null }
    val position = left ?: playing.positionMs.toFloat().coerceIn(0f, duration.toFloat())
    val state = remember(duration) { SliderState(value = position, trackRange = 0f..duration.toFloat()) }
    if (!state.isDragging) state.value = position
    LaunchedEffect(state.isDragging) { onDragging(state.isDragging) }
    val colors = SliderDefaults.colors(
        thumbColor = MaterialTheme.colorScheme.primaryContainer,
        activeTrackColor = MaterialTheme.colorScheme.primaryContainer,
        inactiveTrackColor = Color.White.copy(alpha = 0.3f),
    )
    Slider(
        state,
        onValueChange = {
            state.value = it
            left = it
        },
        onValueChangeFinished = {
            val target = state.value
            model.act { Core.bridge.seekTo(target.toLong().toULong()) }
        },
        modifier = Modifier.height(32.dp),
        colors = colors,
        track = { SliderDefaults.Track(it, Modifier.height(4.dp), colors = colors, drawStopIndicator = null, thumbTrackGapSize = 0.dp) },
        thumb = { Box(Modifier.size(14.dp).background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(50))) },
    )
    return state.value.toLong()
}

@Composable
private fun SheetHeading(icon: Int?, title: String) {
    Row(Modifier.padding(start = 24.dp, end = 24.dp, top = 16.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) {
            Icon(painterResource(icon), null, Modifier.size(18.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Spacer(Modifier.width(10.dp))
        }
        Text(title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/**
 * What can be chosen of what plays: the version of the video, the sound,
 * the subtitles, the pace and the chapter.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TracksSheet(model: AppModel, onClose: () -> Unit) {
    val state = model.player
    val audio: List<Stream> = state?.audioStreams.orEmpty()
    val subtitles: List<Stream> = state?.subtitleStreams.orEmpty()
    val versions = state?.versions.orEmpty()
    Sheet(onDismissRequest = onClose) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 16.dp)) {
            if (versions.size > 1) {
                SheetHeading(null, stringResource(R.string.video_version))
                Row(
                    Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 24.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    // The one that plays is the first.
                    versions.forEachIndexed { index, version ->
                        val name = listOfNotNull(
                            version.resolution?.let { if (it.all(Char::isDigit)) "${it}p" else it.uppercase() },
                            version.container?.uppercase(),
                        ).joinToString(" · ").ifEmpty { version.id }
                        FilterChip(
                            selected = index == 0,
                            onClick = {
                                if (index != 0) {
                                    onClose()
                                    model.act { Core.bridge.setVersion(version.id) }
                                }
                            },
                            label = { Text(name) },
                        )
                    }
                }
            }
            if (audio.size > 1) {
                SheetHeading(R.drawable.ic_volume, stringResource(R.string.audio))
                Column(Modifier.padding(horizontal = 12.dp)) {
                    for (stream in audio) {
                        Choice(stream.title, stream.selected) { model.act { Core.bridge.setAudioStream(stream.id) } }
                    }
                }
            }
            SheetHeading(R.drawable.ic_subtitles, stringResource(R.string.subtitles))
            Column(Modifier.padding(horizontal = 12.dp)) {
                Choice(stringResource(R.string.none), subtitles.none { it.selected }) {
                    model.act { Core.bridge.setSubtitleStream(null) }
                }
                for (stream in subtitles) {
                    Choice(stream.title, stream.selected) { model.act { Core.bridge.setSubtitleStream(stream.id) } }
                }
            }
            SheetHeading(null, stringResource(R.string.speed))
            Row(
                Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 24.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                for (speed in SPEEDS) {
                    FilterChip(
                        selected = model.speed == speed,
                        onClick = { model.act { Core.bridge.setSpeed(speed) } },
                        label = { Text(if (speed == 1.0) stringResource(R.string.normal_speed) else speedName(speed)) },
                    )
                }
            }
            val chapters = state?.chapters.orEmpty()
            if (chapters.size > 1) {
                SheetHeading(null, stringResource(R.string.chapters))
                Column(Modifier.padding(horizontal = 12.dp)) {
                    val at = model.playing?.positionMs ?: 0L
                    chapters.forEachIndexed { index, chapter ->
                        val now = at >= chapter.startMs.toLong() && at < chapter.endMs.toLong()
                        Choice("${clock(chapter.startMs.toLong())}  ${chapter.title ?: "${index + 1}"}", now) {
                            model.act { Core.bridge.seekTo(chapter.startMs) }
                        }
                    }
                }
            }
        }
    }
}
