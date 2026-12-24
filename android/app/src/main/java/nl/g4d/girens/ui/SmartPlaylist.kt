package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenu
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.toMutableStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Section
import nl.g4d.girens.core.SmartPlaylist
import nl.g4d.girens.core.SmartRule

/**
 * A dynamic playlist whose rules are being set: a new one, or the one of
 * `item` with the rules it has (`known`).
 */
data class SmartEditing(val item: Item? = null, val known: SmartPlaylist? = null)

/** What a field holds, which tells how it can be compared. */
internal enum class Sort { TEXT, NUMBER, DATE, FLAG }

/** What a rule can look at, by the name the server knows it by. */
internal class Field(val id: String, val name: Int, val sort: Sort)

/** How something can be compared; `fixed` is the value that goes with it. */
internal class Way(val id: String, val name: Int, val fixed: String? = null)

/** A rule as the form shows it; `how` is the place of the way to compare in the list of its field. */
internal data class Rule(val field: String = "TITLE", val how: Int = 0, val value: String = "")

/** The libraries that can have such a playlist: films, shows and music. */
private fun Section.holdsSmart() = id.startsWith("movie-") || id.startsWith("show-") || id.startsWith("artist-")

/** The fields of a library; one of music has others than one of films or shows. */
internal fun fields(music: Boolean): List<Field> = buildList {
    add(Field("TITLE", R.string.sort_title, Sort.TEXT))
    if (music) {
        add(Field("ARTIST_NAME", R.string.smart_artist, Sort.TEXT))
        add(Field("ALBUM_NAME", R.string.smart_album, Sort.TEXT))
    }
    add(Field("GENRE", R.string.smart_genre, Sort.TEXT))
    add(Field("RELEASE_YEAR", R.string.smart_year, Sort.NUMBER))
    add(Field("RATING", R.string.smart_rating, Sort.NUMBER))
    if (music) {
        add(Field("PLAY_COUNT", R.string.smart_play_count, Sort.NUMBER))
        add(Field("LAST_PLAYED_AT", R.string.smart_last_played, Sort.DATE))
    } else {
        add(Field("WATCHED", R.string.watched, Sort.FLAG))
    }
    add(Field("DATE_ADDED", R.string.smart_added, Sort.DATE))
}

internal fun ways(of: Sort): List<Way> = when (of) {
    Sort.TEXT -> listOf(
        Way("CONTAINS", R.string.smart_contains),
        Way("NOT_CONTAINS", R.string.smart_not_contains),
        Way("EQUALS", R.string.smart_is),
        Way("NOT_EQUALS", R.string.smart_is_not),
    )
    Sort.NUMBER -> listOf(
        Way("EQUALS", R.string.smart_is),
        Way("GREATER_THAN", R.string.smart_more),
        Way("LESS_THAN", R.string.smart_less),
    )
    Sort.DATE -> listOf(
        Way("IN_LAST_DAYS", R.string.smart_last_days),
        Way("AFTER", R.string.smart_after),
        Way("BEFORE", R.string.smart_before),
    )
    Sort.FLAG -> listOf(
        Way("EQUALS", R.string.smart_yes, "true"),
        Way("EQUALS", R.string.smart_no, "false"),
    )
}

/** The ways the field of a rule can be compared; a field that is not known compares as text. */
internal fun List<Field>.waysOf(field: String) = ways(firstOrNull { it.id == field }?.sort ?: Sort.TEXT)

/** The orders a dynamic playlist can be in, by the name the server knows them by. */
internal val ORDERS = listOf(
    "titleSort:asc" to R.string.smart_by_name,
    "titleSort:desc" to R.string.smart_by_name_desc,
    "addedAt:desc" to R.string.smart_newest,
    "addedAt:asc" to R.string.smart_oldest,
    "year:desc" to R.string.smart_year_desc,
    "year:asc" to R.string.smart_year_asc,
)

/** One of a few things to choose, shown as a field that opens a list of them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun Pick(
    options: List<String>,
    selected: Int,
    modifier: Modifier = Modifier,
    label: String? = null,
    enabled: Boolean = true,
    onPick: (Int) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(open && enabled, onExpandedChange = { if (enabled) open = it }, modifier) {
        OutlinedTextField(
            value = options.getOrNull(selected).orEmpty(),
            onValueChange = {},
            modifier = Modifier.fillMaxWidth().menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable, enabled),
            readOnly = true,
            enabled = enabled,
            singleLine = true,
            label = label?.let { { Text(it) } },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open && enabled) },
        )
        ExposedDropdownMenu(open && enabled, onDismissRequest = { open = false }) {
            options.forEachIndexed { index, name ->
                DropdownMenuItem(
                    text = { Text(name) },
                    onClick = {
                        open = false
                        onPick(index)
                    },
                )
            }
        }
    }
}

/**
 * The rules of a dynamic playlist, which holds whatever fits them: to make
 * one, or to change the one that is there.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SmartPlaylistSheet(model: AppModel, editing: SmartEditing) {
    val close = { model.editsSmart = null }
    val known = editing.known
    val libraries = model.sections.filter { it.holdsSmart() }
    var name by remember { mutableStateOf(known?.name.orEmpty()) }
    var section by remember { mutableStateOf(known?.section ?: libraries.firstOrNull()?.id.orEmpty()) }
    var any by remember { mutableStateOf(known?.any ?: false) }
    var limit by remember { mutableStateOf((known?.limit ?: 0u).toString()) }
    var sort by remember { mutableStateOf(known?.sort ?: ORDERS.first().first) }
    var busy by remember { mutableStateOf(false) }
    val fields = fields(music = section.startsWith("artist-"))
    val rules = remember {
        // The rules that are there already, as the form shows them.
        known?.rules.orEmpty().map { rule ->
            val how = fields.waysOf(rule.field).indexOfFirst { it.id == rule.operator && (it.fixed == null || it.fixed == rule.value) }
            Rule(rule.field, how.coerceAtLeast(0), rule.value.orEmpty())
        }.ifEmpty { listOf(Rule()) }.toMutableStateList()
    }

    // What is asked for, or nothing while something is missing.
    val wanted = run {
        if (name.isBlank() || section.isEmpty() || rules.isEmpty()) return@run null
        val asked = rules.map { rule ->
            val way = fields.waysOf(rule.field).getOrNull(rule.how) ?: return@run null
            val value = way.fixed ?: rule.value.trim()
            if (value.isEmpty()) return@run null
            SmartRule(rule.field, way.id, value)
        }
        SmartPlaylist(name.trim(), section, any, asked, limit.toUIntOrNull()?.takeIf { it > 0u }, sort)
    }

    val scope = rememberCoroutineScope()
    fun save(asked: SmartPlaylist) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val item = editing.item
                if (item != null) {
                    Core.bridge.updateSmartPlaylist(item.id, asked)
                    // Closing ends what runs here: nothing may wait after it.
                    close()
                    model.renamed(item, asked.name)
                    model.changed()
                } else {
                    val id = Core.bridge.createSmartPlaylist(asked)
                    val made = Core.bridge.playlists().firstOrNull { it.id == id }
                    close()
                    model.changed()
                    if (made != null) model.open(Page.Details(made))
                }
            } catch (err: BridgeException) {
                model.messages.tryEmit(err.message.orEmpty())
            } finally {
                busy = false
            }
        }
    }

    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(
            Modifier
                .fillMaxWidth()
                .tvFields()
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                stringResource(if (editing.item != null) R.string.smart_edit else R.string.smart_new),
                style = MaterialTheme.typography.titleMedium,
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text(stringResource(R.string.smart_name)) },
            )
            // The library of a playlist is not changed afterwards.
            Pick(
                libraries.map { it.title },
                libraries.indexOfFirst { it.id == section },
                label = stringResource(R.string.library),
                enabled = editing.item == null,
            ) { chosen ->
                val id = libraries[chosen].id
                if (id != section) {
                    section = id
                    // Another library holds other things: the rules start over.
                    rules.clear()
                    rules.add(Rule())
                }
            }
            Pick(
                listOf(stringResource(R.string.smart_all_rules), stringResource(R.string.smart_any_rule)),
                if (any) 1 else 0,
                label = stringResource(R.string.smart_holds),
            ) { any = it == 1 }
            RuleList(fields, rules)
            OutlinedTextField(
                value = limit,
                onValueChange = { typed -> limit = typed.filter { it.isDigit() }.take(9) },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text(stringResource(R.string.smart_at_most)) },
                supportingText = { Text(stringResource(R.string.smart_at_most_about)) },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            )
            Pick(
                ORDERS.map { stringResource(it.second) },
                ORDERS.indexOfFirst { it.first == sort },
                label = stringResource(R.string.smart_order),
            ) { sort = ORDERS[it].first }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = close) { Text(stringResource(R.string.cancel)) }
                Spacer(Modifier.width(8.dp))
                MainButton(onClick = { wanted?.let(::save) }, enabled = wanted != null && !busy) {
                    Text(stringResource(if (editing.item != null) R.string.save else R.string.create))
                }
            }
        }
    }
}

/** The rules as the form shows them, of rules the server keeps. */
internal fun List<Field>.shown(known: List<SmartRule>): List<Rule> = known.map { rule ->
    val how = waysOf(rule.field).indexOfFirst { it.id == rule.operator && (it.fixed == null || it.fixed == rule.value) }
    Rule(rule.field, how.coerceAtLeast(0), rule.value.orEmpty())
}

/** The rules as the server takes them, or nothing while one of them misses what it compares with. */
internal fun List<Field>.asked(rules: List<Rule>): List<SmartRule>? = rules.map { rule ->
    val way = waysOf(rule.field).getOrNull(rule.how) ?: return null
    val value = way.fixed ?: rule.value.trim()
    if (value.isEmpty()) return null
    SmartRule(rule.field, way.id, value)
}

/** The rules of a playlist or a view, each to change or take away, and adding one. */
@Composable
internal fun RuleList(fields: List<Field>, rules: SnapshotStateList<Rule>) {
    Text(
        stringResource(R.string.smart_rules),
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    rules.forEachIndexed { index, rule ->
        val ways = fields.waysOf(rule.field)
        val field = fields.firstOrNull { it.id == rule.field }
        Surface(shape = MaterialTheme.shapes.medium, color = MaterialTheme.colorScheme.surfaceContainerHighest) {
            Column(Modifier.padding(start = 12.dp, top = 8.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Pick(fields.map { stringResource(it.name) }, fields.indexOf(field), Modifier.weight(1f)) {
                        rules[index] = rule.copy(field = fields[it].id, how = 0)
                    }
                    IconButton(onClick = { rules.removeAt(index) }, enabled = rules.size > 1) {
                        Icon(Icons.Default.Close, stringResource(R.string.smart_remove_rule))
                    }
                }
                Pick(ways.map { stringResource(it.name) }, rule.how, Modifier.padding(end = 12.dp)) {
                    rules[index] = rule.copy(how = it)
                }
                if (ways.getOrNull(rule.how)?.fixed == null) {
                    OutlinedTextField(
                        value = rule.value,
                        onValueChange = { rules[index] = rule.copy(value = it) },
                        modifier = Modifier.fillMaxWidth().padding(end = 12.dp),
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(
                            keyboardType = if (field?.sort == Sort.NUMBER) KeyboardType.Number else KeyboardType.Text,
                        ),
                    )
                }
            }
        }
    }
    FilledTonalButton(onClick = { rules.add(Rule()) }) {
        Icon(Icons.Default.Add, contentDescription = null, Modifier.size(18.dp))
        Spacer(Modifier.width(6.dp))
        Text(stringResource(R.string.smart_add_rule))
    }
}
