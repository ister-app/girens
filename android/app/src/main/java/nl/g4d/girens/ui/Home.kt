package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Section

/** How many of the newest items of a library the start page shows. */
private const val NEWEST = 12u

/**
 * The name of the server, which opens the menu to go to another one with.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeTopBar(model: AppModel, stage: Stage.Connected) {
    var menu by remember { mutableStateOf(false) }
    TopAppBar(
        title = {
            Box {
                Row(
                    Modifier.clip(RoundedCornerShape(8.dp)).clickable { menu = true }.padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        stage.server.name ?: stage.server.host,
                        Modifier.weight(1f, fill = false),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Icon(Icons.Default.ArrowDropDown, stringResource(R.string.servers))
                }
                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                    for (account in model.accounts) {
                        DropdownMenuItem(
                            text = { Text(account.shownName(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_server), null) },
                            trailingIcon = { if (account.active) Icon(Icons.Default.Check, stringResource(R.string.in_use)) },
                            onClick = { menu = false; model.openAccount(account) },
                        )
                    }
                    if (model.account?.kind == AccountKind.PLEX) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.servers_of_account)) },
                            onClick = { menu = false; model.otherServer() },
                        )
                    }
                    HorizontalDivider()
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.add_server)) },
                        leadingIcon = { Icon(Icons.Default.Add, null) },
                        onClick = { menu = false; model.addServer() },
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.to_servers)) },
                        onClick = { menu = false; model.toOverview() },
                    )
                }
            }
        },
    )
}

/**
 * The start page of a server: what the user is in the middle of, and of
 * each library what came last.
 */
@Composable
fun HomeScreen(model: AppModel, padding: PaddingValues) {
    val version = model.homeVersion
    val onDeck by produceState<List<Item>?>(null, version) {
        value = asked { Core.bridge.onDeck() }
    }
    val playlists by produceState<List<Item>?>(null, version) {
        value = asked { Core.bridge.playlists() }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item(key = "deck") {
            WideRow(stringResource(R.string.continue_watching), onDeck, onTitle = null) { model.open(Page.Details(it)) }
        }
        items(model.sections, key = { it.id }) { section ->
            val newest by produceState<List<Item>?>(null, section.id, version) {
                value = asked { Core.bridge.sectionNewest(section.id, section.kind, NEWEST) }
            }
            WideRow(section.title, newest, onTitle = { model.showLibrary(section) }) { model.open(Page.Details(it)) }
        }
        item(key = "playlists") {
            ItemRow(stringResource(R.string.playlists), playlists.orEmpty()) { model.open(Page.Details(it)) }
        }
    }
}

/** What the server answers; nothing when it does not. */
private suspend fun asked(ask: suspend () -> List<Item>): List<Item> = try {
    ask()
} catch (err: BridgeException) {
    emptyList()
}

/**
 * A row of wide cards under a heading, which leads on when `onTitle`.
 * `items` is `null` while they are asked for; a row without any is left out.
 */
@Composable
private fun WideRow(title: String, items: List<Item>?, onTitle: (() -> Unit)?, onClick: (Item) -> Unit) {
    if (items != null && items.isEmpty()) return
    Column {
        Row(
            Modifier
                .fillMaxWidth()
                .then(if (onTitle != null) Modifier.clickable(onClick = onTitle) else Modifier)
                .padding(start = 16.dp, end = 8.dp, top = 20.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            if (onTitle != null) {
                Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (items == null) {
                items(3) { Surface(Modifier.width(WIDE).height(206.dp), shape = wideCorner, color = MaterialTheme.colorScheme.surfaceContainer) {} }
            } else {
                items(items, key = { it.id }) { item -> WideCard(item) { onClick(item) } }
            }
        }
    }
}

private val WIDE = 248.dp
private val wideCorner = RoundedCornerShape(16.dp)

/**
 * An item as a wide card: its picture, with under it what it is called and
 * a line about it.
 */
@Composable
private fun WideCard(item: Item, onClick: () -> Unit) {
    Surface(
        Modifier.width(WIDE).clip(wideCorner).clickable(onClick = onClick),
        shape = wideCorner,
        color = MaterialTheme.colorScheme.surfaceContainer,
    ) {
        Column {
            Box {
                // The wide picture of a film or series; an episode or a
                // clip has a wide one of its own, music a square cover.
                val art = item.kind == Kind.MOVIE || item.kind == Kind.SHOW || item.kind == Kind.SEASON
                Cover(item, Modifier.fillMaxWidth().aspectRatio(16f / 9f), art = art)
                item.progress()?.let {
                    LinearProgressIndicator(
                        progress = { it },
                        Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(3.dp),
                    )
                }
            }
            val episode = item.kind == Kind.EPISODE
            Column(Modifier.padding(horizontal = 12.dp, vertical = 10.dp)) {
                Text(
                    if (episode) item.grandparentTitle ?: item.title else item.title,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val about = when {
                    episode -> listOfNotNull(item.seasonEpisode, item.title).joinToString(" · ")
                    item.kind == Kind.MOVIE || item.kind == Kind.SHOW -> item.summary?.takeIf { it.isNotBlank() } ?: item.subtitle()
                    else -> item.subtitle()
                }
                Text(
                    about.orEmpty(),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
