package nl.g4d.girens.ui

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.runtime.key
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import nl.g4d.girens.Core
import android.app.Activity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.compose.material3.AlertDialog
import androidx.compose.material.icons.filled.Add
import nl.g4d.girens.R
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.ArtistDiscover
import nl.g4d.girens.core.ArtistList
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Credit
import nl.g4d.girens.core.CastMember
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Start
import java.util.Locale
import kotlin.math.roundToInt

/** What the server answers; nothing when it does not or cannot. */
private suspend fun <T> asked(ask: suspend () -> List<T>): List<T> = try {
    ask()
} catch (err: BridgeException) {
    emptyList()
}

/**
 * An item with what belongs to it: the seasons and episodes of a series,
 * the tracks of an album, who is in a film.
 */
@Composable
fun DetailsScreen(model: AppModel, opened: Item, padding: PaddingValues) {
    // What a list knows of an item is less than the server tells of it alone.
    var item by remember(opened.id) { mutableStateOf(Answers.get<Item>("item:${opened.id}") ?: opened) }
    LaunchedEffect(opened.id, model.homeVersion) {
        if (opened.kind == Kind.PLAYLIST) return@LaunchedEffect
        try {
            item = Core.bridge.item(opened.id).also { Answers.put("item:${opened.id}", it) }
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
        }
    }
    when (item.kind) {
        // A Plex server calls an album of photos a photo too. These have no
        // picture to run under the bar: it stands above them.
        Kind.PHOTO -> Box {
            val direction = LocalLayoutDirection.current
            val below = PaddingValues(
                start = padding.calculateStartPadding(direction),
                top = padding.calculateTopPadding() + BarHeight,
                end = padding.calculateEndPadding(direction),
                bottom = padding.calculateBottomPadding(),
            )
            if (item.photoAlbum) PhotoAlbumScreen(model, item, below) else PlexPhotoScreen(item, below)
            DetailsBar(model, item.title, padding.calculateTopPadding()) { 1f }
        }
        Kind.ALBUM, Kind.ARTIST, Kind.PLAYLIST -> MusicDetails(model, item, padding)
        else -> VideoDetails(model, item, padding)
    }
}

/** How high the bar over a page of details is, below the bar of the system. */
private val BarHeight = 64.dp

/**
 * The bar over a page whose picture runs to the top of the screen: the way
 * back on the picture, and once that has scrolled away (`solid` towards 1)
 * a bar of the page's colour with the title.
 */
@Composable
private fun DetailsBar(model: AppModel, title: String, top: Dp, solid: () -> Float) {
    val shown = solid()
    val clear = shown < 0.5f
    // On the picture the clock and the like of the system are white too,
    // unless something else covers the page.
    val covered = model.playerOpen || model.viewer != null || model.reading != null
    val view = LocalView.current
    val dark = isSystemInDarkTheme()
    val white = clear && !covered
    DisposableEffect(white, dark) {
        val bars = (view.context as? Activity)?.window?.let { WindowCompat.getInsetsController(it, view) }
        bars?.isAppearanceLightStatusBars = !white && !dark
        onDispose { bars?.isAppearanceLightStatusBars = !dark }
    }
    Row(
        Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surface.copy(alpha = shown))
            .padding(top = top)
            .height(BarHeight)
            .padding(horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // The remote of a television has a button to go back with, and
        // would not find its way down from one that lies on the page.
        if (!LocalTv.current) IconButton(
            onClick = { model.back() },
            colors = if (clear) {
                IconButtonDefaults.iconButtonColors(containerColor = Color.Black.copy(alpha = 0.4f), contentColor = Color.White)
            } else {
                IconButtonDefaults.iconButtonColors()
            },
        ) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
        }
        Text(
            title,
            // The name comes last: until then the page still shows it itself.
            Modifier.padding(start = 8.dp, end = 16.dp).alpha(((shown - 0.6f) / 0.4f).coerceIn(0f, 1f)),
            style = MaterialTheme.typography.titleLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * How far the bar has become solid (0 to 1), from where the list is: it does
 * over the last of the head of the page that is still to be seen under it.
 */
private fun solid(index: Int, offset: Int, head: Int?, bar: Float): Float {
    if (index > 0) return 1f
    if (head == null) return 0f
    val from = (head - 2 * bar).coerceAtLeast(0f)
    return ((offset - from) / bar).coerceIn(0f, 1f)
}

/** The stars the user gives an item; pressing the ones given takes them back. */
@Composable
fun RatingStars(model: AppModel, item: Item, modifier: Modifier = Modifier, light: Boolean = false) {
    // Shown at once, and put right by the server when it refuses.
    var given by remember(item.id, item.userRating) { mutableStateOf(((item.userRating ?: 0f) / 2f).toInt()) }
    Row(modifier) {
        // Each told apart, for the remote of a television to come back to the one it left.
        for (star in 1..5) key(star) {
            val description = stringResource(R.string.rate_stars, star)
            Icon(
                Icons.Default.Star,
                description,
                Modifier
                    .tvKey("star-$star")
                    .clip(CircleShape)
                    .clickable {
                        val stars = if (given == star) 0 else star
                        given = stars
                        model.act {
                            Core.bridge.rate(item.id, stars * 2f)
                            model.changed()
                        }
                    }
                    .padding(4.dp)
                    .size(26.dp),
                // On a dark picture (`light`) the stars are yellow on white.
                tint = when {
                    star > given -> if (light) Color.White.copy(alpha = 0.35f) else MaterialTheme.colorScheme.outlineVariant
                    light -> MaterialTheme.colorScheme.primaryContainer
                    else -> MaterialTheme.colorScheme.primary
                },
            )
        }
    }
}

/** Whether the user can rate this kind of item. */
internal fun Item.rates() = kind in setOf(Kind.MOVIE, Kind.SHOW, Kind.EPISODE, Kind.ALBUM, Kind.TRACK)

@Composable
internal fun Summary(item: Item, modifier: Modifier = Modifier) {
    val text = item.summary?.takeIf { it.isNotBlank() } ?: return
    var whole by rememberSaveable(item.id) { mutableStateOf(false) }
    Column(modifier) {
        Text(
            text,
            Modifier.clickable { whole = !whole },
            style = MaterialTheme.typography.bodyMedium,
            maxLines = if (whole) Int.MAX_VALUE else 4,
            overflow = TextOverflow.Ellipsis,
        )
        if (text.length > 240) {
            TextButton(onClick = { whole = !whole }, contentPadding = PaddingValues(0.dp)) {
                Text(stringResource(if (whole) R.string.less else R.string.more))
            }
        }
    }
}

/** The buttons to play an item with, and what else can be done with it. */
@Composable
internal fun Actions(model: AppModel, item: Item, modifier: Modifier = Modifier, main: Modifier = Modifier) {
    var menu by remember { mutableStateOf(false) }
    var elsewhere by remember { mutableStateOf(false) }
    var howMany by remember { mutableStateOf(false) }
    // How good the copy of a video is to be, and of how many episodes it is asked.
    var howGood by remember { mutableStateOf(false) }
    var next by remember { mutableStateOf<Int?>(null) }
    if (howGood) {
        AlertDialog(
            onDismissRequest = { howGood = false },
            title = { Text(stringResource(R.string.keep_quality)) },
            confirmButton = { TextButton(onClick = { howGood = false }) { Text(stringResource(R.string.cancel)) } },
            text = {
                Column {
                    Text(stringResource(R.string.keep_quality_about), Modifier.padding(bottom = 8.dp))
                    for (quality in KeepQuality.all) {
                        Text(
                            quality.height?.let { stringResource(R.string.quality_height, it.toInt()) }
                                ?: stringResource(R.string.quality_original),
                            Modifier
                                .fillMaxWidth()
                                .clickable { howGood = false; model.keep(item, true, next = next, quality = quality) }
                                .padding(vertical = 12.dp),
                        )
                    }
                }
            },
        )
    }
    if (howMany) {
        AlertDialog(
            onDismissRequest = { howMany = false },
            title = { Text(stringResource(R.string.keep_how_many)) },
            confirmButton = { TextButton(onClick = { howMany = false }) { Text(stringResource(R.string.cancel)) } },
            text = {
                Column {
                    Text(stringResource(R.string.keep_how_many_about), Modifier.padding(bottom = 8.dp))
                    for (count in keepCounts) {
                        Text(
                            pluralStringResource(R.plurals.keep_next_episodes, count, count),
                            Modifier.fillMaxWidth().clickable { howMany = false; next = count; howGood = true }.padding(vertical = 12.dp),
                        )
                    }
                    Text(
                        stringResource(R.string.keep_all_episodes),
                        Modifier.fillMaxWidth().clickable { howMany = false; next = null; howGood = true }.padding(vertical = 12.dp),
                    )
                }
            },
        )
    }
    var deletes by remember { mutableStateOf(false) }
    if (deletes) {
        ConfirmDialog(
            stringResource(R.string.delete_playlist),
            stringResource(R.string.delete_playlist_confirm, item.title),
            stringResource(R.string.delete),
            onClose = { deletes = false },
        ) {
            model.change { Core.bridge.deletePlaylist(item.id) }
            model.back()
        }
    }
    var renames by remember { mutableStateOf(false) }
    if (renames) {
        NameDialog(
            title = stringResource(R.string.rename),
            initial = item.title,
            done = stringResource(R.string.rename),
            onClose = { renames = false },
            label = stringResource(R.string.playlist_name),
        ) { name ->
            renames = false
            model.change {
                Core.bridge.renamePlaylist(item.id, name)
                model.renamed(item, name)
            }
        }
    }
    // Who runs the server may have it stop following a podcast.
    var unfollows by remember { mutableStateOf(false) }
    val admin by produceState(false, item.id) {
        value = model.account?.kind == AccountKind.ISTER && try {
            Core.bridge.isAdmin()
        } catch (err: BridgeException) {
            false
        }
    }
    val started = stringResource(R.string.admin_started)
    // Whether the server can be asked about the file of the item.
    val diagnostics by produceState(false, admin) {
        value = admin && try {
            Core.bridge.hasDiagnostics()
        } catch (err: BridgeException) {
            false
        }
    }
    if (unfollows) {
        ConfirmDialog(
            stringResource(R.string.unfollow_podcast),
            stringResource(R.string.unfollow_podcast_about, item.title),
            stringResource(R.string.unfollow_podcast),
            onClose = { unfollows = false },
        ) {
            unfollows = false
            model.act {
                Core.bridge.unfollowPodcast(item.id)
                model.refreshLibrary()
                model.changed()
                model.back()
            }
        }
    }
    // Whether the user keeps this item on the device.
    val kept by produceState<Boolean?>(null, item.id, model.downloadsVersion) {
        value = try {
            Core.bridge.kept().any { it.id == item.id }
        } catch (err: BridgeException) {
            null
        }
    }
    if (elsewhere) {
        DeviceDialog(model, stringResource(R.string.play_on), onClose = { elsewhere = false }) { device ->
            model.act { Core.bridge.playOn(device.id, item.id) }
        }
    }
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        val resumes = item.playable && item.viewOffsetMs > 0u
        MainButton(onClick = { model.play(item, start = if (resumes) Start.Resume else Start.Ask) }, Modifier.weight(1f).then(main)) {
            Icon(painterResource(R.drawable.ic_play), contentDescription = null, Modifier.size(18.dp))
            Spacer(Modifier.width(6.dp))
            Text(
                if (resumes) stringResource(R.string.resume_from, clock(item.viewOffsetMs.toLong()))
                else stringResource(R.string.play),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (!item.playable) {
            FilledTonalButton(onClick = { model.play(item, shuffle = true) }, Modifier.weight(1f).tvKey("shuffle")) {
                Icon(painterResource(R.drawable.ic_shuffle), contentDescription = null, Modifier.size(18.dp))
                Spacer(Modifier.width(6.dp))
                Text(stringResource(R.string.shuffle), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        Box {
            IconButton(onClick = { menu = true }, Modifier.tvKey("more")) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
            DropdownMenu(menu, onDismissRequest = { menu = false }) {
                if (resumes) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.from_beginning)) },
                        onClick = { menu = false; model.play(item, start = Start.Beginning) },
                    )
                }
                QueueChoices(model, item) { menu = false }
                if (item.kind == Kind.PLAYLIST && !item.smart) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.rename)) },
                        onClick = { menu = false; renames = true },
                    )
                }
                // The rules of a playlist that fills itself, where the server lets them be changed.
                if (item.kind == Kind.PLAYLIST && item.smart && model.canSmartPlaylists) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.edit)) },
                        onClick = { menu = false; model.editSmart(item) },
                    )
                }
                if (item.kind == Kind.PLAYLIST) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.delete_playlist)) },
                        onClick = { menu = false; deletes = true },
                    )
                }
                if (model.canDownload && item.kind != Kind.PLAYLIST && item.kind != Kind.ARTIST) {
                    val kept = kept == true
                    DropdownMenuItem(
                        text = { Text(stringResource(if (kept) R.string.stop_keeping else R.string.keep_offline)) },
                        onClick = {
                            menu = false
                            // Of a series a few episodes are enough for most.
                            when {
                                kept -> model.keep(item, false)
                                item.kind == Kind.SHOW || item.kind == Kind.SEASON -> howMany = true
                                item.kind == Kind.MOVIE || item.kind == Kind.EPISODE || item.kind == Kind.CLIP -> {
                                    next = null
                                    howGood = true
                                }
                                else -> model.keep(item, true)
                            }
                        },
                    )
                }
                if (item.playable && model.remote?.devices.orEmpty().any { !it.own && it.online }) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.play_on)) },
                        onClick = { menu = false; elsewhere = true },
                    )
                }
                if (model.keepsHistory(item)) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.play_history)) },
                        onClick = { menu = false; model.showsHistory = item },
                    )
                }
                if (admin && Core.bridge.hasArtwork(item.id)) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.choose_artwork)) },
                        onClick = { menu = false; model.choosesArtwork = item },
                    )
                }
                if (admin && Core.bridge.hasRefresh(item.id)) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.refresh_item)) },
                        onClick = {
                            menu = false
                            model.act {
                                Core.bridge.refreshItem(item.id)
                                model.messages.tryEmit(started)
                            }
                        },
                    )
                }
                if (diagnostics && Core.bridge.hasServerFiles(item.id)) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.file_on_server)) },
                        onClick = { menu = false; model.open(Page.FileOnServer(item.id)) },
                    )
                }
                // Only a podcast asked for alone says in which order its episodes come.
                val newest = item.newestFirst
                if (newest != null && item.id.startsWith("podcast-")) {
                    DropdownMenuItem(
                        text = { Text(stringResource(if (newest) R.string.oldest_episodes_first else R.string.newest_episodes_first)) },
                        onClick = {
                            menu = false
                            model.change { Core.bridge.setPodcastOrder(item.id, !newest) }
                        },
                    )
                }
                if (admin && item.id.startsWith("podcast-")) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.unfollow_podcast)) },
                        onClick = { menu = false; unfollows = true },
                    )
                }
                if (item.isVideo() || item.kind == Kind.SHOW || item.kind == Kind.SEASON) {
                    DropdownMenuItem(
                        text = { Text(stringResource(if (item.watched) R.string.mark_unwatched else R.string.mark_watched)) },
                        onClick = {
                            menu = false
                            model.act {
                                if (item.watched) Core.bridge.markUnwatched(item.id) else Core.bridge.markWatched(item.id)
                                model.changed()
                            }
                        },
                    )
                }
            }
        }
    }
}

/** The two ways to put an item in the queue, as lines of a menu. */
@Composable
private fun QueueChoices(model: AppModel, item: Item, done: () -> Unit) {
    if (item.kind == Kind.PLAYLIST) return
    DropdownMenuItem(
        text = { Text(stringResource(R.string.play_next)) },
        onClick = { done(); model.act { Core.bridge.enqueue(item.id, true) } },
    )
    DropdownMenuItem(
        text = { Text(stringResource(R.string.add_to_queue)) },
        onClick = { done(); model.act { Core.bridge.enqueue(item.id, false) } },
    )
    // Something plays elsewhere: its queue can take this too.
    if (item.playable && model.remote?.sessions.orEmpty().any { !it.own }) {
        DropdownMenuItem(
            text = { Text(stringResource(R.string.add_to_session)) },
            onClick = { done(); model.addsToSession = item },
        )
    }
    if (item.kind == Kind.TRACK || item.kind == Kind.MOVIE || item.kind == Kind.EPISODE) {
        DropdownMenuItem(
            text = { Text(stringResource(R.string.add_to_playlist)) },
            onClick = { done(); model.picksPlaylist = item },
        )
    }
}

/** The playlists there are, to add an item to one of; or a new one. */
@Composable
fun PlaylistPicker(model: AppModel, item: Item) {
    val close = { model.picksPlaylist = null }
    val playlists by produceState(emptyList<Item>(), item.id) {
        // Sound goes with sound and video with video.
        val sound = item.kind == Kind.TRACK
        value = asked { Core.bridge.playlists() }.filter { it.playlistKind == null || (it.playlistKind == "audio") == sound }
    }
    var makes by remember { mutableStateOf(false) }
    val added = stringResource(R.string.added_to_playlist)
    if (makes) {
        NameDialog(
            stringResource(R.string.new_playlist),
            "",
            stringResource(R.string.create),
            onClose = close,
            label = stringResource(R.string.playlist_name),
        ) { name ->
            model.change {
                Core.bridge.createPlaylist(name, item.id)
                model.messages.tryEmit(added)
            }
        }
        return
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(stringResource(R.string.add_to_playlist)) },
        confirmButton = { TextButton(onClick = close) { Text(stringResource(R.string.cancel)) } },
        text = {
            LazyColumn {
                item {
                    Row(Modifier.fillMaxWidth().clickable { makes = true }.padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Default.Add, null)
                        Spacer(Modifier.width(12.dp))
                        Text(stringResource(R.string.new_playlist))
                    }
                }
                items(playlists, key = { it.id }) { playlist ->
                    Text(
                        playlist.title,
                        Modifier
                            .fillMaxWidth()
                            .clickable {
                                close()
                                model.change {
                                    Core.bridge.addToPlaylist(playlist.id, item.id)
                                    model.messages.tryEmit(added)
                                }
                            }
                            .padding(vertical = 12.dp),
                    )
                }
            }
        },
    )
}

/** The menu at the end of a line of a list. */
@Composable
fun LineMenu(
    model: AppModel,
    item: Item,
    playlist: Item? = null,
    onUp: (() -> Unit)? = null,
    onDown: (() -> Unit)? = null,
) {
    var menu by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
        DropdownMenu(menu, onDismissRequest = { menu = false }) {
            QueueChoices(model, item) { menu = false }
            if (model.keepsHistory(item)) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.play_history)) },
                    onClick = { menu = false; model.showsHistory = item },
                )
            }
            if (onUp != null) {
                DropdownMenuItem(text = { Text(stringResource(R.string.move_up)) }, onClick = { menu = false; onUp() })
            }
            if (onDown != null) {
                DropdownMenuItem(text = { Text(stringResource(R.string.move_down)) }, onClick = { menu = false; onDown() })
            }
            val entry = item.playlistEntry
            if (playlist != null && entry != null) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.remove_from_playlist)) },
                    onClick = {
                        menu = false
                        model.change { Core.bridge.removeFromPlaylist(playlist.id, entry) }
                    },
                )
            }
        }
    }
}

/** The place of the episodes of a season. */
@Composable
internal fun LoadingEpisodes() {
    SkeletonLines(4, ratio = 16f / 9f)
}

/**
 * A film, a series, a season, an episode or a clip: its wide picture with
 * the button to play it, then what it is, who is in it and what is like it.
 */
@Composable
private fun VideoDetails(model: AppModel, item: Item, padding: PaddingValues) {
    if (LocalTv.current) {
        TvVideoDetails(model, item, padding)
        return
    }
    val holds = item.kind == Kind.SHOW || item.kind == Kind.SEASON
    val version = model.homeVersion
    val children by answered("children:${item.id}", item.id, version) {
        if (holds) Core.bridge.children(item.id) else emptyList()
    }
    val castAnswer by answered("cast:${item.id}", item.id) { Core.bridge.cast(item.id) }
    val cast = castAnswer.orEmpty()
    val relatedAnswer by answered("related:${item.id}", item.id) {
        if (item.kind == Kind.SHOW || item.kind == Kind.MOVIE) Core.bridge.related(item.id, 12u) else emptyList()
    }
    val related = relatedAnswer.orEmpty()
    // The season whose episodes show: the first that is not watched through.
    var chosen by rememberSaveable(item.id) { mutableStateOf<String?>(null) }
    val seasons = children.orEmpty().takeIf { item.kind == Kind.SHOW }.orEmpty()
    val season = seasons.firstOrNull { it.id == chosen }
        ?: seasons.firstOrNull { (it.viewedLeafCount ?: 0u) < (it.leafCount ?: 1u) }
        ?: seasons.firstOrNull()
    val episodes by answered(season?.let { "children:${it.id}" }, season?.id, version) {
        Core.bridge.children(season!!.id)
    }

    val top = padding.calculateTopPadding()
    val direction = LocalLayoutDirection.current
    val list = rememberLazyListState()
    val bar = with(LocalDensity.current) { (top + BarHeight).toPx() }
    val solid by remember(bar) {
        derivedStateOf {
            val head = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == 0 }?.size
            solid(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset, head, bar)
        }
    }
    Box {
    LazyColumn(
        Modifier.fillMaxSize(),
        list,
        contentPadding = PaddingValues(
            start = padding.calculateStartPadding(direction),
            end = padding.calculateEndPadding(direction),
            bottom = padding.calculateBottomPadding(),
        ),
    ) {
        item(key = "hero") { Hero(model, item) }
        item(key = "about") {
            Column(Modifier.padding(horizontal = 16.dp).padding(bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val facts = listOfNotNull(
                    item.subtitle().takeIf { item.kind == Kind.EPISODE || item.kind == Kind.SEASON },
                    item.durationMs?.takeIf { item.isVideo() }?.let { minutes(it.toLong()) },
                    item.contentRating?.takeIf { it.isNotBlank() },
                    // What people think of it, out of ten.
                    item.audienceRating?.takeIf { it > 0f }?.let { "★ " + "%.1f".format(Locale.ROOT, it) },
                    item.genres.take(3).joinToString(", ").ifEmpty { null },
                    item.studio?.takeIf { it.isNotBlank() },
                    item.status?.takeIf { it.isNotBlank() },
                    stringResource(R.string.watched).takeIf { item.watched },
                ).joinToString(" · ")
                if (facts.isNotEmpty()) {
                    Text(facts, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                item.progress()?.let {
                    LinearProgressIndicator(
                        progress = { it },
                        Modifier.fillMaxWidth().padding(top = 4.dp).height(4.dp).clip(CircleShape),
                    )
                }
                Actions(model, item, Modifier.fillMaxWidth().padding(top = 4.dp))
                if (item.rates()) RatingStars(model, item, Modifier.offset(x = (-4).dp))
                PlayChoices(model, item, Modifier.fillMaxWidth())
                Summary(item)
            }
        }
        if (item.kind == Kind.SHOW) {
            if (children == null) {
                item(key = "loading") {
                    Column {
                        Heading(stringResource(R.string.seasons))
                        // The seasons to choose from, as high as they are.
                        Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            repeat(3) { TextBone(84.dp, 32.dp) }
                        }
                        LoadingEpisodes()
                    }
                }
            }
            if (seasons.isNotEmpty()) {
                item(key = "seasons") {
                    Column {
                        Heading(stringResource(R.string.seasons))
                        SeasonPicker(seasons, season) { chosen = it.id }
                    }
                }
                val shown = episodes
                if (shown == null) {
                    item(key = "episodes") { LoadingEpisodes() }
                } else {
                    items(shown, key = { it.id }, contentType = { "episode" }) { episode ->
                        ItemLine(episode, numbered = false, menu = { LineMenu(model, episode) }) {
                            model.open(Page.Details(episode))
                        }
                    }
                }
            }
        } else if (item.kind == Kind.SEASON) {
            val shown = children
            if (shown == null) {
                item(key = "loading") { LoadingEpisodes() }
            } else {
                items(shown, key = { it.id }, contentType = { "episode" }) { episode ->
                    ItemLine(episode, numbered = false, menu = { LineMenu(model, episode) }) {
                        model.open(Page.Details(episode))
                    }
                }
            }
        }
        if (cast.isNotEmpty()) {
            item(key = "cast") {
                Column {
                    Heading(stringResource(R.string.cast))
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(cast, key = { it.id + it.role }) { member ->
                            CastCard(member) { model.open(Page.Details(member.page)) }
                        }
                    }
                }
            }
        }
        item(key = "related") {
            ItemRow(stringResource(R.string.related), related) { model.open(Page.Details(it)) }
        }
        item(key = "end") { Spacer(Modifier.height(16.dp)) }
    }
    DetailsBar(model, item.title, top) { solid }
    }
}

/** From how many seasons they are chosen from a list. */
private const val MANY_SEASONS = 6

/**
 * Chooses the season whose episodes show. A few stand side by side; many
 * make way for a list to pick from, with an arrow to the season before and
 * the one after, so that nothing has to be scrolled sideways.
 */
@Composable
internal fun SeasonPicker(seasons: List<Item>, chosen: Item?, choose: (Item) -> Unit) {
    if (seasons.size <= MANY_SEASONS) {
        // The remote of a television comes among them at the one that shows.
        val current = remember { FocusRequester() }
        LazyRow(
            Modifier.tvEnter(current, ends = true),
            contentPadding = PaddingValues(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(seasons, key = { it.id }) { one ->
                FilterChip(
                    selected = one.id == chosen?.id,
                    onClick = { choose(one) },
                    label = { Text(one.title) },
                    modifier = if (one.id == chosen?.id) Modifier.focusRequester(current) else Modifier,
                )
            }
        }
        return
    }
    val at = seasons.indexOfFirst { it.id == chosen?.id }
    var list by remember { mutableStateOf(false) }
    Row(Modifier.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = { seasons.getOrNull(at - 1)?.let(choose) }, enabled = at > 0) {
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowLeft, stringResource(R.string.previous))
        }
        Box {
            FilterChip(
                selected = true,
                onClick = { list = true },
                label = { Text("${chosen?.title.orEmpty()}  ${at + 1} / ${seasons.size}") },
                trailingIcon = { Icon(Icons.Default.ArrowDropDown, contentDescription = null) },
            )
            DropdownMenu(list, onDismissRequest = { list = false }) {
                for (one in seasons) {
                    val seen = one.leafCount != null && one.viewedLeafCount == one.leafCount
                    DropdownMenuItem(
                        text = {
                            Text(
                                one.title,
                                color = if (one.id == chosen?.id) MaterialTheme.colorScheme.primary else Color.Unspecified,
                            )
                        },
                        trailingIcon = {
                            if (seen) Icon(painterResource(R.drawable.ic_check_circle), null, Modifier.size(18.dp))
                        },
                        onClick = {
                            list = false
                            choose(one)
                        },
                    )
                }
            }
        }
        IconButton(onClick = { seasons.getOrNull(at + 1)?.let(choose) }, enabled = at < seasons.size - 1) {
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, stringResource(R.string.next))
        }
    }
}

/**
 * The wide picture of an item, from the top of the screen and running out
 * into the page, with the button that plays it and its name on it.
 */
@Composable
private fun Hero(model: AppModel, item: Item) {
    // Higher than the picture is wide for, so that it has room under the bar
    // of the system; on a wide screen no more than leaves the page in view.
    val height = (LocalConfiguration.current.screenWidthDp.dp * 0.75f).coerceIn(240.dp, 400.dp)
    Box(Modifier.fillMaxWidth().height(height), contentAlignment = Alignment.Center) {
        // An episode and a clip have a wide picture of their own.
        val own = item.kind == Kind.EPISODE || item.kind == Kind.CLIP
        Cover(item, Modifier.matchParentSize(), art = !own, still = true)
        // Darker at the top, where the way back and the clock are, and into
        // the colour of the page at the bottom, where the name is.
        val page = MaterialTheme.colorScheme.surface
        Box(
            Modifier.matchParentSize().background(
                Brush.verticalGradient(
                    0f to Color.Black.copy(alpha = 0.4f),
                    0.3f to Color.Transparent,
                    0.45f to Color.Transparent,
                    0.82f to page.copy(alpha = 0.88f),
                    1f to page,
                ),
            ),
        )
        if (item.playable) {
            val resumes = item.viewOffsetMs > 0u
            Surface(
                Modifier.size(64.dp).clip(CircleShape).clickable {
                    model.play(item, start = if (resumes) Start.Resume else Start.Ask)
                },
                shape = CircleShape,
                color = MaterialTheme.colorScheme.primaryContainer,
                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                shadowElevation = 6.dp,
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_play), stringResource(R.string.play), Modifier.size(34.dp))
                }
            }
        }
        val year = item.year?.takeIf { item.kind != Kind.EPISODE }?.let { " ($it)" }.orEmpty()
        Text(
            item.title + year,
            Modifier.align(Alignment.BottomStart).padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
            style = MaterialTheme.typography.headlineMedium,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun CastCard(member: CastMember, onClick: () -> Unit) {
    Column(
        Modifier.width(88.dp).tvKey(member.id + member.role).tvCard(RoundedCornerShape(12.dp)).clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Picture(member.id, member.thumb, Modifier.size(72.dp).clip(CircleShape))
        Text(
            member.name,
            Modifier.padding(top = 6.dp),
            style = MaterialTheme.typography.bodySmall,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
        )
        member.role?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/**
 * An album, an artist or a playlist: its cover before a blur of itself,
 * the buttons to play it, and its tracks or albums.
 */
@Composable
private fun MusicDetails(model: AppModel, item: Item, padding: PaddingValues) {
    val version = model.homeVersion
    // A playlist and a podcast can be long: they are as long as they are
    // from the start, and what is on a place is fetched when it is in view.
    val long = item.kind == Kind.PLAYLIST || item.id.startsWith("podcast-")
    val listed = if (!long) null else listed("children:${item.id}", version, size = 100) { offset, size ->
        val page = if (item.kind == Kind.PLAYLIST) Core.bridge.playlistItems(item.id, offset, size) else Core.bridge.childrenPage(item.id, offset, size)
        Answered(page.items, page.total.toInt())
    }
    val children by answered("children:${item.id}".takeIf { !long }, item.id, version) { Core.bridge.children(item.id) }
    val held = children
    val heading = stringResource(
        when {
            item.id.startsWith("book-") -> R.string.chapters
            item.id.startsWith("podcast-") -> R.string.podcast_episodes
            else -> R.string.tracks
        },
    )
    // Of an artist: tracks the user played and rated and the newest ones,
    // and the albums of others the artist is on. The page is as good
    // without them, so a failure is not told.
    val ofArtist by produceState<ArtistDiscover?>(null, item.id, version) {
        if (item.kind == Kind.ARTIST) {
            try {
                value = Core.bridge.artistDiscover(item.id, 12u)
            } catch (err: BridgeException) {
                // What was shown stays.
            }
        }
    }
    // An episode the server was asked to fetch may be there when the user comes back.
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (item.id.startsWith("podcast-")) model.fetchedSince()
    }
    val top = padding.calculateTopPadding()
    val grid = rememberLazyGridState()
    val bar = with(LocalDensity.current) { (top + BarHeight).toPx() }
    val solid by remember(bar) {
        derivedStateOf {
            val head = grid.layoutInfo.visibleItemsInfo.firstOrNull { it.index == 0 }?.size?.height
            solid(grid.firstVisibleItemIndex, grid.firstVisibleItemScrollOffset, head, bar)
        }
    }
    // On a television the head stands beside the list, over the colours of the cover.
    val tv = LocalTv.current
    if (tv) TvPinned(item, head = 0.45f, rows = 0.45f) { false }
    // What comes later goes in above what is there: the list stays at its
    // beginning then, unless it was moved. Elsewhere the head holds it there.
    if (tv) {
        var moved by remember(item.id) { mutableStateOf(false) }
        if (grid.isScrollInProgress) moved = true
        LaunchedEffect(ofArtist, held, listed?.total) { if (!moved) grid.scrollToItem(0) }
    }
    Row {
    // Where the remote of a television goes from the list to what stands beside it.
    val play = remember { FocusRequester() }
    if (tv) TvMusicSide(model, item, play, Modifier.width(340.dp).padding(top = top + 8.dp))
    Box(Modifier.weight(1f)) {
    LazyVerticalGrid(
        GridCells.Adaptive(132.dp),
        Modifier.fillMaxSize().tvEnterTop(beside = "side", besideFirst = play),
        grid,
        contentPadding = PaddingValues(top = if (tv) top else 0.dp, bottom = padding.calculateBottomPadding() + 16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // The head leaves room for the way back, which lies on it.
        if (!tv) item(key = "head", span = { GridItemSpan(maxLineSpan) }) { MusicHead(model, item, top + 48.dp) }
        if (!tv) item(key = "about", span = { GridItemSpan(maxLineSpan) }) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                // A book without chapters has nothing to play: it is read.
                // Someone of a cast has the page of an artist: without albums there is nothing to play either.
                val nothing = item.kind == Kind.ARTIST && item.childCount == 0u
                if ((!item.id.startsWith("book-") || (item.leafCount ?: 1u) > 0u) && !nothing) {
                    Actions(model, item, Modifier.fillMaxWidth())
                }
                BookReading(model, item)
                val facts = listOfNotNull(
                    item.originallyAvailableAt ?: item.year?.toString(),
                    item.genres.take(3).joinToString(", ").ifEmpty { null },
                ).joinToString(" • ")
                if (facts.isNotEmpty() && item.kind == Kind.ALBUM) {
                    Text(facts, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                if (item.rates()) RatingStars(model, item)
                if (!item.summary.isNullOrBlank()) {
                    Text(stringResource(R.string.description), style = MaterialTheme.typography.titleMedium)
                    Summary(item)
                }
            }
        }
        // What the user plays of an artist comes before all there is.
        ofArtist?.let { found ->
            item(key = "artist-tracks", span = { GridItemSpan(maxLineSpan) }) { ArtistTracks(model, item.id, found) }
        }
        when {
            listed != null -> if (listed.total != 0) {
                item(key = "title", span = { GridItemSpan(maxLineSpan) }) { Heading(heading) }
                places(
                    listed,
                    span = { GridItemSpan(maxLineSpan) },
                    // The same track can be in a playlist twice: there its place tells them apart.
                    key = { it.playlistEntry ?: it.id },
                    until = item.leafCount?.toInt()?.coerceIn(1, 12) ?: 8,
                    bone = { index ->
                        if (item.kind == Kind.ALBUM) {
                            SkeletonNumberedLine(index, about = true)
                        } else {
                            SkeletonLine(ratio = if (item.playlistKind == "video") 16f / 9f else 1f)
                        }
                    },
                ) { index, track -> HeldLine(model, item, track, index) { listed[it] } }
            }
            // Under the same heading, in the shape of what comes.
            held == null && item.kind == Kind.ARTIST -> if (item.childCount != 0u) {
                item(key = "title", span = { GridItemSpan(maxLineSpan) }) { Heading(stringResource(R.string.albums)) }
                items(item.childCount?.toInt()?.coerceIn(1, 6) ?: 6) { SkeletonCard(Modifier.padding(horizontal = 8.dp), ratio = 1f) }
            }
            held == null -> {
                item(key = "title", span = { GridItemSpan(maxLineSpan) }) { Heading(heading) }
                items(item.leafCount?.toInt()?.coerceIn(1, 12) ?: 8, span = { GridItemSpan(maxLineSpan) }) { index ->
                    SkeletonNumberedLine(index)
                }
            }
            held.isEmpty() -> {}
            item.kind == Kind.ARTIST -> {
                item(key = "title", span = { GridItemSpan(maxLineSpan) }) { Heading(stringResource(R.string.albums)) }
                items(held, key = { it.id }) { album ->
                    // On the page of the artist an album says when it came out, not once more whose it is.
                    ItemCard(album.copy(parentTitle = null), Modifier.padding(horizontal = 8.dp)) { model.open(Page.Details(album)) }
                }
            }
            else -> {
                item(key = "title", span = { GridItemSpan(maxLineSpan) }) {
                    Heading(heading)
                }
                itemsIndexed(held, key = { _, it -> it.id }, span = { _, _ -> GridItemSpan(maxLineSpan) }) { index, track ->
                    HeldLine(model, item, track, index) { held.getOrNull(it) }
                }
            }
        }
        // The albums of others the artist is on, each saying whose it is.
        ofArtist?.appearsOn?.takeIf { it.isNotEmpty() }?.let { others ->
            item(key = "appears-on", span = { GridItemSpan(maxLineSpan) }) { Heading(stringResource(R.string.appears_on)) }
            items(others, key = { "appears-${it.id}" }) { album ->
                ItemCard(album, Modifier.padding(horizontal = 8.dp)) { model.open(Page.Details(album)) }
            }
        }
        // The books the artist wrote.
        ofArtist?.books?.takeIf { it.isNotEmpty() }?.let { books ->
            item(key = "books", span = { GridItemSpan(maxLineSpan) }) { Heading(stringResource(R.string.books)) }
            items(books, key = { "book-${it.id}" }) { book ->
                ItemCard(book, Modifier.padding(horizontal = 8.dp)) { model.open(Page.Details(book)) }
            }
        }
        // The films and series the artist is in, each once: an artist is a person, as someone of a cast is.
        ofArtist?.credits?.takeIf { it.isNotEmpty() }?.let { credits ->
            item(key = "appears-in", span = { GridItemSpan(maxLineSpan) }) { Heading(stringResource(R.string.appears_in)) }
            items(credits, key = { "credit-${it.item.id}" }, span = { GridItemSpan(maxLineSpan) }) { credit ->
                CreditLine(credit) { model.open(Page.Details(credit.item)) }
            }
        }
    }
    ScrollHandle(grid, PaddingValues(top = top + BarHeight, bottom = padding.calculateBottomPadding()))
    if (!tv) DetailsBar(model, item.title, top) { solid }
    }
    }
}

/** A line of an album, a playlist or a podcast: [track], on place [index] of [item], with [at] what is on the places around it. */
@Composable
private fun HeldLine(model: AppModel, item: Item, track: Item, index: Int, at: (Int) -> Item?) {
    val playlist = item.takeIf { it.kind == Kind.PLAYLIST }
    // In a playlist the user fills, a line can go up or down one place, once it is known what is there.
    val entry = track.playlistEntry.takeIf { playlist != null && !item.smart }
    val up = entry?.takeIf { index == 1 || at(index - 2) != null }?.let {
        { model.change { Core.bridge.moveInPlaylist(item.id, it, at(index - 2)?.playlistEntry) } }
    }
    val down = entry?.let { at(index + 1)?.playlistEntry }?.let { after ->
        { model.change { Core.bridge.moveInPlaylist(item.id, entry, after) } }
    }
    ItemLine(track, numbered = item.kind == Kind.ALBUM, albumArtist = item.parentTitle, menu = { LineMenu(model, track, playlist, up, down) }) {
        when {
            // Playing what the server has yet to fetch asks the server for it.
            track.pending -> model.play(track)
            item.kind == Kind.PLAYLIST -> model.playFromPlaylist(item, track)
            track.playable -> model.play(track)
            else -> model.open(Page.Details(track))
        }
    }
}

/**
 * The tracks of an artist the user played and rated, and the newest ones:
 * chips to choose a list with and its tracks as numbered lines, the first
 * few until more are asked for.
 */
@Composable
private fun ArtistTracks(model: AppModel, artist: String, found: ArtistDiscover) {
    val lists = listOf(
        Triple(ArtistList.MOST_PLAYED, R.string.most_played, found.mostPlayed),
        Triple(ArtistList.RECENTLY_PLAYED, R.string.recently_played, found.recentlyPlayed),
        Triple(ArtistList.HIGHEST_RATED, R.string.highest_rated, found.highestRated),
        Triple(ArtistList.RECENTLY_ADDED, R.string.recently_added, found.recentlyAdded),
    ).filter { it.third.isNotEmpty() }
    if (lists.isEmpty()) return
    var chosen by rememberSaveable { mutableStateOf(lists.first().first) }
    // The list that was chosen stays, unless it has nothing any more.
    val (name, _, tracks) = lists.firstOrNull { it.first == chosen } ?: lists.first()
    var whole by rememberSaveable(name) { mutableStateOf(false) }
    Column(Modifier.padding(top = 4.dp)) {
        // The remote of a television comes among them at the one that shows.
        val shown = remember { FocusRequester() }
        Row(
            Modifier.tvEnter(shown, ends = true).horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            for ((one, title, _) in lists) {
                FilterChip(
                    selected = one == name,
                    onClick = { chosen = one },
                    label = { Text(stringResource(title)) },
                    modifier = if (one == name) Modifier.focusRequester(shown) else Modifier,
                )
            }
        }
        tracks.take(if (whole) tracks.size else FEW_TRACKS).forEachIndexed { index, track ->
            RankedLine(track, index + 1, plays = name == ArtistList.MOST_PLAYED, stars = name == ArtistList.HIGHEST_RATED, menu = { LineMenu(model, track) }) {
                // A track plays its list: the rest of it follows.
                model.playArtistList(artist, name, track)
            }
        }
        if (tracks.size > FEW_TRACKS) {
            // On a television not further left than the list: going left from the list
            // would find this button, and not what stands beside the list.
            TextButton(onClick = { whole = !whole }, Modifier.padding(horizontal = if (LocalTv.current) 16.dp else 8.dp).tvEnds()) {
                Text(stringResource(if (whole) R.string.less else R.string.more))
            }
        }
    }
}

/**
 * A film or a series someone is in: its poster, its name, and under it
 * the year, in how many episodes they are and who they play.
 */
@Composable
private fun CreditLine(credit: Credit, onClick: () -> Unit) {
    val about = listOfNotNull(
        credit.item.year?.toString(),
        credit.episodes.toInt().takeIf { it > 0 }?.let { pluralStringResource(R.plurals.episode_count, it, it) },
        credit.role,
    ).joinToString(" · ")
    Row(
        Modifier.fillMaxWidth().tvKey("credit-${credit.item.id}").tvInto().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(credit.item, Modifier.size(44.dp, 66.dp).clip(RoundedCornerShape(6.dp)))
        Column(Modifier.padding(start = 12.dp).weight(1f)) {
            Text(credit.item.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (about.isNotEmpty()) {
                Text(
                    about,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/** How many tracks of an artist show before more are asked for. */
private const val FEW_TRACKS = 5

/**
 * A track as number [rank] of a list of its artist: its cover, its name
 * over the album it is on, and how often it was played ([plays]) or how
 * long it is. With [stars] its rating stands before the album.
 */
@Composable
private fun RankedLine(track: Item, rank: Int, plays: Boolean, stars: Boolean, menu: @Composable () -> Unit, onClick: () -> Unit) {
    val dim = MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        Modifier.fillMaxWidth().tvKey("ranked-${track.id}").tvInto().clickable(onClick = onClick).padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(rank.toString(), Modifier.width(28.dp), style = MaterialTheme.typography.bodyMedium, color = dim)
        Cover(track, Modifier.size(44.dp).clip(RoundedCornerShape(6.dp)))
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(track.title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                val full = ((track.userRating ?: 0f) / 2f).roundToInt().coerceIn(0, 5)
                if (stars && full > 0) {
                    Text(
                        "★".repeat(full) + "☆".repeat(5 - full),
                        Modifier.padding(end = 6.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                Text(
                    track.parentTitle.orEmpty(),
                    style = MaterialTheme.typography.bodySmall,
                    color = dim,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (plays) {
            Icon(painterResource(R.drawable.ic_play), contentDescription = null, Modifier.padding(start = 12.dp).size(12.dp), tint = dim)
            Text(track.viewCount.toString(), Modifier.padding(start = 2.dp), style = MaterialTheme.typography.bodySmall, color = dim)
        } else {
            track.durationMs?.let {
                Text(clock(it.toLong()), Modifier.padding(start = 12.dp), style = MaterialTheme.typography.bodySmall, color = dim)
            }
        }
        menu()
    }
}

/** The cover of an album or artist before a blur of itself, with its name. */
@Composable
private fun MusicHead(model: AppModel, item: Item, top: Dp) {
    Box(Modifier.fillMaxWidth()) {
        val blurred = if (Build.VERSION.SDK_INT >= 31) Modifier.blur(40.dp) else Modifier
        Cover(item, Modifier.matchParentSize().then(blurred))
        // Darker towards the page, into which it runs out.
        Box(
            Modifier.matchParentSize().background(
                Brush.verticalGradient(
                    0f to Color.Black.copy(alpha = 0.45f),
                    0.7f to Color.Black.copy(alpha = 0.35f),
                    1f to MaterialTheme.colorScheme.surface,
                ),
            ),
        )
        Row(
            Modifier.padding(start = 16.dp, end = 16.dp, top = top + 8.dp, bottom = 28.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val shape = if (item.kind == Kind.ARTIST) CircleShape else RoundedCornerShape(10.dp)
            // A book stands upright, at the height an album cover has.
            Cover(item, (if (item.isBook()) Modifier.size(75.dp, 112.dp) else Modifier.size(112.dp)).clip(shape))
            Spacer(Modifier.width(16.dp))
            Column {
                val year = item.year?.takeIf { item.kind == Kind.ALBUM }?.let { " ($it)" }.orEmpty()
                Text(
                    item.title + year,
                    style = MaterialTheme.typography.titleLarge,
                    color = Color.White,
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
                val artist = item.parentTitle?.takeIf { item.kind == Kind.ALBUM }
                if (artist != null) {
                    Text(
                        artist,
                        Modifier
                            .padding(top = 4.dp)
                            .clip(RoundedCornerShape(4.dp))
                            .clickable(enabled = item.parentId != null) {
                                model.act { model.open(Page.Details(Core.bridge.item(item.parentId!!))) }
                            },
                        style = MaterialTheme.typography.titleSmall,
                        color = Color.White,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}
