package nl.g4d.girens.ui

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
import nl.g4d.girens.core.Kind
import androidx.compose.material3.SliderDefaults
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Android
import nl.g4d.girens.core.Skippable
import nl.g4d.girens.core.Start
import nl.g4d.girens.core.Stream

/** Where mpv draws the video. */
@Composable
private fun VideoSurface(modifier: Modifier = Modifier) {
    AndroidView(
        factory = { context ->
            SurfaceView(context).apply {
                holder.addCallback(object : SurfaceHolder.Callback {
                    override fun surfaceCreated(holder: SurfaceHolder) {
                        Android.setSurface(holder.surface)
                    }

                    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
                        Android.setSurfaceSize(width, height)
                    }

                    override fun surfaceDestroyed(holder: SurfaceHolder) {
                        Android.setSurface(null)
                    }
                })
            }
        },
        modifier = modifier,
    )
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
    if (video) VideoPlayer(model, playing) else SoundPlayer(model, playing)
}

@Composable
private fun VideoPlayer(model: AppModel, playing: Playing) {
    var controls by remember { mutableStateOf(true) }
    var streams by remember { mutableStateOf(false) }
    var sleeps by remember { mutableStateOf(false) }
    // The controls leave by themselves while it plays.
    LaunchedEffect(controls, playing.paused, playing.loading, streams) {
        if (controls && !playing.paused && !playing.loading && !streams) {
            delay(4000)
            controls = false
        }
    }
    Immersive(hidden = !controls)
    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black)
            .clickable(remember { MutableInteractionSource() }, indication = null) { controls = !controls },
    ) {
        VideoSurface(Modifier.fillMaxSize())
        // The picture of the item stays until the video has one of its own.
        if (playing.loading) Cover(playing.item, Modifier.fillMaxSize(), art = playing.item.kind == Kind.MOVIE)
        SubtitleOverlay(model.subtitles)
        if (playing.loading && !controls) {
            CircularProgressIndicator(Modifier.align(Alignment.Center), color = Color.White)
        }
        playing.skippable?.let { part ->
            FilledTonalButton(
                onClick = { model.act { Core.bridge.skipPart() } },
                Modifier.align(Alignment.BottomEnd).safeDrawingPadding().padding(end = 24.dp, bottom = if (controls) 120.dp else 24.dp),
            ) {
                Text(stringResource(if (part == Skippable.INTRO) R.string.skip_intro else R.string.skip_credits))
            }
        }
        AnimatedVisibility(controls, enter = fadeIn(), exit = fadeOut()) {
            CompositionLocalProvider(LocalContentColor provides Color.White) {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)).safeDrawingPadding()) {
                    Row(Modifier.align(Alignment.TopStart).fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = model::stop) { Icon(Icons.Default.Close, stringResource(R.string.stop)) }
                        Column(Modifier.weight(1f).padding(horizontal = 4.dp)) {
                            Text(playing.item.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                            playing.item.subtitle()?.let {
                                Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall)
                            }
                        }
                        IconButton(onClick = { sleeps = true }) {
                            Icon(
                                painterResource(R.drawable.ic_sleep),
                                stringResource(R.string.sleep_timer),
                                tint = if (model.sleepAt != null) MaterialTheme.colorScheme.primaryContainer else Color.White,
                            )
                        }
                        IconButton(onClick = { streams = true }) {
                            Icon(painterResource(R.drawable.ic_subtitles), stringResource(R.string.options))
                        }
                    }
                    Box(Modifier.align(Alignment.Center)) { Transport(model, playing, video = true) }
                    Box(Modifier.align(Alignment.BottomCenter).padding(horizontal = 20.dp, vertical = 12.dp)) {
                        Timeline(model, playing)
                    }
                }
            }
        }
    }
    if (streams) StreamsDialog(model) { streams = false }
    if (sleeps) SleepDialog(model) { sleeps = false }
}

/**
 * The player of what only sounds: its cover before a blur of itself, what
 * it is, the stars to rate it with and the buttons, with the queue and the
 * sleep timer a press away.
 */
@Composable
private fun SoundPlayer(model: AppModel, playing: Playing) {
    var queue by remember { mutableStateOf(false) }
    var sleeps by remember { mutableStateOf(false) }
    val item = playing.item
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        val blurred = if (Build.VERSION.SDK_INT >= 31) Modifier.blur(60.dp) else Modifier
        Cover(item, Modifier.fillMaxSize().then(blurred))
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f)))
        CompositionLocalProvider(LocalContentColor provides Color.White) {
            BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
                // Beside each other where the screen is wider than high.
                val wide = maxWidth > maxHeight
                val top: @Composable () -> Unit = {
                    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        IconButton(onClick = { model.playerOpen = false }) {
                            Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.close))
                        }
                        Spacer(Modifier.weight(1f))
                        IconButton(onClick = { sleeps = true }) {
                            Icon(
                                painterResource(R.drawable.ic_sleep),
                                stringResource(R.string.sleep_timer),
                                tint = if (model.sleepAt != null) MaterialTheme.colorScheme.primaryContainer else Color.White,
                            )
                        }
                        IconButton(onClick = { queue = true }) {
                            Icon(painterResource(R.drawable.ic_queue), stringResource(R.string.queue))
                        }
                        IconButton(onClick = model::stop) { Icon(Icons.Default.Close, stringResource(R.string.stop)) }
                    }
                }
                val cover: @Composable (Modifier) -> Unit = { modifier ->
                    Cover(item, modifier.aspectRatio(1f).clip(RoundedCornerShape(20.dp)))
                }
                val controls: @Composable () -> Unit = {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            item.grandparentTitle.orEmpty(),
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
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Toggle(R.drawable.ic_repeat, R.string.repeat, model.repeat) {
                                model.act { Core.bridge.setRepeat(!model.repeat) }
                            }
                            Transport(model, playing, video = false)
                            Toggle(R.drawable.ic_shuffle, R.string.shuffle, model.player?.shuffled == true) {
                                model.act { Core.bridge.setShuffle(model.player?.shuffled != true) }
                            }
                        }
                    }
                }
                if (wide) {
                    Column {
                        top()
                        Row(Modifier.fillMaxSize().padding(horizontal = 32.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            cover(Modifier.fillMaxHeight())
                            Spacer(Modifier.width(40.dp))
                            Box(Modifier.weight(1f)) { controls() }
                        }
                    }
                } else {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        top()
                        Spacer(Modifier.weight(1f))
                        cover(Modifier.padding(horizontal = 32.dp).widthIn(max = 380.dp).fillMaxWidth())
                        Spacer(Modifier.weight(1f))
                        Box(Modifier.padding(horizontal = 24.dp)) { controls() }
                        Spacer(Modifier.height(24.dp))
                    }
                }
            }
        }
    }
    if (queue) QueueSheet(model) { queue = false }
    if (sleeps) SleepDialog(model) { sleeps = false }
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
                    playing.item.subtitle()?.let {
                        Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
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

/** The audio and subtitle streams of what plays, to choose from. */
@Composable
private fun StreamsDialog(model: AppModel, onClose: () -> Unit) {
    val state = model.player
    val audio: List<Stream> = state?.audioStreams.orEmpty()
    val subtitles: List<Stream> = state?.subtitleStreams.orEmpty()
    AlertDialog(
        onDismissRequest = onClose,
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.close)) } },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (audio.size > 1) {
                    Text(stringResource(R.string.audio), style = MaterialTheme.typography.titleSmall)
                    for (stream in audio) {
                        Choice(stream.title, stream.selected) { model.act { Core.bridge.setAudioStream(stream.id) } }
                    }
                    Spacer(Modifier.height(12.dp))
                }
                Text(stringResource(R.string.subtitles), style = MaterialTheme.typography.titleSmall)
                Choice(stringResource(R.string.none), subtitles.none { it.selected }) {
                    model.act { Core.bridge.setSubtitleStream(null) }
                }
                for (stream in subtitles) {
                    Choice(stream.title, stream.selected) { model.act { Core.bridge.setSubtitleStream(stream.id) } }
                }
                Spacer(Modifier.height(12.dp))
                Text(stringResource(R.string.speed), style = MaterialTheme.typography.titleSmall)
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (speed in SPEEDS) {
                        FilterChip(
                            selected = model.speed == speed,
                            onClick = { model.act { Core.bridge.setSpeed(speed) } },
                            label = { Text(if (speed == 1.0) stringResource(R.string.normal_speed) else speedName(speed)) },
                        )
                    }
                }
                if (state?.chapters.orEmpty().size > 1) {
                    Spacer(Modifier.height(12.dp))
                    Text(stringResource(R.string.chapters), style = MaterialTheme.typography.titleSmall)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(onClick = { model.act { Core.bridge.seekChapter(-1) } }) {
                            Text(stringResource(R.string.previous_chapter))
                        }
                        TextButton(onClick = { model.act { Core.bridge.seekChapter(1) } }) {
                            Text(stringResource(R.string.next_chapter))
                        }
                    }
                }
            }
        },
    )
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
