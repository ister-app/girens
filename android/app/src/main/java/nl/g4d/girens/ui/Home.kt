package nl.g4d.girens.ui

import androidx.compose.foundation.background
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
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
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
import androidx.compose.ui.unit.Dp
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
        colors = barColours(),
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
        // What is kept on this device and what plays elsewhere: a place
        // of their own, one press from the first page.
        actions = {
            // One button for all that plays elsewhere: what there is to
            // play on and what plays already. Always in this place, as the
            // guidelines of Google Cast ask.
            if (!LocalTv.current) {
                CastButton(model, page = true)
            } else if (stage.server.canRemote) {
                IconButton(onClick = { model.open(Page.Settings(SettingsPart.NowPlaying)) }) {
                    Icon(painterResource(R.drawable.ic_devices), stringResource(R.string.now_playing))
                }
            }
            if (stage.server.canDownload) {
                IconButton(onClick = { model.open(Page.Settings(SettingsPart.Downloads)) }) {
                    BadgedBox(badge = { if (model.downloading) Badge() }) {
                        Icon(painterResource(R.drawable.ic_download), stringResource(R.string.downloads))
                    }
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
    if (LocalTv.current) {
        TvHomeScreen(model, padding)
        return
    }
    val version = model.homeVersion
    val onDeck by answered("deck", version) { Core.bridge.onDeck() }
    val playlists by answered("playlists", version) { Core.bridge.playlists() }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
        item(key = "deck") {
            WideRow(stringResource(R.string.continue_watching), onDeck, Shape.WIDE, onTitle = null) { model.open(Page.Details(it)) }
        }
        items(model.sections, key = { it.id }) { section ->
            val newest by answered("newest:${section.id}:$NEWEST", version) {
                Core.bridge.sectionNewest(section.id, section.kind, NEWEST)
            }
            WideRow(section.title, newest, section.shape(), onTitle = { model.showLibrary(section) }) { model.open(Page.Details(it)) }
        }
        item(key = "playlists") {
            // A server that keeps playlists made by rules gets a button to make one.
            val makes: (@Composable () -> Unit)? = if (model.canSmartPlaylists) {
                {
                    IconButton(onClick = { model.editsSmart = SmartEditing() }) {
                        Icon(Icons.Default.Add, stringResource(R.string.smart_new))
                    }
                }
            } else {
                null
            }
            WideRow(stringResource(R.string.playlists), playlists, Shape.SQUARE, onTitle = null, action = makes) {
                model.open(Page.Details(it))
            }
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
 * A row of cards under a heading, which leads on when `onTitle`. `items` is
 * `null` while they are asked for (`shape` is then what to expect); a row
 * without any is left out, unless there is something to do in its heading
 * (`action`).
 */
@Composable
private fun WideRow(
    title: String,
    items: List<Item>?,
    shape: Shape,
    onTitle: (() -> Unit)?,
    action: (@Composable () -> Unit)? = null,
    onClick: (Item) -> Unit,
) {
    if (items != null && items.isEmpty() && action == null) return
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
            action?.invoke()
        }
        LazyRow(
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            userScrollEnabled = items != null,
        ) {
            if (items == null) {
                items(4) { Box(Modifier.width(shape.width).height(ART + CAPTION).bone(wideCorner)) }
            } else {
                items(items, key = { it.id }) { item -> TvRow(title) { WideCard(item) { onClick(item) } } }
            }
        }
    }
}

/**
 * Every card of the start page is as high as the next, like in the Ister
 * player: its picture is 190 high, and as wide as what it shows asks for.
 */
private val ART = 190.dp
private val CAPTION = 56.dp
private val wideCorner = RoundedCornerShape(24.dp)

private enum class Shape(val width: Dp) {
    /** The wide picture of a film, a series or an episode. */
    WIDE(290.dp),

    /** The cover of an album, a podcast or a playlist. */
    SQUARE(190.dp),

    /** The cover of a book or a comic, two wide to three high. */
    UPRIGHT(127.dp),
}

private fun Item.shape(): Shape = when {
    isBook() -> Shape.UPRIGHT
    isSquare() -> Shape.SQUARE
    else -> Shape.WIDE
}

/** What the cards of a library will look like, before any is there. */
private fun Section.shape(): Shape = when {
    id.startsWith("book-") -> Shape.UPRIGHT
    kind == Kind.ARTIST || kind == Kind.ALBUM || kind == Kind.TRACK -> Shape.SQUARE
    else -> Shape.WIDE
}

/**
 * An item as a card: its picture, with under it what it is called and a
 * line about it.
 */
@Composable
private fun WideCard(item: Item, onClick: () -> Unit) {
    val shape = item.shape()
    Surface(
        Modifier.width(shape.width).tvKey(item.id).tvFocus(wideCorner).clip(wideCorner).clickable(onClick = onClick),
        shape = wideCorner,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Column {
            Box(Modifier.background(MaterialTheme.colorScheme.surfaceContainerHighest)) {
                // The wide picture of a film or series; an episode or a
                // clip has a wide one of its own, the rest a cover.
                val art = item.kind == Kind.MOVIE || item.kind == Kind.SHOW || item.kind == Kind.SEASON
                Cover(item, Modifier.fillMaxWidth().height(ART), art = art, still = true)
                item.progress()?.let {
                    LinearProgressIndicator(
                        progress = { it },
                        Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(4.dp),
                    )
                }
            }
            // A narrow card has less room for its words.
            val narrow = shape == Shape.UPRIGHT
            Column(Modifier.height(CAPTION).padding(start = 10.dp, end = 10.dp, top = 6.dp)) {
                // A chapter goes by the name of its book, with its own under it.
                val book = item.parentTitle?.takeIf { item.isChapter() }
                Text(
                    book ?: item.title,
                    style = if (narrow) MaterialTheme.typography.titleSmall else MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val about = when {
                    book != null -> item.title
                    item.kind == Kind.EPISODE -> listOfNotNull(item.grandparentTitle, item.seasonEpisode).joinToString(" · ")
                    item.kind == Kind.MOVIE -> item.summary?.takeIf { it.isNotBlank() } ?: item.subtitle()
                    else -> item.subtitle()
                }
                Text(
                    about.orEmpty(),
                    style = if (narrow) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
