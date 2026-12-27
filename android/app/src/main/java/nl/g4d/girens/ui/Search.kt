package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.FilterChip
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

/** The field in the bar at the top of the search page. */
@Composable
fun SearchField(query: String, onChange: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    // The keyboard comes for an empty field only: coming back from a result
    // is for looking at the others.
    LaunchedEffect(Unit) { if (query.isEmpty()) focus.requestFocus() }
    val container = MaterialTheme.colorScheme.surfaceContainerHigh
    // A field keeps left and right for moving within its text: with nothing
    // in it, left is the way of the remote of a television to the tabs.
    val manager = LocalFocusManager.current
    val leaves = if (LocalTv.current) {
        Modifier.onPreviewKeyEvent {
            query.isEmpty() && it.key == Key.DirectionLeft && it.type == KeyEventType.KeyDown && manager.moveFocus(FocusDirection.Left)
        }
    } else {
        Modifier
    }
    TextField(
        query,
        onValueChange = onChange,
        Modifier.fillMaxWidth().padding(end = 16.dp).focusRequester(focus).then(leaves),
        placeholder = { Text(stringResource(R.string.search_hint)) },
        leadingIcon = { Icon(Icons.Default.Search, contentDescription = null) },
        trailingIcon = {
            if (query.isNotEmpty()) {
                IconButton(onClick = { onChange("") }) { Icon(Icons.Default.Clear, stringResource(R.string.clear_search)) }
            }
        },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        // A field of its own, rounded as the bar of tabs is.
        shape = CircleShape,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = container,
            unfocusedContainerColor = container,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
        ),
    )
}

@Composable
fun SearchScreen(model: AppModel, query: String, padding: PaddingValues) {
    val section = model.searchSection
    var found by remember { mutableStateOf<List<Item>?>(emptyList()) }
    var searching by remember { mutableStateOf(false) }
    LaunchedEffect(query, section?.id) {
        val text = query.trim()
        if (text.length < 2) {
            found = emptyList()
            searching = false
            return@LaunchedEffect
        }
        searching = true
        // Not for every letter that is typed.
        delay(300)
        found = try {
            Core.bridge.searchAll(text, section?.id, 48u)
        } catch (err: BridgeException) {
            emptyList()
        }.distinctBy { it.id }.ifEmpty { null }
        searching = false
    }
    val shown = found
    val groups = remember(shown) { grouped(shown.orEmpty()) }
    Column(Modifier.fillMaxSize().padding(padding)) {
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            item(key = "") {
                FilterChip(
                    selected = section == null,
                    onClick = { model.searchSection = null },
                    label = { Text(stringResource(R.string.all_libraries)) },
                )
            }
            items(model.sections, key = { it.id }) { one ->
                FilterChip(
                    selected = one.id == section?.id,
                    onClick = { model.searchSection = one },
                    label = { Text(one.title) },
                )
            }
        }
        if (searching && shown.isNullOrEmpty()) {
            SkeletonLines(8)
        } else if (shown == null) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.nothing_found))
            }
        } else {
            LazyColumn(Modifier.fillMaxSize()) {
                for ((kind, title, items) in groups) {
                    item(key = kind, contentType = "heading") { Heading(stringResource(title)) }
                    items(items, key = { it.id }, contentType = { "line" }) { item ->
                        ItemLine(item, numbered = false) {
                            if (item.kind == Kind.TRACK) model.play(item) else model.open(Page.Details(item))
                        }
                    }
                }
            }
        }
    }
}

/** The kinds in the order the page shows them in, each with what it is called. */
private val names = listOf(
    Kind.MOVIE to R.string.movies,
    Kind.SHOW to R.string.shows,
    Kind.EPISODE to R.string.episodes,
    Kind.ARTIST to R.string.artists,
    Kind.ALBUM to R.string.albums,
    Kind.TRACK to R.string.tracks,
    Kind.PLAYLIST to R.string.playlists,
    Kind.CLIP to R.string.videos,
    Kind.SEASON to R.string.seasons,
    Kind.OTHER to R.string.more,
)

/** What was found kind by kind, as the page in the browser has it; a kind without a name of its own is under "More". */
private fun grouped(found: List<Item>): List<Triple<Kind, Int, List<Item>>> {
    val by = found.groupBy { item -> if (names.any { it.first == item.kind }) item.kind else Kind.OTHER }
    return names.mapNotNull { (kind, title) -> by[kind]?.let { Triple(kind, title, it) } }
}

/** Kept by whoever shows the page, so that it survives a look at a result. */
@Composable
fun rememberQuery() = rememberSaveable { mutableStateOf("") }
