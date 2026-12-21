package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Section

/** What the start page shows; `null` until the server answered. */
private data class Home(
    val onDeck: List<Item>,
    val recent: List<Item>,
    val sections: List<Section>,
    val playlists: List<Item>,
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeTopBar(model: AppModel, stage: Stage.Connected) {
    var menu by remember { mutableStateOf(false) }
    TopAppBar(
        title = { Text(stage.server.name ?: stringResource(R.string.app_name)) },
        actions = {
            IconButton(onClick = { model.open(Page.Search) }) {
                Icon(Icons.Default.Search, stringResource(R.string.search))
            }
            IconButton(onClick = { menu = true }) {
                Icon(Icons.Default.MoreVert, stringResource(R.string.more))
            }
            DropdownMenu(menu, onDismissRequest = { menu = false }) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.other_server)) },
                    onClick = { menu = false; model.otherServer() },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.sign_out)) },
                    onClick = { menu = false; model.signOut() },
                )
            }
        },
    )
}

@Composable
fun HomeScreen(model: AppModel, padding: PaddingValues) {
    var home by remember { mutableStateOf<Home?>(null) }
    LaunchedEffect(model.homeVersion) {
        val bridge = Core.bridge
        suspend fun <T> or(empty: T, ask: suspend () -> T): T = try {
            ask()
        } catch (err: BridgeException) {
            empty
        }
        home = Home(
            onDeck = or(emptyList()) { bridge.onDeck() },
            recent = or(emptyList()) { bridge.recentlyAdded() },
            sections = or(home?.sections.orEmpty()) { bridge.sections() },
            playlists = or(emptyList()) { bridge.playlists() },
        )
    }
    val shown = home
    if (shown == null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        return
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item {
            ItemRow(stringResource(R.string.continue_watching), shown.onDeck) { item ->
                if (item.playable) model.play(item) else model.open(Page.Details(item))
            }
        }
        item {
            ItemRow(stringResource(R.string.recently_added), shown.recent) { model.open(Page.Details(it)) }
        }
        item { Heading(stringResource(R.string.libraries)) }
        items(shown.sections, key = { it.id }) { section ->
            ListItem(onClick = { model.open(Page.Library(section)) }) { Text(section.title) }
        }
        item {
            ItemRow(stringResource(R.string.playlists), shown.playlists) { model.open(Page.Details(it)) }
        }
    }
}
