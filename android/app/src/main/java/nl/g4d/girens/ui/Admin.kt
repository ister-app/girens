package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.AdminLibrary
import nl.g4d.girens.core.AdminUser
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.ReportTone
import nl.g4d.girens.core.ServerActivity
import nl.g4d.girens.core.ServerDetails

/** A title above a group of lines. */
@Composable
fun AdminHeading(title: String) {
    Text(
        title,
        Modifier.padding(start = 4.dp, top = 20.dp, bottom = 8.dp),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
    )
}

@Composable
fun AdminLine(title: String, about: String?, end: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (!about.isNullOrBlank()) {
                Text(
                    about,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        end()
    }
}

/** Asks the server again whenever `version` counts up. */
@Composable
private fun <T> asked(version: Int, ask: suspend () -> T): T? {
    val answer by produceState<T?>(null, version) {
        value = try {
            ask()
        } catch (err: BridgeException) {
            value
        }
    }
    return answer
}

/** The server and its libraries: who sees each, and having the server look at them again. */
@Composable
fun ServerAdminScreen(model: AppModel, padding: PaddingValues) {
    var version by remember { mutableIntStateOf(0) }
    val details: ServerDetails? = asked(0) { Core.bridge.serverDetails() }
    val libraries: List<AdminLibrary>? = asked(version) { Core.bridge.adminLibraries() }
    val started = stringResource(R.string.admin_started)

    /** Has the server do something and says that it began. */
    fun start(work: suspend () -> Unit) {
        model.act {
            work()
            model.messages.tryEmit(started)
        }
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        if (details == null || libraries == null) {
            SkeletonLines(5)
            return@Column
        }
        AdminHeading(stringResource(R.string.server))
        SettingsGroup {
            AdminLine(details.name, details.url)
            for (node in details.nodes) {
                HorizontalDivider()
                AdminLine(node.name, stringResource(R.string.version, node.version) + " • " + node.url)
            }
        }
        AdminHeading(stringResource(R.string.libraries))
        SettingsGroup {
            for ((index, library) in libraries.withIndex()) {
                if (index > 0) HorizontalDivider()
                var menu by remember { mutableStateOf(false) }
                AdminLine(
                    library.title,
                    stringResource(if (library.forAll) R.string.library_for_all else R.string.library_restricted),
                ) {
                    Switch(
                        checked = library.forAll,
                        onCheckedChange = { on ->
                            model.act {
                                Core.bridge.setLibraryForAll(library.id, on)
                                version++
                            }
                        },
                    )
                    IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
                    DropdownMenu(menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.scan_library)) },
                            onClick = { menu = false; start { Core.bridge.scanLibraries(library.id) } },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.fetch_missing)) },
                            onClick = { menu = false; start { Core.bridge.fetchMissingMetadata(library.id) } },
                        )
                    }
                }
            }
        }
        Text(
            stringResource(R.string.library_for_all_hint),
            Modifier.padding(start = 4.dp, top = 8.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        AdminHeading(stringResource(R.string.maintenance))
        Column(verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { start { Core.bridge.scanLibraries(null) } }, Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.scan_all))
            }
            OutlinedButton(onClick = { start { Core.bridge.fetchMissingMetadata(null) } }, Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.fetch_missing))
            }
            OutlinedButton(onClick = { start { Core.bridge.rebuildSearchIndex() } }, Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.rebuild_search))
            }
            if (libraries.any { it.kind == "PODCAST" }) {
                OutlinedButton(onClick = { start { Core.bridge.refreshPodcasts() } }, Modifier.fillMaxWidth()) {
                    Text(stringResource(R.string.refresh_podcasts))
                }
            }
        }
    }
}

/** Who uses the server, and which of the libraries not everybody sees each is let into. */
@Composable
fun UsersAdminScreen(model: AppModel, padding: PaddingValues) {
    var version by remember { mutableIntStateOf(0) }
    val users: List<AdminUser>? = asked(version) { Core.bridge.adminUsers() }
    val libraries: List<AdminLibrary>? = asked(0) { Core.bridge.adminLibraries() }
    var opened by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        if (users == null || libraries == null) {
            SkeletonLines(4)
            return@Column
        }
        val restricted = libraries.filter { !it.forAll }
        SettingsGroup {
            for ((index, user) in users.withIndex()) {
                if (index > 0) HorizontalDivider()
                val about = listOfNotNull(
                    user.email,
                    stringResource(R.string.admin).takeIf { user.admin },
                ).joinToString(" • ")
                Column(
                    Modifier.fillMaxWidth().clickable(enabled = !user.admin && restricted.isNotEmpty()) {
                        opened = if (opened == user.id) null else user.id
                    },
                ) {
                    AdminLine(user.name ?: user.email ?: user.id, about)
                    if (opened == user.id) {
                        for (library in restricted) {
                            Row(
                                Modifier.fillMaxWidth().padding(start = 32.dp, end = 16.dp, bottom = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(library.title, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
                                Switch(
                                    checked = library.id in user.libraries,
                                    onCheckedChange = { on ->
                                        model.act {
                                            Core.bridge.setUserLibraryAccess(user.id, library.id, on)
                                            version++
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
            }
        }
        Text(
            stringResource(if (restricted.isEmpty()) R.string.users_all_see_all else R.string.users_hint),
            Modifier.padding(start = 4.dp, top = 8.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** What the server is busy with, as it tells of every change. */
@Composable
fun ActivityAdminScreen(padding: PaddingValues) {
    var activity by remember { mutableStateOf<ServerActivity?>(null) }
    // Outlives the page for the moment it takes to tell the core nobody looks any more.
    val scope = remember { kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Main.immediate) }
    DisposableEffect(Unit) {
        val watching = scope.launch {
            while (true) {
                try {
                    activity = Core.bridge.watchServerActivity() ?: break
                } catch (err: BridgeException) {
                    // What was there stays; a moment later the server is asked again.
                    delay(3000)
                }
            }
        }
        onDispose {
            watching.cancel()
            scope.launch {
                try {
                    Core.bridge.unwatchServerActivity()
                } catch (err: BridgeException) {
                    // Nothing was watching any more.
                }
            }
        }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        val known = activity
        if (known == null) {
            SkeletonLines(4)
            return@Column
        }
        for (node in known.nodes) {
            AdminHeading(node.node)
            SettingsGroup {
                AdminLine(
                    stringResource(R.string.work_done, (node.done ?: 0u).toInt()),
                    stringResource(R.string.work_failed, (node.failed ?: 0u).toInt()).takeIf { (node.failed ?: 0u) > 0u },
                )
                node.about?.let { about ->
                    HorizontalDivider()
                    AdminLine(about.text, null) {
                        if (about.tone != ReportTone.PLAIN) {
                            Icon(Icons.Default.Warning, null, tint = MaterialTheme.colorScheme.error)
                        }
                    }
                }
                for (work in node.workingOn) {
                    HorizontalDivider()
                    AdminLine(
                        work.subject ?: work.context ?: work.kind,
                        listOfNotNull(work.context.takeIf { work.subject != null }, work.step ?: work.kind).joinToString(" • "),
                    )
                }
                if (node.workingOn.isEmpty()) {
                    HorizontalDivider()
                    AdminLine(stringResource(R.string.work_idle), null)
                }
            }
        }
        if (known.transcodes.isNotEmpty()) {
            AdminHeading(stringResource(R.string.transcodes))
            SettingsGroup {
                for ((index, transcode) in known.transcodes.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    AdminLine(
                        transcode.title ?: transcode.quality,
                        listOfNotNull(transcode.quality, transcode.progress, transcode.node).joinToString(" • "),
                    )
                }
            }
        }
        if (known.queues.isNotEmpty()) {
            AdminHeading(stringResource(R.string.queues_waiting))
            SettingsGroup {
                for ((index, queue) in known.queues.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    AdminLine(queue.name, null) { Text(queue.waiting.toString(), style = MaterialTheme.typography.titleMedium) }
                }
            }
        }
        if (known.failures.isNotEmpty()) {
            AdminHeading(stringResource(R.string.recent_failures))
            SettingsGroup {
                for ((index, failure) in known.failures.take(30).withIndex()) {
                    if (index > 0) HorizontalDivider()
                    AdminLine(failure.kind ?: failure.node, listOfNotNull(failure.message, failure.at.take(19).replace('T', ' ')).joinToString("\n"))
                }
            }
        }
        ReportView(known.more)
    }
}
