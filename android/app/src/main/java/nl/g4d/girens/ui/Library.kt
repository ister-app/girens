package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Section

private const val PAGE = 60

/** A library as a grid of covers, fetched a page at a time. */
@Composable
fun LibraryScreen(model: AppModel, section: Section, padding: PaddingValues) {
    val items = remember(section.id) { mutableStateListOf<Item>() }
    var total by remember(section.id) { mutableStateOf<Int?>(null) }
    // How many items are wanted: grows as the end of the grid comes in view.
    var wanted by remember(section.id) { mutableStateOf(PAGE) }

    LaunchedEffect(section.id, wanted) {
        while (items.size < wanted && (total == null || items.size < total!!)) {
            val page = try {
                Core.bridge.sectionItems(section.id, items.size.toUInt(), PAGE.toUInt(), null)
            } catch (err: BridgeException) {
                model.messages.tryEmit(err.message.orEmpty())
                total = total ?: items.size
                return@LaunchedEffect
            }
            items.addAll(page.items)
            total = if (page.items.isEmpty()) items.size else page.total.toInt()
        }
    }

    val all = total
    if (all == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    if (all == 0) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(stringResource(R.string.empty)) }
        return
    }
    LazyVerticalGrid(
        // Clips have wide pictures, which want more room than posters.
        GridCells.Adaptive(if (section.kind == Kind.CLIP) 156.dp else 104.dp),
        Modifier.fillMaxSize().padding(padding),
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        itemsIndexed(items, key = { _, item -> item.id }) { index, item ->
            if (index >= items.size - 12 && items.size < all) {
                LaunchedEffect(items.size) { wanted = items.size + PAGE }
            }
            ItemCard(item) { model.open(Page.Details(item)) }
        }
        if (items.size < all) {
            item(span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.padding(16.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
            }
        }
    }
}

/** The library tab: the libraries of the server to choose from, and one of them. */
@Composable
fun LibraryTab(model: AppModel, padding: PaddingValues) {
    val section = model.librarySection ?: model.sections.firstOrNull()
    Column(Modifier.fillMaxSize().padding(padding)) {
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(model.sections, key = { it.id }) { one ->
                FilterChip(
                    selected = one.id == section?.id,
                    onClick = { model.librarySection = one },
                    label = { Text(one.title) },
                )
            }
        }
        if (section == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(stringResource(R.string.empty)) }
        } else {
            LibraryScreen(model, section, PaddingValues(0.dp))
        }
    }
}
