package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import android.content.ClipData
import kotlinx.coroutines.launch
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.FailedWork
import nl.g4d.girens.core.Finding
import nl.g4d.girens.core.PathReport
import nl.g4d.girens.core.ReportLine
import nl.g4d.girens.core.ReportSection
import nl.g4d.girens.core.ReportTone
import nl.g4d.girens.core.ServerFile

/** What the server answered, or why it did not; nothing while it is asked. */
private sealed interface Answer<out T> {
    data class Got<T>(val value: T) : Answer<T>
    data class Refused(val why: String) : Answer<Nothing>
}

/** Asks the server again whenever one of `keys` changes. */
@Composable
private fun <T> fromServer(vararg keys: Any?, ask: suspend () -> T): Answer<T>? {
    val answer by produceState<Answer<T>?>(null, *keys) {
        value = null
        value = try {
            Answer.Got(ask())
        } catch (err: BridgeException) {
            Answer.Refused(err.message ?: err.javaClass.simpleName)
        }
    }
    return answer
}

/** Shows what was answered, lines that wait until then, or why nothing was. */
@Composable
private fun <T> Shown(answer: Answer<T>?, content: @Composable (T) -> Unit) {
    when (answer) {
        null -> SkeletonLines(4)
        is Answer.Refused -> Text(
            answer.why,
            Modifier.padding(4.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
        )
        is Answer.Got -> content(answer.value)
    }
}

@Composable
private fun Hint(text: String) {
    Text(
        text,
        Modifier.padding(start = 4.dp, top = 8.dp, bottom = 8.dp),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

@Composable
private fun ToneIcon(tone: ReportTone) {
    when (tone) {
        ReportTone.PLAIN -> {}
        ReportTone.GOOD -> Icon(Icons.Default.CheckCircle, null, tint = MaterialTheme.colorScheme.primary)
        ReportTone.WARNING -> Icon(Icons.Default.Warning, null, tint = MaterialTheme.colorScheme.tertiary)
        ReportTone.BAD -> Icon(Icons.Default.Warning, null, tint = MaterialTheme.colorScheme.error)
    }
}

/** A line of a report: a name with what is known under it, or, where a report opens, a sentence. */
@Composable
private fun ReportRow(line: ReportLine, opening: Boolean) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            if (opening) {
                Text(line.title, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold)
                if (line.text.isNotBlank()) {
                    Text(line.text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            } else {
                Text(line.title, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (line.text.isNotBlank()) Text(line.text, style = MaterialTheme.typography.bodyLarge)
            }
        }
        ToneIcon(line.tone)
    }
}

/** What the server tells about something, as the core put it into words; only the lines with `filter` in them when it is given. */
@Composable
fun ReportView(sections: List<ReportSection>, filter: String = "") {
    val wanted = filter.trim().lowercase()
    for (section in sections) {
        val lines = if (wanted.isEmpty()) section.lines else section.lines.filter { (it.title + " " + it.text).lowercase().contains(wanted) }
        if (lines.isEmpty()) continue
        if (section.title.isNotEmpty()) AdminHeading(section.title)
        SettingsGroup {
            for ((index, line) in lines.withIndex()) {
                if (index > 0) HorizontalDivider()
                ReportRow(line, section.title.isEmpty())
            }
        }
    }
}

/** Where finding out what went wrong on the server begins. */
@Composable
fun DiagnosticsScreen(model: AppModel, padding: PaddingValues) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        // How much work waits to be looked at, as soon as the server told.
        val failed by produceState<Int?>(null) {
            value = try {
                Core.bridge.failedWorkCount().toInt()
            } catch (err: BridgeException) {
                null
            }
        }
        val parts = listOf(
            SettingsPart.FailedWork to R.string.failed_work_about,
            SettingsPart.Upkeep to R.string.upkeep_about,
            SettingsPart.MissingFiles to R.string.missing_files_about,
            SettingsPart.Incomplete to R.string.incomplete_about,
            SettingsPart.ServerFile to R.string.server_file_about,
            SettingsPart.NodeSettings to R.string.node_settings_about,
        )
        SettingsGroup {
            for ((index, part) in parts.withIndex()) {
                if (index > 0) HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_server), null) },
                    title = part.first.title(),
                    about = failed?.takeIf { part.first == SettingsPart.FailedWork }
                        ?.let { if (it == 0) stringResource(R.string.nothing_failed) else pluralStringResource(R.plurals.failed_count, it, it) }
                        ?: stringResource(part.second),
                    onClick = { model.open(Page.Settings(part.first)) },
                )
            }
        }
    }
}

/** A long text of the server, to read and to copy. */
@Composable
private fun LongText(title: String, text: String) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    Row(Modifier.padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        TextButton(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText(title, text))) } }) { Text(stringResource(R.string.copy)) }
    }
    Text(
        text,
        Modifier.padding(horizontal = 16.dp).horizontalScroll(rememberScrollState()),
        style = MaterialTheme.typography.bodySmall,
        fontFamily = FontFamily.Monospace,
        maxLines = 12,
    )
}

/** What is asked before something that cannot be taken back. */
private data class Asking(val title: String, val about: String, val done: String, val run: suspend () -> UInt)

/** The work that kept failing, to try again or to throw away. */
@Composable
fun FailedWorkScreen(model: AppModel, padding: PaddingValues) {
    var version by remember { mutableIntStateOf(0) }
    val failed = fromServer(version) { Core.bridge.failedWork() }
    var opened by rememberSaveable { mutableStateOf<String?>(null) }
    var asking by remember { mutableStateOf<Asking?>(null) }
    val resources = androidx.compose.ui.platform.LocalContext.current.resources

    /** Has the server try again or throw away, says how many, and lists what is left. */
    fun settle(retried: Boolean, work: suspend () -> UInt) {
        model.act {
            val count = work().toInt()
            model.messages.tryEmit(
                resources.getQuantityString(if (retried) R.plurals.tried_again else R.plurals.thrown_away, count, count),
            )
            version++
        }
    }

    asking?.let { ask ->
        ConfirmDialog(ask.title, ask.about, ask.done, onClose = { asking = null }) {
            settle(ask.done == resources.getString(R.string.retry), ask.run)
        }
    }
    val retry = stringResource(R.string.retry)
    val throwAway = stringResource(R.string.throw_away)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Hint(stringResource(R.string.failed_work_hint))
        Shown(failed) { all ->
            if (all.isEmpty()) {
                SettingsGroup { AdminLine(stringResource(R.string.nothing_failed), null) }
                return@Shown
            }
            SettingsGroup {
                for ((index, work) in all.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    FailedWorkLine(
                        work,
                        open = opened == work.id,
                        onOpen = { opened = if (opened == work.id) null else work.id },
                        onRetry = { settle(true) { Core.bridge.retryFailedWork(listOf(work.id), null) } },
                        onRetryKind = { kind -> settle(true) { Core.bridge.retryFailedWork(null, kind) } },
                        onDiscard = {
                            asking = Asking(
                                resources.getString(R.string.throw_this_away),
                                resources.getString(R.string.throw_this_away_about),
                                throwAway,
                            ) { Core.bridge.discardFailedWork(listOf(work.id), null) }
                        },
                    )
                }
            }
            Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    onClick = {
                        asking = Asking(
                            resources.getString(R.string.try_everything_again),
                            resources.getString(R.string.try_everything_again_about),
                            retry,
                        ) { Core.bridge.retryFailedWork(null, null) }
                    },
                    Modifier.fillMaxWidth(),
                ) { Text(stringResource(R.string.try_everything_again)) }
                OutlinedButton(
                    onClick = {
                        asking = Asking(
                            resources.getString(R.string.throw_everything_away),
                            resources.getString(R.string.throw_everything_away_about),
                            throwAway,
                        ) { Core.bridge.discardFailedWork(null, null) }
                    },
                    Modifier.fillMaxWidth(),
                ) { Text(stringResource(R.string.throw_everything_away), color = MaterialTheme.colorScheme.error) }
            }
        }
    }
}

@Composable
private fun FailedWorkLine(
    work: FailedWork,
    open: Boolean,
    onOpen: () -> Unit,
    onRetry: () -> Unit,
    onRetryKind: (String) -> Unit,
    onDiscard: () -> Unit,
) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        AdminLine(
            work.kind ?: stringResource(R.string.unknown_work),
            listOfNotNull(work.message, work.ago).joinToString(" • "),
        ) {
            Icon(if (open) Icons.Default.KeyboardArrowUp else Icons.Default.KeyboardArrowDown, null)
        }
        if (!open) return@Column
        work.queue?.let { ReportRow(ReportLine(stringResource(R.string.failed_in), it, ReportTone.PLAIN), false) }
        work.payload?.let { LongText(stringResource(R.string.what_it_was_about), it) }
        work.trace?.let { LongText(stringResource(R.string.where_it_failed), it) }
        Column(Modifier.padding(horizontal = 8.dp, vertical = 4.dp)) {
            TextButton(onClick = onRetry) { Text(stringResource(R.string.retry)) }
            work.kind?.let { kind ->
                TextButton(onClick = { onRetryKind(kind) }) { Text(stringResource(R.string.try_all_of_kind, kind)) }
            }
            TextButton(onClick = onDiscard) { Text(stringResource(R.string.throw_away), color = MaterialTheme.colorScheme.error) }
        }
    }
}

/** What is incomplete in the libraries, by what is looked for. */
@Composable
fun IncompleteScreen(model: AppModel, padding: PaddingValues) {
    val checks = remember { Core.bridge.libraryChecks() }
    var check by rememberSaveable { mutableStateOf(checks.first().id) }
    var library by rememberSaveable { mutableStateOf<String?>(null) }
    // Photos belong to who made them: the server does not look there.
    val libraries = fromServer(0) { Core.bridge.adminLibraries().filter { it.kind != "PHOTO" } }
    val findings = fromServer(check, library) { Core.bridge.libraryFindings(check, library) }
    val resources = androidx.compose.ui.platform.LocalContext.current.resources

    /** Has the server do again what it does for something new, each kind with what is done for it. */
    fun redo(items: List<Finding>) {
        model.act {
            var started = 0
            for ((what, ids) in items.filter { it.redo != null }.groupBy({ it.redo!! }, { it.id })) {
                started += Core.bridge.redoFor(what, ids).started.toInt()
            }
            model.messages.tryEmit(resources.getQuantityString(R.plurals.started_again, started, started))
        }
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (one in checks) {
                FilterChip(selected = one.id == check, onClick = { check = one.id }, label = { Text(one.title) })
            }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = library == null, onClick = { library = null }, label = { Text(stringResource(R.string.all_libraries)) })
            for (one in (libraries as? Answer.Got)?.value.orEmpty()) {
                FilterChip(selected = one.id == library, onClick = { library = one.id }, label = { Text(one.title) })
            }
        }
        Hint(checks.first { it.id == check }.description)
        Shown(findings) { found ->
            val total = found.total.toInt()
            AdminHeading(
                if (total > found.items.size) {
                    stringResource(R.string.found_first_shown, total, found.items.size)
                } else {
                    pluralStringResource(R.plurals.found, total, total)
                },
            )
            if (found.items.isEmpty()) return@Shown
            SettingsGroup {
                for ((index, item) in found.items.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    AdminLine(item.title ?: item.id, listOfNotNull(item.kind, item.detail).joinToString(" • ")) {
                        if (item.redo != null) {
                            IconButton(onClick = { redo(listOf(item)) }) {
                                Icon(Icons.Default.Refresh, stringResource(R.string.try_this_again))
                            }
                        }
                    }
                }
            }
            // Two folders for one title are for the admin to merge, not for the server to try again.
            if (check != "DuplicateTmdbIds" && found.items.any { it.redo != null }) {
                OutlinedButton(onClick = { redo(found.items) }, Modifier.fillMaxWidth().padding(top = 16.dp)) {
                    Text(stringResource(R.string.try_all_again))
                }
            }
        }
    }
}

/** What the upkeep jobs found last, and when the jobs for all nodes ran. */
@Composable
fun UpkeepScreen(padding: PaddingValues) {
    val report = fromServer(0) { Core.bridge.maintenanceReport() }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Shown(report) { sections ->
            if (sections.isEmpty()) {
                SettingsGroup { AdminLine(stringResource(R.string.no_upkeep_yet), null) }
            } else {
                ReportView(sections)
            }
        }
    }
}

/** The settings a node really runs with, to search in. */
@Composable
fun NodeSettingsScreen(padding: PaddingValues) {
    val nodes = (fromServer(0) { Core.bridge.serverDetails().nodes } as? Answer.Got)?.value.orEmpty()
    var node by rememberSaveable { mutableStateOf<String?>(null) }
    var wanted by rememberSaveable { mutableStateOf("") }
    val settings = fromServer(node) { Core.bridge.nodeConfig(node) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Hint(stringResource(R.string.node_settings_hint))
        if (nodes.size > 1) {
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((index, one) in nodes.withIndex()) {
                    // Until one is chosen, the node the app talks to is shown.
                    FilterChip(
                        selected = one.url == node || (node == null && index == 0 && nodes.none { it.url == node }),
                        onClick = { node = one.url },
                        label = { Text(one.name) },
                    )
                }
            }
        }
        OutlinedTextField(
            wanted,
            { wanted = it },
            Modifier.fillMaxWidth().padding(vertical = 8.dp),
            singleLine = true,
            label = { Text(stringResource(R.string.search_settings)) },
        )
        Shown(settings) { ReportView(it, wanted) }
    }
}

/**
 * Why a file is or is not in a library: of the film or episode `item`, or, without one, of the
 * path that is typed.
 */
@Composable
fun ServerFileScreen(model: AppModel, padding: PaddingValues, item: String? = null) {
    var typed by rememberSaveable { mutableStateOf("") }
    // What is looked at: a path, or a file by its id.
    var path by rememberSaveable { mutableStateOf<String?>(null) }
    var file by rememberSaveable { mutableStateOf<String?>(null) }
    val files: Answer<List<ServerFile>>? = if (item != null) fromServer(item) { Core.bridge.serverFiles(item) } else null
    val only = (files as? Answer.Got)?.value?.singleOrNull()?.id
    val looked = file ?: only
    val report: Answer<PathReport>? = when {
        looked != null -> fromServer(looked) { Core.bridge.fileReport(looked) }
        path != null -> fromServer(path) { Core.bridge.pathReport(path!!) }
        else -> null
    }
    var conversion by remember(looked, path) { mutableStateOf<List<ReportSection>?>(null) }
    val resources = androidx.compose.ui.platform.LocalContext.current.resources

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        if (item == null) {
            Hint(stringResource(R.string.server_file_hint))
            OutlinedTextField(
                typed,
                { typed = it },
                Modifier.fillMaxWidth().padding(bottom = 8.dp),
                singleLine = true,
                label = { Text(stringResource(R.string.path_on_server)) },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { path = typed.trim().ifEmpty { null } }),
            )
        } else {
            Shown(files) { all ->
                if (all.isEmpty()) SettingsGroup { AdminLine(stringResource(R.string.no_server_file), null) }
                if (all.size > 1) {
                    SettingsGroup {
                        for ((index, one) in all.withIndex()) {
                            if (index > 0) HorizontalDivider()
                            Column(Modifier.clickable { file = one.id }) { AdminLine(one.path, null) }
                        }
                    }
                }
            }
        }
        if (looked == null && path == null) return@Column
        Shown(report) { found ->
            ReportView(found.sections)
            Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                found.file?.let { id ->
                    OutlinedButton(
                        onClick = { model.act { conversion = Core.bridge.transcodeReport(id) } },
                        Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.how_conversion_stands)) }
                    OutlinedButton(
                        onClick = {
                            model.act {
                                val started = Core.bridge.lookAtFileAgain(id).started.toInt()
                                model.messages.tryEmit(resources.getQuantityString(R.plurals.started_again, started, started))
                            }
                        },
                        Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.look_at_file_again)) }
                }
                found.directory?.let { directory ->
                    OutlinedButton(
                        onClick = {
                            model.act {
                                val started = Core.bridge.checkMissingFiles(found.node, directory)
                                model.messages.tryEmit(
                                    resources.getString(if (started) R.string.checking_directory else R.string.already_checking),
                                )
                            }
                        },
                        Modifier.fillMaxWidth(),
                    ) { Text(stringResource(R.string.check_directory)) }
                }
            }
            conversion?.let {
                AdminHeading(stringResource(R.string.conversion_of_file))
                ReportView(it)
            }
        }
    }
}
