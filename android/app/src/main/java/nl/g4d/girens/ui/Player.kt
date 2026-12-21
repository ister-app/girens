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
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterHorizontally),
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
                        IconButton(onClick = { streams = true }) {
                            Icon(painterResource(R.drawable.ic_subtitles), stringResource(R.string.subtitles))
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
}

@Composable
private fun SoundPlayer(model: AppModel, playing: Playing) {
    Surface(Modifier.fillMaxSize()) {
        Column(
            Modifier.safeDrawingPadding().padding(horizontal = 24.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                IconButton(onClick = { model.playerOpen = false }) {
                    Icon(Icons.Default.KeyboardArrowDown, stringResource(R.string.close))
                }
                IconButton(onClick = model::stop) { Icon(Icons.Default.Close, stringResource(R.string.stop)) }
            }
            Spacer(Modifier.weight(1f))
            Cover(
                playing.item,
                Modifier.widthIn(max = 360.dp).fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(16.dp)),
            )
            Spacer(Modifier.height(28.dp))
            Text(playing.item.title, style = MaterialTheme.typography.titleLarge, maxLines = 2, textAlign = TextAlign.Center, overflow = TextOverflow.Ellipsis)
            Text(
                listOfNotNull(playing.item.grandparentTitle, playing.item.parentTitle).joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(16.dp))
            Timeline(model, playing)
            Spacer(Modifier.height(8.dp))
            Transport(model, playing, video = false)
            Spacer(Modifier.weight(1f))
        }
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

@Composable
private fun StreamChoice(title: String, selected: Boolean, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick), verticalAlignment = Alignment.CenterVertically) {
        RadioButton(selected, onClick = onClick)
        Text(title, Modifier.padding(end = 8.dp))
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
                        StreamChoice(stream.title, stream.selected) { model.act { Core.bridge.setAudioStream(stream.id) } }
                    }
                    Spacer(Modifier.height(12.dp))
                }
                Text(stringResource(R.string.subtitles), style = MaterialTheme.typography.titleSmall)
                StreamChoice(stringResource(R.string.none), subtitles.none { it.selected }) {
                    model.act { Core.bridge.setSubtitleStream(null) }
                }
                for (stream in subtitles) {
                    StreamChoice(stream.title, stream.selected) { model.act { Core.bridge.setSubtitleStream(stream.id) } }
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
