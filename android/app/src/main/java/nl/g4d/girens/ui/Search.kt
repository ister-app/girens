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
    TextField(
        query,
        onValueChange = onChange,
        Modifier.fillMaxWidth().focusRequester(focus),
        placeholder = { Text(stringResource(R.string.search_hint)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        colors = TextFieldDefaults.colors(
            focusedContainerColor = Color.Transparent,
            unfocusedContainerColor = Color.Transparent,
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
                items(shown, key = { it.id }) { item ->
                    ItemLine(item, numbered = false) {
                        if (item.kind == Kind.TRACK) model.play(item) else model.open(Page.Details(item))
                    }
                }
            }
        }
    }
}

/** Kept by whoever shows the page, so that it survives a look at a result. */
@Composable
fun rememberQuery() = rememberSaveable { mutableStateOf("") }
