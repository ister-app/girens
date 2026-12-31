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
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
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
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.SavedView
import nl.g4d.girens.core.Section

/** A view whose rules are being set: a new one of a library, or one that is kept (`known`). */
data class ViewEditing(val section: Section, val known: SavedView? = null)

/** What the things a view shows are called together. */
@Composable
private fun Kind.viewTitle() = stringResource(
    when (this) {
        Kind.ARTIST -> R.string.artists
        Kind.ALBUM -> R.string.albums
        Kind.TRACK -> R.string.tracks
        Kind.EPISODE -> R.string.episodes
        Kind.MOVIE -> R.string.movies
        else -> R.string.shows
    },
)

/** The views the user keeps of a library, to open one of; and making one. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ViewsSheet(model: AppModel, section: Section) {
    val close = { model.showsViews = null }
    val views by produceState<List<SavedView>?>(null, section.id, model.viewsVersion) {
        value = try {
            Core.bridge.savedViews(section.id)
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            emptyList()
        }
    }
    Sheet(onDismissRequest = close) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 16.dp)) {
            Text(
                stringResource(R.string.views),
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                stringResource(R.string.views_about),
                Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            val all = views
            if (all == null) {
                SkeletonTexts(3)
            } else {
                for (view in all) {
                    Column(
                        Modifier.fillMaxWidth().clickable {
                            close()
                            model.open(Page.View(view))
                        },
                    ) {
                        AdminLine(view.name, view.holds.viewTitle()) {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    HorizontalDivider()
                }
            }
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable {
                        close()
                        model.editsView = ViewEditing(section)
                    }
                    .padding(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Default.Add, null)
                Spacer(Modifier.width(16.dp))
                Text(stringResource(R.string.view_new))
            }
        }
    }
}

/** The name, the rules and the order of a view: to make one, or to change the one that is kept. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ViewSheet(model: AppModel, editing: ViewEditing) {
    val close = { model.editsView = null }
    val known = editing.known
    val section = editing.section
    val kinds = remember(section.id) { Core.bridge.viewKinds(section.id) }
    var name by remember { mutableStateOf(known?.name.orEmpty()) }
    var holds by remember { mutableStateOf(known?.holds ?: kinds.firstOrNull() ?: section.kind) }
    var any by remember { mutableStateOf(known?.any ?: false) }
    var limit by remember { mutableStateOf((known?.limit ?: 0u).toString()) }
    // The server tells the order by year the way a library is sorted by it.
    var sort by remember {
        mutableStateOf(known?.sort?.replace("originallyAvailableAt:", "year:") ?: ORDERS.first().first)
    }
    var busy by remember { mutableStateOf(false) }
    val fields = fields(music = section.id.startsWith("artist-"))
    val rules = remember { fields.shown(known?.rules.orEmpty()).ifEmpty { listOf(Rule()) }.toMutableStateList() }

    // What is asked for, or nothing while something is missing.
    val wanted = run {
        if (name.isBlank()) return@run null
        val asked = fields.asked(rules) ?: return@run null
        SavedView(
            id = known?.id.orEmpty(),
            name = name.trim(),
            holds = holds,
            // A view over every library stays one.
            section = if (known != null) known.section else section.id,
            any = any,
            rules = asked,
            limit = limit.toUIntOrNull()?.takeIf { it > 0u },
            sort = sort,
            plain = true,
        )
    }

    val scope = rememberCoroutineScope()
    fun save(asked: SavedView) {
        if (busy) return
        busy = true
        scope.launch {
            try {
                val kept = Core.bridge.saveView(asked)
                // Closing ends what runs here: nothing may wait after it.
                close()
                model.viewKept(kept, new = known == null)
            } catch (err: BridgeException) {
                model.messages.tryEmit(err.message.orEmpty())
            } finally {
                busy = false
            }
        }
    }

    Sheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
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
                stringResource(if (known != null) R.string.view_edit else R.string.view_new),
                style = MaterialTheme.typography.titleMedium,
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
                label = { Text(stringResource(R.string.smart_name)) },
            )
            // What a view shows is not changed afterwards: its rules are about that.
            if (kinds.size > 1 || known != null) {
                val offered = if (known != null) listOf(known.holds) else kinds
                Pick(
                    offered.map { it.viewTitle() },
                    offered.indexOf(holds),
                    label = stringResource(R.string.view_shows),
                    enabled = known == null,
                ) { holds = offered[it] }
            }
            Pick(
                listOf(stringResource(R.string.smart_all_rules), stringResource(R.string.smart_any_rule)),
                if (any) 1 else 0,
                label = stringResource(R.string.view_takes),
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
                ORDERS.indexOfFirst { it.first == sort }.coerceAtLeast(0),
                label = stringResource(R.string.smart_order),
            ) { sort = ORDERS[it].first }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = close) { Text(stringResource(R.string.cancel)) }
                Spacer(Modifier.width(8.dp))
                MainButton(onClick = { wanted?.let(::save) }, enabled = wanted != null && !busy) {
                    Text(stringResource(if (known != null) R.string.save else R.string.create))
                }
            }
        }
    }
}

/** What fits a view right now, with changing and deleting the view above it. */
@Composable
fun ViewScreen(model: AppModel, view: SavedView, padding: PaddingValues) {
    val items by produceState<List<Item>?>(null, view, model.libraryVersion) {
        value = try {
            Core.bridge.viewItems(view.id)
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            emptyList()
        }
    }
    var deletes by remember { mutableStateOf(false) }
    if (deletes) {
        ConfirmDialog(
            stringResource(R.string.view_delete),
            stringResource(R.string.view_delete_about, view.name),
            stringResource(R.string.delete),
            onClose = { deletes = false },
        ) {
            model.act {
                Core.bridge.deleteView(view.id)
                model.viewsVersion++
                model.back()
            }
        }
    }
    // Tracks are told apart by their names: a line each.
    val lines = view.holds == Kind.TRACK
    val wide = view.holds == Kind.EPISODE
    val ratio = when {
        wide -> 16f / 9f
        // Books come as albums, with a cover that stands upright.
        view.section?.startsWith("book-") == true -> 2f / 3f
        view.holds == Kind.ARTIST || view.holds == Kind.ALBUM -> 1f
        else -> 2f / 3f
    }
    val found = items
    LazyVerticalGrid(
        GridCells.Adaptive(if (lines) 340.dp else if (wide) 156.dp else 104.dp),
        Modifier.fillMaxSize().padding(padding),
        contentPadding = PaddingValues(if (lines) 0.dp else 16.dp),
        horizontalArrangement = Arrangement.spacedBy(if (lines) 0.dp else 12.dp),
        verticalArrangement = Arrangement.spacedBy(if (lines) 0.dp else 12.dp),
    ) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            Row(Modifier.fillMaxWidth().padding(horizontal = if (lines) 12.dp else 0.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    listOfNotNull(
                        view.holds.viewTitle(),
                        found?.size?.toString(),
                        stringResource(R.string.view_only_on_server).takeIf { !view.plain },
                    ).joinToString(" · "),
                    Modifier.weight(1f).padding(start = 4.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                // Rules within rules are made elsewhere, and only changed there.
                if (view.plain) {
                    val section = model.sections.firstOrNull { it.id == view.section }
                        ?: model.librarySection
                    if (section != null) {
                        TextButton(onClick = { model.editsView = ViewEditing(section, view) }) { Text(stringResource(R.string.edit)) }
                    }
                }
                TextButton(onClick = { deletes = true }) { Text(stringResource(R.string.delete)) }
            }
        }
        when {
            found == null -> items(12) { if (lines) SkeletonLine() else SkeletonCard(ratio = ratio) }
            found.isEmpty() -> item(span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.fillMaxWidth().padding(48.dp), contentAlignment = Alignment.Center) {
                    Text(stringResource(R.string.view_empty))
                }
            }
            else -> items(found, key = { it.id }) { item ->
                if (lines) {
                    ItemLine(item, numbered = false, menu = { LineMenu(model, item) }) { model.play(item) }
                } else {
                    ItemCard(item, still = true) { model.open(Page.Details(item)) }
                }
            }
        }
    }
}
