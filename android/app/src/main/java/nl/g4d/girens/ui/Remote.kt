package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import nl.g4d.girens.SleepPrefs
import nl.g4d.girens.core.SharePerson
import nl.g4d.girens.core.SessionQueue
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.ControlScope
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.AccountKind
import androidx.compose.runtime.produceState
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.material3.Checkbox
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import nl.g4d.girens.R
import nl.g4d.girens.core.RemoteControl
import nl.g4d.girens.core.RemoteDevice
import nl.g4d.girens.core.RemoteReceiver
import nl.g4d.girens.CastFinder
import androidx.compose.foundation.layout.statusBarsPadding
import kotlinx.coroutines.delay
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.CircularProgressIndicator
import kotlinx.coroutines.launch
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import nl.g4d.girens.core.RemoteSession

/** Who plays what where, in a line. */
private fun RemoteSession.about() = listOfNotNull(userName, deviceName).joinToString(" · ")

/** What a session plays, with its cover: the entry of the queue of its player that plays. */
@Composable
private fun playingOf(session: RemoteSession): Item? {
    val item by produceState<Item?>(null, session.id, session.title) {
        value = try {
            val queue = Core.bridge.sessionQueue(session.id)
            queue.playing?.let { queue.items.getOrNull(it.toInt()) }
        } catch (err: BridgeException) {
            null
        }
    }
    return item
}

/** The cover of what a session plays, or a note where its player tells none. */
@Composable
private fun SessionCover(item: Item?, modifier: Modifier) {
    if (item != null) {
        Cover(item, modifier)
    } else {
        Box(modifier.background(MaterialTheme.colorScheme.surfaceContainerHighest), contentAlignment = Alignment.Center) {
            Icon(painterResource(R.drawable.ic_play), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** A small round mark with a word behind it: green for what is on, grey for what is not. */
@Composable
private fun Status(on: Boolean, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size(8.dp).clip(CircleShape).background(if (on) Color(0xFF3FA34D) else MaterialTheme.colorScheme.outlineVariant),
        )
        Spacer(Modifier.width(6.dp))
        Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

private const val LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"

/**
 * Has the Chromecasts on the network looked for while it is shown. From
 * Android 17 on that takes the user's leave to use the local network;
 * without it Android puts its own list over the application at every look.
 */
@Composable
private fun LookForReceivers() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var allowed by remember {
        mutableStateOf(Build.VERSION.SDK_INT < 37 || context.checkSelfPermission(LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(LOCAL_NETWORK) }
    DisposableEffect(allowed) {
        val finder = if (allowed) CastFinder(context, scope) else null
        finder?.start()
        onDispose { finder?.stop() }
    }
}

/**
 * The cast button, the same wherever it stands: an outline while this
 * device plays, filled in the colour that stands out while a Chromecast
 * does. It opens the list to choose from, or what is connected.
 */
@Composable
fun CastButton(model: AppModel, light: Boolean = false) {
    var open by remember { mutableStateOf(false) }
    val on = model.receiver() != null
    IconButton(onClick = { open = true }) {
        Icon(
            painterResource(if (on) R.drawable.ic_cast_connected else R.drawable.ic_cast),
            stringResource(R.string.cast_to),
            tint = when {
                on && light -> MaterialTheme.colorScheme.primaryContainer
                on -> MaterialTheme.colorScheme.primary
                else -> LocalContentColor.current
            },
        )
    }
    if (open) CastDialog(model) { open = false }
}

/**
 * How loud the Chromecast is, shown for a moment at the top of the screen
 * when the buttons on the side of the device changed it.
 */
@Composable
fun CastVolume(model: AppModel) {
    val presses = model.castVolumeShown
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(presses) {
        if (presses == 0) return@LaunchedEffect
        shown = true
        delay(1500)
        shown = false
    }
    if (!shown) return
    Box(Modifier.fillMaxSize().statusBarsPadding().padding(top = 12.dp), contentAlignment = Alignment.TopCenter) {
        Row(
            Modifier
                .widthIn(max = 320.dp)
                .padding(horizontal = 24.dp)
                .clip(RoundedCornerShape(50))
                .background(MaterialTheme.colorScheme.inverseSurface)
                .padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(R.drawable.ic_cast_connected), null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.inverseOnSurface)
            Spacer(Modifier.width(12.dp))
            LinearProgressIndicator(
                progress = { (model.castVolume ?: 0) / 100f },
                Modifier.weight(1f).height(4.dp),
                color = MaterialTheme.colorScheme.inversePrimary,
            )
        }
    }
}

/** The Chromecast that plays in place of this device now, if one does. */
fun AppModel.receiver(): RemoteReceiver? = remote?.receivers?.firstOrNull { it.chosen }

/**
 * The Chromecasts on the network, each with the button that connects to it
 * or lets go of it. Connecting takes a moment: the button tells so.
 */
@Composable
private fun ReceiverList(model: AppModel, receivers: List<RemoteReceiver>) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf<String?>(null) }
    for ((index, receiver) in receivers.withIndex()) {
        if (index > 0) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        ReceiverLine(receiver, busy = busy == receiver.id, enabled = busy == null) {
            busy = receiver.id
            scope.launch {
                try {
                    if (receiver.chosen) Core.bridge.leaveReceiver() else Core.bridge.playOnReceiver(receiver.id)
                } catch (err: BridgeException) {
                    // The core told what went wrong.
                } finally {
                    busy = null
                }
            }
        }
    }
}

/** The Chromecasts to play on, over the player: asked for with its cast button. */
@Composable
fun CastDialog(model: AppModel, onClose: () -> Unit) {
    LookForReceivers()
    val receivers = model.remote?.receivers.orEmpty()
    val chosen = model.receiver()
    if (chosen != null) {
        // Connected: which one, what it plays, how loud, and the way out.
        val playing = model.playing
        val volume = model.castVolume ?: model.player?.volume ?: 50
        AlertDialog(
            onDismissRequest = onClose,
            icon = { Icon(painterResource(R.drawable.ic_cast), null, tint = MaterialTheme.colorScheme.primary) },
            title = { Text(chosen.name) },
            confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.close)) } },
            dismissButton = {
                TextButton(onClick = {
                    onClose()
                    model.act { Core.bridge.leaveReceiver() }
                }) { Text(stringResource(R.string.cast_stop)) }
            },
            text = {
                Column {
                    Text(
                        playing?.item?.title ?: stringResource(R.string.cast_connected_idle),
                        style = MaterialTheme.typography.bodyLarge,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        stringResource(R.string.cast_stop_explained),
                        Modifier.padding(top = 4.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(painterResource(R.drawable.ic_volume), stringResource(R.string.volume), Modifier.size(22.dp))
                        Spacer(Modifier.width(8.dp))
                        dragSlider(volume.toFloat(), 100f, enabled = true) { model.setCastVolume(it.toInt()) }
                    }
                }
            },
        )
        return
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.cast_to)) },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.close)) } },
        text = {
            Column {
                if (receivers.isEmpty()) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(14.dp))
                        Text(stringResource(R.string.cast_searching))
                    }
                }
                ReceiverList(model, receivers)
            }
        },
    )
}

/**
 * What plays on the server now, to take over the controls of, and the
 * other players of the user.
 */
@Composable
fun NowPlayingScreen(model: AppModel, padding: PaddingValues) {
    LookForReceivers()
    val state = model.remote
    if (state == null || !state.available) {
        Nothing(stringResource(R.string.no_remote), Modifier.fillMaxSize().padding(padding))
        return
    }
    val sessions = state.sessions.filter { !it.own }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        if (sessions.isEmpty()) {
            item(key = "none") { Nothing(stringResource(R.string.nothing_playing), Modifier.fillMaxWidth().padding(vertical = 32.dp)) }
        }
        items(sessions, key = { it.id }) { session ->
            SessionCard(model, session, following = state.following == session.id)
        }
        // This device first, then the others that are on.
        val devices = state.devices.sortedWith(compareByDescending<RemoteDevice> { it.own }.thenByDescending { it.online })
        if (devices.isNotEmpty()) {
            item(key = "devices") { Heading(stringResource(R.string.devices)) }
            item(key = "device-list") {
                OutlinedCard(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
                    for ((index, device) in devices.withIndex()) {
                        if (index > 0) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                        DeviceLine(device)
                    }
                }
            }
        }
        // They play in place of this device, whatever the server.
        if (state.receivers.isNotEmpty()) {
            item(key = "receivers") { Heading("Chromecast") }
            item(key = "receiver-list") {
                OutlinedCard(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) { ReceiverList(model, state.receivers) }
            }
        }
        item(key = "end") { Spacer(Modifier.height(16.dp)) }
    }
}

/** A Chromecast, with the button that connects to it, or lets go of it. */
@Composable
private fun ReceiverLine(receiver: RemoteReceiver, busy: Boolean, enabled: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val on = receiver.chosen
        Box(
            Modifier
                .size(40.dp)
                .clip(CircleShape)
                .background(if (on) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceContainerHighest),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(R.drawable.ic_cast),
                null,
                Modifier.size(22.dp),
                tint = if (on) MaterialTheme.colorScheme.onPrimaryContainer else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(receiver.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val under = when {
                busy && !on -> stringResource(R.string.cast_connecting)
                on -> stringResource(R.string.cast_connected)
                else -> receiver.model
            }
            if (under.isNotBlank()) {
                Text(
                    under,
                    style = MaterialTheme.typography.bodySmall,
                    color = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(8.dp))
        when {
            busy -> CircularProgressIndicator(Modifier.padding(horizontal = 18.dp).size(24.dp), strokeWidth = 2.dp)
            on -> OutlinedButton(onClick = onClick, enabled = enabled) { Text(stringResource(R.string.cast_disconnect)) }
            else -> FilledTonalButton(onClick = onClick, enabled = enabled) { Text(stringResource(R.string.cast_connect)) }
        }
    }
}

/** That there is nothing to show, under a picture of what would be. */
@Composable
private fun Nothing(text: String, modifier: Modifier) {
    Column(
        modifier.padding(horizontal = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        Icon(
            painterResource(R.drawable.ic_devices),
            null,
            Modifier.size(48.dp),
            tint = MaterialTheme.colorScheme.outline,
        )
        Text(text, textAlign = TextAlign.Center, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/**
 * Something that plays elsewhere: its cover, what and where it is, how
 * far it is, and a button to pause it without opening it.
 */
@Composable
private fun SessionCard(model: AppModel, session: RemoteSession, following: Boolean) {
    val item = playingOf(session)
    OutlinedCard(
        onClick = { model.open(Page.Remote(session.id)) },
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
    ) {
        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
            SessionCover(item, Modifier.size(64.dp).clip(RoundedCornerShape(10.dp)))
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    session.title.orEmpty(),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                item?.subtitle()?.let {
                    Text(it, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(
                    session.about(),
                    Modifier.padding(top = 2.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (following) {
                    Text(
                        stringResource(R.string.watching_along_here),
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
            }
            if (session.controllable) {
                FilledTonalIconButton(
                    onClick = {
                        model.act {
                            Core.bridge.remoteControl(session.id, if (session.paused) RemoteControl.Play else RemoteControl.Pause)
                        }
                    },
                ) {
                    Icon(
                        painterResource(if (session.paused) R.drawable.ic_play else R.drawable.ic_pause),
                        stringResource(if (session.paused) R.string.play else R.string.pause),
                    )
                }
            } else if (session.paused) {
                Icon(painterResource(R.drawable.ic_pause), stringResource(R.string.pause), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        val duration = session.durationMs?.toLong() ?: 0L
        if (duration > 0) {
            LinearProgressIndicator(
                progress = { (session.positionMs.toFloat() / duration).coerceIn(0f, 1f) },
                Modifier.fillMaxWidth().height(3.dp),
                drawStopIndicator = {},
            )
        }
    }
}

@Composable
private fun DeviceLine(device: RemoteDevice, onClick: (() -> Unit)? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(40.dp).clip(CircleShape).background(MaterialTheme.colorScheme.surfaceContainerHighest),
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_devices), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(device.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Status(device.online, stringResource(if (device.online) R.string.online else R.string.offline))
                if (device.platform.isNotBlank()) {
                    Text(
                        " · " + platformName(device.platform),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        if (device.own) {
            Text(
                stringResource(R.string.this_device),
                Modifier
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer)
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSecondaryContainer,
            )
        }
    }
}

/** The other players of the user that are on, to choose one of. */
@Composable
fun DeviceDialog(model: AppModel, title: String, onClose: () -> Unit, onChosen: (RemoteDevice) -> Unit) {
    val devices = model.remote?.devices.orEmpty().filter { !it.own && it.online }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
        text = {
            Column {
                if (devices.isEmpty()) Text(stringResource(R.string.nothing_playing))
                for (device in devices) {
                    DeviceLine(device) {
                        onClose()
                        onChosen(device)
                    }
                }
            }
        },
    )
}

/**
 * A slider from 0 to `max` that shows `value` until a finger drags it, and
 * tells where the finger let go. Gives where it stands now.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun dragSlider(value: Float, max: Float, enabled: Boolean, onDone: (Float) -> Unit): Float {
    val state = remember(max) { SliderState(value = value.coerceIn(0f, max), trackRange = 0f..max) }
    if (!state.isDragging) state.value = value.coerceIn(0f, max)
    Slider(
        state,
        onValueChange = { state.value = it },
        onValueChangeFinished = { onDone(state.value) },
        enabled = enabled,
    )
    return state.value
}

/**
 * The controls of what plays elsewhere: the sound stays where it plays,
 * what is pressed here is done there. Laid out like the player of this
 * device: the cover, what it is, how far, the buttons, then the queue.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun RemoteScreen(model: AppModel, id: String, padding: PaddingValues) {
    val state = model.remote
    val session = state?.sessions?.firstOrNull { it.id == id }
    if (session == null) {
        Nothing(stringResource(R.string.nothing_playing), Modifier.fillMaxSize().padding(padding))
        return
    }
    fun send(control: RemoteControl) = model.act { Core.bridge.remoteControl(id, control) }
    // What its player has in its queue: the one that plays gives the cover.
    val queue by produceState<SessionQueue?>(null, id, session.title) {
        value = try {
            Core.bridge.sessionQueue(id)
        } catch (err: BridgeException) {
            null
        }
    }
    val items = queue?.items.orEmpty()
    val playing = queue?.playing?.toInt()
    val item = playing?.let(items::getOrNull)
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(horizontal = 24.dp, vertical = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(Modifier.widthIn(max = 560.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            SessionCover(item, Modifier.fillMaxWidth(0.72f).widthIn(max = 320.dp).aspectRatio(1f).clip(RoundedCornerShape(20.dp)))
            Spacer(Modifier.height(20.dp))
            Text(
                session.title.orEmpty(),
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            item?.subtitle()?.let {
                Text(
                    it,
                    Modifier.padding(top = 2.dp),
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            // Where it plays and for whom, set apart as what this page is about.
            Row(
                Modifier
                    .padding(top = 12.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    painterResource(R.drawable.ic_devices),
                    null,
                    Modifier.size(16.dp),
                    tint = MaterialTheme.colorScheme.onSecondaryContainer,
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    session.about(),
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (session.followers > 0u) {
                Text(
                    stringResource(R.string.watching_along, session.followers.toInt()),
                    Modifier.padding(top = 6.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.height(12.dp))
            val duration = session.durationMs?.toLong() ?: 0L
            if (duration > 0) {
                val at = dragSlider(session.positionMs.toFloat(), duration.toFloat(), session.controllable) {
                    send(RemoteControl.Seek(it.toLong().toULong()))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(clock(at.toLong()), style = MaterialTheme.typography.labelMedium)
                    Text(clock(duration), style = MaterialTheme.typography.labelMedium)
                }
            }
            if (session.controllable) {
                Row(
                    Modifier.fillMaxWidth().padding(top = 4.dp),
                    horizontalArrangement = Arrangement.SpaceEvenly,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = { send(RemoteControl.Previous) }, Modifier.size(56.dp)) {
                        Icon(painterResource(R.drawable.ic_skip_previous), stringResource(R.string.previous), Modifier.size(40.dp))
                    }
                    Box(
                        Modifier
                            .size(72.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.primaryContainer)
                            .clickable { send(if (session.paused) RemoteControl.Play else RemoteControl.Pause) },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            painterResource(if (session.paused) R.drawable.ic_play else R.drawable.ic_pause),
                            stringResource(if (session.paused) R.string.play else R.string.pause),
                            Modifier.size(48.dp),
                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                        )
                    }
                    IconButton(onClick = { send(RemoteControl.Next) }, Modifier.size(56.dp)) {
                        Icon(painterResource(R.drawable.ic_skip_next), stringResource(R.string.next), Modifier.size(40.dp))
                    }
                }
                session.volume?.let { volume ->
                    Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(
                            painterResource(R.drawable.ic_volume),
                            stringResource(R.string.volume),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.width(12.dp))
                        Box(Modifier.weight(1f)) {
                            dragSlider(volume.toFloat(), 100f, enabled = true) { send(RemoteControl.Volume(it.toInt())) }
                        }
                    }
                }
            }
            // What else can be done with it, side by side as far as they fit.
            var shares by remember { mutableStateOf(false) }
            FlowRow(
                Modifier.fillMaxWidth().padding(top = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                if (state.canFollow) {
                    val following = state.following == id
                    FilledTonalButton(
                        onClick = { model.act { if (following) Core.bridge.stopFollowing() else Core.bridge.follow(id) } },
                    ) { Text(stringResource(if (following) R.string.stop_watching_along else R.string.watch_along)) }
                }
                if (session.canFetch) {
                    FilledTonalButton(onClick = { model.act { Core.bridge.fetch(id) } }) { Text(stringResource(R.string.bring_here)) }
                }
                // Who may control this session of the user, whatever goes for the others.
                if (session.ownUser && model.account?.kind == AccountKind.ISTER) {
                    OutlinedButton(onClick = { shares = true }) { Text(stringResource(R.string.session_sharing)) }
                }
                if (session.controllable) {
                    OutlinedButton(onClick = { send(RemoteControl.Stop) }) {
                        Icon(painterResource(R.drawable.ic_stop), null, Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.stop))
                    }
                }
            }
            if (shares) SessionSharingDialog(model, id) { shares = false }
            // The queue of its player: a tap goes there.
            if (items.size > 1) {
                Text(
                    stringResource(R.string.queue),
                    Modifier.fillMaxWidth().padding(top = 20.dp, bottom = 8.dp),
                    style = MaterialTheme.typography.titleMedium,
                )
                OutlinedCard(Modifier.fillMaxWidth()) {
                    for ((index, entry) in items.withIndex()) {
                        val plays = playing == index
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .background(if (plays) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent)
                                .clickable(enabled = session.controllable && !plays) {
                                    model.act { Core.bridge.sessionSkipTo(id, index.toUInt()) }
                                }
                                .padding(horizontal = 12.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Cover(entry, Modifier.size(44.dp).clip(RoundedCornerShape(6.dp)))
                            Spacer(Modifier.width(12.dp))
                            Column(Modifier.weight(1f)) {
                                Text(
                                    entry.title,
                                    style = MaterialTheme.typography.bodyLarge,
                                    fontWeight = if (plays) FontWeight.Bold else null,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                entry.subtitle()?.let {
                                    Text(
                                        it,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                            entry.durationMs?.let {
                                Text(
                                    clock(it.toLong()),
                                    Modifier.padding(start = 12.dp),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Who may control one session: as the settings say, everyone, nobody but
 * the user, or the people that are ticked.
 */
@Composable
private fun SessionSharingDialog(model: AppModel, id: String, onClose: () -> Unit) {
    val people by produceState(emptyList<SharePerson>(), id) {
        value = try {
            Core.bridge.sharingSettings()?.people.orEmpty()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    // What was chosen is not told back: the dialog starts at what the settings say.
    var scope by remember { mutableStateOf<ControlScope?>(null) }
    val chosen = remember { mutableStateListOf<String>() }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.session_sharing)) },
        confirmButton = {
            TextButton(onClick = {
                onClose()
                model.act { Core.bridge.setSessionSharing(id, scope, chosen.toList()) }
            }) { Text(stringResource(R.string.save)) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Choice(stringResource(R.string.session_sharing_default), scope == null) { scope = null }
                Choice(stringResource(R.string.session_sharing_everyone), scope == ControlScope.EVERYONE) { scope = ControlScope.EVERYONE }
                Choice(stringResource(R.string.session_sharing_nobody), scope == ControlScope.NOBODY) { scope = ControlScope.NOBODY }
                if (people.isNotEmpty()) {
                    Choice(stringResource(R.string.session_sharing_people), scope == ControlScope.PEOPLE) { scope = ControlScope.PEOPLE }
                }
                if (scope == ControlScope.PEOPLE) {
                    for (person in people) {
                        Row(
                            Modifier.fillMaxWidth().clickable {
                                if (!chosen.remove(person.id)) chosen.add(person.id)
                            }.padding(start = 24.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(person.id in chosen, onCheckedChange = { if (it) chosen.add(person.id) else chosen.remove(person.id) })
                            Text(person.name)
                        }
                    }
                }
            }
        },
    )
}

/** The sessions there are, to add an item to the queue of one. */
@Composable
fun SessionPicker(model: AppModel, item: Item) {
    val close = { model.addsToSession = null }
    val sessions = model.remote?.sessions.orEmpty().filter { !it.own }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(stringResource(R.string.add_to_session)) },
        confirmButton = { TextButton(onClick = close) { Text(stringResource(R.string.cancel)) } },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (sessions.isEmpty()) Text(stringResource(R.string.nothing_playing))
                for (session in sessions) {
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clickable {
                                close()
                                model.act {
                                    Core.bridge.addToSession(session.id, item.id)
                                    model.messages.tryEmit(SleepPrefs.text(R.string.added_to_session))
                                }
                            }
                            .padding(vertical = 10.dp),
                    ) {
                        Text(session.title.orEmpty(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            session.about(),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        },
    )
}
