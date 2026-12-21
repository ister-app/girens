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
import nl.g4d.girens.R
import nl.g4d.girens.core.RemoteControl
import nl.g4d.girens.core.RemoteDevice
import nl.g4d.girens.core.RemoteSession

/** Who plays what where, in a line. */
private fun RemoteSession.about() = listOfNotNull(userName, deviceName).joinToString(" · ")

/**
 * What plays on the server now, to take over the controls of, and the
 * other players of the user.
 */
@Composable
fun NowPlayingScreen(model: AppModel, padding: PaddingValues) {
    val state = model.remote
    if (state == null || !state.available) {
        Box(Modifier.fillMaxSize().padding(padding).padding(32.dp), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.no_remote), textAlign = TextAlign.Center)
        }
        return
    }
    val sessions = state.sessions.filter { !it.own }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        if (sessions.isEmpty()) {
            item(key = "none") {
                Text(
                    stringResource(R.string.nothing_playing),
                    Modifier.fillMaxWidth().padding(32.dp),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        items(sessions, key = { it.id }) { session ->
            Column(Modifier.fillMaxWidth().clickable { model.open(Page.Remote(session.id)) }) {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        painterResource(if (session.paused) R.drawable.ic_pause else R.drawable.ic_play),
                        null,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Spacer(Modifier.width(16.dp))
                    Column(Modifier.weight(1f)) {
                        Text(session.title.orEmpty(), style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            session.about(),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                val duration = session.durationMs?.toLong() ?: 0L
                if (duration > 0) {
                    LinearProgressIndicator(
                        progress = { (session.positionMs.toFloat() / duration).coerceIn(0f, 1f) },
                        Modifier.fillMaxWidth().padding(horizontal = 16.dp).height(2.dp),
                    )
                }
            }
        }
        val devices = state.devices
        if (devices.isNotEmpty()) {
            item(key = "devices") { Heading(stringResource(R.string.devices)) }
            items(devices, key = { "device-" + it.id }) { device -> DeviceLine(device) }
        }
    }
}

@Composable
private fun DeviceLine(device: RemoteDevice, onClick: (() -> Unit)? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_server), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(device.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val about = listOfNotNull(
                device.platform.takeIf { it.isNotBlank() },
                stringResource(if (device.online) R.string.online else R.string.offline),
                stringResource(R.string.this_device).takeIf { device.own },
            ).joinToString(" · ")
            Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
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
 * what is pressed here is done there.
 */
@Composable
fun RemoteScreen(model: AppModel, id: String, padding: PaddingValues) {
    val state = model.remote
    val session = state?.sessions?.firstOrNull { it.id == id }
    if (session == null) {
        Box(Modifier.fillMaxSize().padding(padding).padding(32.dp), contentAlignment = Alignment.Center) {
            Text(stringResource(R.string.nothing_playing), textAlign = TextAlign.Center)
        }
        return
    }
    fun send(control: RemoteControl) = model.act { Core.bridge.remoteControl(id, control) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(session.title.orEmpty(), style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center)
        Text(session.about(), color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        if (session.followers > 0u) {
            Text(
                stringResource(R.string.watching_along, session.followers.toInt()),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        val duration = session.durationMs?.toLong() ?: 0L
        if (duration > 0) {
            Column(Modifier.widthIn(max = 560.dp)) {
                val at = dragSlider(session.positionMs.toFloat(), duration.toFloat(), session.controllable) {
                    send(RemoteControl.Seek(it.toLong().toULong()))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(clock(at.toLong()), style = MaterialTheme.typography.labelMedium)
                    Text(clock(duration), style = MaterialTheme.typography.labelMedium)
                }
            }
        }
        if (session.controllable) {
            Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { send(RemoteControl.Previous) }) {
                    Icon(painterResource(R.drawable.ic_skip_previous), stringResource(R.string.previous), Modifier.size(34.dp))
                }
                IconButton(onClick = { send(if (session.paused) RemoteControl.Play else RemoteControl.Pause) }, Modifier.size(72.dp)) {
                    Icon(
                        painterResource(if (session.paused) R.drawable.ic_play else R.drawable.ic_pause),
                        stringResource(if (session.paused) R.string.play else R.string.pause),
                        Modifier.size(56.dp),
                    )
                }
                IconButton(onClick = { send(RemoteControl.Next) }) {
                    Icon(painterResource(R.drawable.ic_skip_next), stringResource(R.string.next), Modifier.size(34.dp))
                }
                IconButton(onClick = { send(RemoteControl.Stop) }) {
                    Icon(Icons.Default.Close, stringResource(R.string.stop))
                }
            }
            session.volume?.let { volume ->
                Column(Modifier.widthIn(max = 560.dp)) {
                    Text(stringResource(R.string.volume), style = MaterialTheme.typography.labelMedium)
                    dragSlider(volume.toFloat(), 100f, enabled = true) { send(RemoteControl.Volume(it.toInt())) }
                }
            }
        }
        Spacer(Modifier.height(4.dp))
        if (state.canFollow) {
            val following = state.following == id
            FilledTonalButton(
                onClick = { model.act { if (following) Core.bridge.stopFollowing() else Core.bridge.follow(id) } },
            ) { Text(stringResource(if (following) R.string.stop_watching_along else R.string.watch_along)) }
        }
        if (session.canFetch) {
            TextButton(onClick = { model.act { Core.bridge.fetch(id) } }) { Text(stringResource(R.string.bring_here)) }
        }
        // Who may control this session of the user, whatever goes for the others.
        var shares by remember { mutableStateOf(false) }
        if (session.ownUser && model.account?.kind == AccountKind.ISTER) {
            TextButton(onClick = { shares = true }) { Text(stringResource(R.string.session_sharing)) }
        }
        if (shares) SessionSharingDialog(model, id) { shares = false }
        // What its player has in its queue: a tap goes there.
        val queue by produceState<SessionQueue?>(null, id, session.title) {
            value = try {
                Core.bridge.sessionQueue(id)
            } catch (err: BridgeException) {
                null
            }
        }
        val items = queue?.items.orEmpty()
        if (items.size > 1) {
            Column(Modifier.widthIn(max = 560.dp).fillMaxWidth()) {
                Text(
                    stringResource(R.string.queue),
                    Modifier.padding(top = 8.dp, bottom = 4.dp),
                    style = MaterialTheme.typography.titleSmall,
                )
                for ((index, item) in items.withIndex()) {
                    val plays = queue?.playing?.toInt() == index
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .clickable(enabled = session.controllable && !plays) {
                                model.act { Core.bridge.sessionSkipTo(id, index.toUInt()) }
                            }
                            .padding(vertical = 6.dp),
                    ) {
                        Text(
                            item.title,
                            color = if (plays) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        item.subtitle()?.let {
                            Text(
                                it,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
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
