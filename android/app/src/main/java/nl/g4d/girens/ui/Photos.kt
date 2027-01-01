package nl.g4d.girens.ui

import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SecondaryTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Photo
import nl.g4d.girens.core.PhotoAlbum
import nl.g4d.girens.core.PhotoFilter
import nl.g4d.girens.core.PhotoKind
import nl.g4d.girens.core.PhotoScope
import java.time.YearMonth
import java.time.format.DateTimeFormatter
import java.util.Locale

/** Which photos: all of a scope, unless narrowed. */
fun photoFilter(
    scope: PhotoScope = PhotoScope.MINE,
    album: String? = null,
    directory: String? = null,
    folder: String? = null,
    favorite: Boolean = false,
    place: String? = null,
) = PhotoFilter(scope, album, directory, folder, favorite, place)

/** `2024-05` as the month it is, in the language of the phone. */
private fun monthName(month: String): String = try {
    YearMonth.parse(month).format(DateTimeFormatter.ofPattern("LLLL yyyy", Locale.getDefault()))
        .replaceFirstChar { it.titlecase(Locale.getDefault()) }
} catch (err: Exception) {
    month
}

/**
 * A picture of a photo: small for a tile, in the width it is painted at,
 * or with `full` one that can be looked at closely.
 */
@Composable
fun PhotoPicture(
    photo: Photo,
    modifier: Modifier = Modifier,
    full: Boolean = false,
    scale: ContentScale = ContentScale.Crop,
    plain: Boolean = false,
) {
    FetchedPicture(
        "photo|${photo.id}|$full".takeIf { photo.hasPreview },
        photo.blurHash,
        modifier,
        scale,
        plain,
    ) { size ->
        // A tile shows the middle of the photo: wide enough to cover it.
        val shape = (photo.width?.toFloat() ?: 1f) / (photo.height?.toFloat() ?: 1f).coerceAtLeast(1f)
        val across = if (scale == ContentScale.Crop) {
            maxOf(size.width.toFloat(), size.height * shape)
        } else {
            size.width.toFloat()
        }
        Core.bridge.photoPicture(photo.id, photo.nodeUrl, if (full) 0u else across.toInt().coerceAtLeast(1).toUInt())
    }
}

/** The photos of the server, in the library tab: by month, album, folder and place. */
@Composable
fun PhotosTab(model: AppModel) {
    var tab by rememberSaveable { mutableIntStateOf(0) }
    val add = rememberPhotoAdder(model, null)
    UploadProgress(model)
    val tabs = listOfNotNull(
        R.string.timeline,
        R.string.albums,
        R.string.folders,
        R.string.places.takeIf { model.photoConfig?.places == true },
    )
    Column(Modifier.fillMaxSize()) {
        SecondaryTabRow(tab.coerceAtMost(tabs.lastIndex)) {
            tabs.forEachIndexed { index, name ->
                Tab(selected = tab == index, onClick = { tab = index }, text = { Text(stringResource(name)) })
            }
        }
        when (tabs.getOrNull(tab)) {
            R.string.albums -> PhotoAlbums(model)
            R.string.folders -> PhotoFolders(model)
            R.string.places -> PhotoPlaces(model)
            else -> PhotoGrid(model, photoFilter(), null) {
                // What is not on a tab of its own.
                val favorites = stringResource(R.string.favorites)
                val shared = stringResource(R.string.shared_photos)
                val trash = stringResource(R.string.trash)
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    // A television has no photos of its own to add.
                    if (model.photoConfig?.canUpload == true && !Core.tv) {
                        item {
                            AssistChip(
                                onClick = add,
                                label = { Text(stringResource(R.string.add_photos)) },
                                leadingIcon = { Icon(Icons.Default.Add, null, Modifier.size(18.dp)) },
                            )
                        }
                    }
                    item {
                        AssistChip(
                            onClick = { model.open(Page.Photos(favorites, photoFilter(favorite = true))) },
                            label = { Text(favorites) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_heart), null, Modifier.size(18.dp)) },
                        )
                    }
                    item {
                        AssistChip(
                            onClick = { model.open(Page.Photos(shared, photoFilter(PhotoScope.SHARED))) },
                            label = { Text(shared) },
                        )
                    }
                    item {
                        AssistChip(
                            onClick = { model.open(Page.Photos(trash, photoFilter(PhotoScope.TRASH))) },
                            label = { Text(trash) },
                            leadingIcon = { Icon(Icons.Default.Delete, null, Modifier.size(18.dp)) },
                        )
                    }
                }
            }
        }
    }
}

/** Some of the photos on a page of their own, with what can be done to all of them. */
@Composable
fun PhotosPage(model: AppModel, page: Page.Photos, padding: PaddingValues) {
    val album = page.album
    val trash = page.filter.scope == PhotoScope.TRASH
    var renames by remember { mutableStateOf(false) }
    var deletes by remember { mutableStateOf(false) }
    var empties by remember { mutableStateOf(false) }
    var members by remember { mutableStateOf(false) }
    var leaves by remember { mutableStateOf(false) }
    val add = rememberPhotoAdder(model, album?.id)
    UploadProgress(model)
    Column(Modifier.fillMaxSize().padding(padding)) {
        PhotoGrid(model, page.filter, album) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                if (album != null) {
                    Text(
                        stringResource(R.string.by_owner, album.owner),
                        Modifier.weight(1f).padding(start = 4.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (model.photoConfig?.canUpload == true && !Core.tv && (album.isOwner || album.canContribute)) {
                        TextButton(onClick = add) { Text(stringResource(R.string.add_photos)) }
                    }
                    if (album.canManage || album.isOwner) {
                        TextButton(onClick = { renames = true }) { Text(stringResource(R.string.rename)) }
                    }
                    if (album.canManage || album.isOwner) {
                        TextButton(onClick = { members = true }) { Text(stringResource(R.string.members)) }
                    }
                    if (album.isOwner) {
                        TextButton(onClick = { deletes = true }) { Text(stringResource(R.string.delete_album)) }
                    } else {
                        TextButton(onClick = { leaves = true }) { Text(stringResource(R.string.leave_album)) }
                    }
                }
                if (trash) {
                    Text(
                        stringResource(R.string.trash_note, model.photoConfig?.trashDays?.toInt() ?: 0),
                        Modifier.weight(1f).padding(start = 4.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    TextButton(onClick = { empties = true }) { Text(stringResource(R.string.empty_trash)) }
                }
            }
        }
    }
    if (renames && album != null) {
        NameDialog(stringResource(R.string.rename), album.name, stringResource(R.string.save), onClose = { renames = false }) { name ->
            model.changePhotos { Core.bridge.renamePhotoAlbum(album.id, name) }
            model.back()
        }
    }
    if (members && album != null) AlbumMembersSheet(model, album) { members = false }
    if (leaves && album != null) {
        ConfirmDialog(
            stringResource(R.string.leave_album),
            stringResource(R.string.leave_album_confirm, album.name),
            stringResource(R.string.leave_album),
            onClose = { leaves = false },
        ) {
            model.changePhotos { Core.bridge.leavePhotoAlbum(album.id) }
            model.back()
        }
    }
    if (deletes && album != null) {
        ConfirmDialog(
            stringResource(R.string.delete_album),
            stringResource(R.string.delete_album_confirm),
            stringResource(R.string.delete),
            onClose = { deletes = false },
        ) {
            model.changePhotos { Core.bridge.deletePhotoAlbum(album.id) }
            model.back()
        }
    }
    if (empties) {
        ConfirmDialog(
            stringResource(R.string.empty_trash),
            stringResource(R.string.empty_trash_confirm),
            stringResource(R.string.empty_trash),
            onClose = { empties = false },
        ) { model.changePhotos { Core.bridge.purgePhotos(null) } }
    }
}

/**
 * Photos by the month they were taken in, newest first. The grid is as
 * long as there are photos from the start: the server tells how many each
 * month holds, and a month is asked for when it comes in view. A long
 * press starts choosing photos, to do something to several at once.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun PhotoGrid(model: AppModel, filter: PhotoFilter, album: PhotoAlbum?, header: @Composable () -> Unit) {
    val shown = filter to model.photosVersion
    val months by produceState<List<nl.g4d.girens.core.PhotoMonth>?>(null, shown) {
        value = try {
            Core.bridge.photoMonths(filter)
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            emptyList()
        }
    }
    val loaded = remember(shown) { mutableStateMapOf<String, List<Photo>>() }
    val asked = remember(shown) { mutableSetOf<String>() }
    val chosen = remember(filter) { mutableStateListOf<String>() }
    val scope = rememberCoroutineScope()
    val trash = filter.scope == PhotoScope.TRASH
    var picks by remember { mutableStateOf(false) }
    var trashes by remember { mutableStateOf(false) }

    fun want(month: String) {
        if (!asked.add(month)) return
        scope.launch {
            try {
                loaded[month] = Core.bridge.photosOfMonth(filter, month)
            } catch (err: BridgeException) {
                asked.remove(month)
            }
        }
    }

    val grid = rememberLazyGridState()
    // The number of the heading of each month in the grid, after the header.
    val headings = remember(months) {
        var next = 1
        months.orEmpty().map { month -> (next to month.month).also { next += 1 + month.count.toInt() } }
    }

    Box(Modifier.fillMaxSize()) {
        LazyVerticalGrid(
            GridCells.Adaptive(92.dp),
            Modifier.fillMaxSize(),
            grid,
            contentPadding = PaddingValues(bottom = if (chosen.isEmpty()) 8.dp else 72.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            item(key = "header", span = { GridItemSpan(maxLineSpan) }) { header() }
            val all = months
            when {
                all == null -> items(36) { Box(Modifier.aspectRatio(1f).bone(RectangleShape)) }
                all.isEmpty() -> item(span = { GridItemSpan(maxLineSpan) }) {
                    Text(
                        stringResource(if (trash) R.string.trash_empty else R.string.no_photos),
                        Modifier.fillMaxWidth().padding(48.dp),
                        textAlign = TextAlign.Center,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                else -> for (month in all) {
                    item(key = "month-${month.month}", span = { GridItemSpan(maxLineSpan) }) {
                        Text(
                            monthName(month.month),
                            Modifier.padding(start = 16.dp, end = 16.dp, top = 18.dp, bottom = 8.dp),
                            style = MaterialTheme.typography.titleMedium,
                        )
                    }
                    items(month.count.toInt(), key = { "${month.month}-$it" }) { index ->
                        val held = loaded[month.month]
                        val photo = held?.getOrNull(index)
                        when {
                            photo != null -> PhotoTile(
                                photo,
                                picked = photo.id in chosen,
                                onClick = {
                                    if (chosen.isNotEmpty()) {
                                        if (!chosen.remove(photo.id)) chosen.add(photo.id)
                                    } else {
                                        val every = all.flatMap { loaded[it.month].orEmpty() }
                                        model.viewer = PhotoViewer(every, every.indexOfFirst { it.id == photo.id }.coerceAtLeast(0), album)
                                    }
                                },
                                onLongClick = { if (!chosen.remove(photo.id)) chosen.add(photo.id) },
                            )
                            held == null -> {
                                // Not for months that only fly by.
                                LaunchedEffect(shown, month.month) {
                                    delay(120)
                                    want(month.month)
                                }
                                Box(Modifier.aspectRatio(1f).bone(RectangleShape))
                            }
                            // The month holds fewer than the server counted a moment ago.
                            else -> Box(Modifier.aspectRatio(1f))
                        }
                    }
                }
            }
        }
        ScrollHandle(grid, PaddingValues(bottom = if (chosen.isEmpty()) 0.dp else 72.dp)) { index ->
            (headings.lastOrNull { it.first <= index } ?: headings.firstOrNull())?.let { monthName(it.second) }
        }
        if (chosen.isNotEmpty()) {
            Surface(
                Modifier.align(Alignment.BottomCenter).padding(12.dp),
                shape = RoundedCornerShape(28.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHighest,
                shadowElevation = 6.dp,
            ) {
                Row(Modifier.padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = { chosen.clear() }) { Icon(Icons.Default.Close, stringResource(R.string.close)) }
                    Text(stringResource(R.string.selected_count, chosen.size), Modifier.padding(end = 12.dp))
                    val ids = chosen.toList()
                    if (trash) {
                        IconButton(onClick = { chosen.clear(); model.changePhotos { Core.bridge.restorePhotos(ids) } }) {
                            Icon(painterResource(R.drawable.ic_restore), stringResource(R.string.restore))
                        }
                        IconButton(onClick = { trashes = true }) {
                            Icon(Icons.Default.Delete, stringResource(R.string.delete_forever))
                        }
                    } else {
                        IconButton(onClick = { chosen.clear(); model.changePhotos { Core.bridge.setPhotosFavorite(ids, true) } }) {
                            Icon(painterResource(R.drawable.ic_heart), stringResource(R.string.favorite))
                        }
                        IconButton(onClick = { picks = true }) {
                            Icon(painterResource(R.drawable.ic_album_add), stringResource(R.string.add_to_album))
                        }
                        if (album != null && album.canContribute) {
                            IconButton(onClick = { chosen.clear(); model.changePhotos { Core.bridge.removePhotosFromAlbum(album.id, ids) } }) {
                                Icon(Icons.Default.Close, stringResource(R.string.remove_from_album))
                            }
                        }
                        IconButton(onClick = { trashes = true }) {
                            Icon(Icons.Default.Delete, stringResource(R.string.move_to_trash))
                        }
                    }
                }
            }
        }
    }
    if (picks) {
        val ids = chosen.toList()
        AlbumPicker(model, onClose = { picks = false }) { to ->
            chosen.clear()
            model.changePhotos { Core.bridge.addPhotosToAlbum(to, ids) }
        }
    }
    if (trashes) {
        val ids = chosen.toList()
        ConfirmDialog(
            stringResource(if (trash) R.string.delete_forever else R.string.move_to_trash),
            if (trash) {
                stringResource(R.string.delete_forever_confirm)
            } else {
                stringResource(R.string.trash_note, model.photoConfig?.trashDays?.toInt() ?: 0)
            },
            stringResource(if (trash) R.string.delete_forever else R.string.move_to_trash),
            onClose = { trashes = false },
        ) {
            chosen.clear()
            model.changePhotos { if (trash) Core.bridge.purgePhotos(ids) else Core.bridge.trashPhotos(ids) }
        }
    }
}

/** A photo in a grid: the middle of it, with what kind it is and whether it is a favourite. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun PhotoTile(photo: Photo, picked: Boolean, onClick: () -> Unit, onLongClick: () -> Unit) {
    Box(Modifier.aspectRatio(1f).tvKey(photo.id).tvFocus(RectangleShape).combinedClickable(onClick = onClick, onLongClick = onLongClick)) {
        PhotoPicture(photo, Modifier.fillMaxSize().padding(if (picked) 8.dp else 0.dp))
        if (photo.favorite) {
            Icon(
                painterResource(R.drawable.ic_heart),
                stringResource(R.string.favorite),
                Modifier.align(Alignment.BottomStart).padding(6.dp).size(16.dp),
                tint = Color.White,
            )
        }
        if (photo.kind == PhotoKind.VIDEO) {
            Row(
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(4.dp)
                    .background(Color.Black.copy(alpha = 0.5f), RoundedCornerShape(50))
                    .padding(horizontal = 6.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(R.drawable.ic_play), null, Modifier.size(12.dp), tint = Color.White)
                photo.durationMs?.let {
                    Text(clock(it.toLong()), Modifier.padding(start = 2.dp), color = Color.White, style = MaterialTheme.typography.labelSmall)
                }
            }
        }
        if (picked) {
            Box(
                Modifier
                    .align(Alignment.TopStart)
                    .padding(4.dp)
                    .size(22.dp)
                    .background(MaterialTheme.colorScheme.primaryContainer, CircleShape)
                    .border(2.dp, MaterialTheme.colorScheme.surface, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.ic_check_circle), null, Modifier.size(22.dp), tint = MaterialTheme.colorScheme.onPrimaryContainer)
            }
        }
    }
}

/** A tile for something that holds photos: its cover, its name and how many there are. */
@Composable
private fun HolderCard(cover: Photo?, name: String, count: Int, onClick: () -> Unit) {
    Column(Modifier.tvKey(name).tvFocus(RoundedCornerShape(12.dp)).clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick)) {
        val shape = RoundedCornerShape(12.dp)
        if (cover != null) {
            PhotoPicture(cover, Modifier.fillMaxWidth().aspectRatio(1f).clip(shape))
        } else {
            Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(shape).background(MaterialTheme.colorScheme.surfaceContainerHigh))
        }
        Text(
            name,
            Modifier.padding(top = 6.dp, start = 2.dp, end = 2.dp),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            stringResource(R.string.photo_count, count),
            Modifier.padding(start = 2.dp, end = 2.dp, bottom = 4.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private val holders = GridCells.Adaptive(150.dp)

/** The albums the user made or was let into, and making one. */
@Composable
private fun PhotoAlbums(model: AppModel) {
    val albums by produceState<List<PhotoAlbum>?>(null, model.photosVersion) {
        value = try {
            Core.bridge.photoAlbums()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    var makes by remember { mutableStateOf(false) }
    LazyVerticalGrid(
        holders,
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val all = albums
        if (all == null) {
            items(6) { SkeletonCard(ratio = 1f) }
            return@LazyVerticalGrid
        }
        item(key = "new") {
            Column(Modifier.clip(RoundedCornerShape(12.dp)).clickable { makes = true }) {
                Box(
                    Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh),
                    contentAlignment = Alignment.Center,
                ) { Icon(Icons.Default.Add, null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant) }
                Text(stringResource(R.string.new_album), Modifier.padding(top = 6.dp, start = 2.dp), style = MaterialTheme.typography.bodyMedium)
            }
        }
        items(all, key = { it.id }) { album ->
            HolderCard(album.cover, album.name, album.count.toInt()) {
                model.open(Page.Photos(album.name, photoFilter(PhotoScope.ALBUM, album = album.id), album))
            }
        }
    }
    if (makes) {
        NameDialog(stringResource(R.string.new_album), "", stringResource(R.string.create), onClose = { makes = false }) { name ->
            model.changePhotos { Core.bridge.createPhotoAlbum(name) }
        }
    }
}

/** The folders the photos are in on the server: the user's own or the shared ones. */
@Composable
private fun PhotoFolders(model: AppModel) {
    var shared by rememberSaveable { mutableStateOf(false) }
    val folders by produceState<List<nl.g4d.girens.core.PhotoFolder>?>(null, shared, model.photosVersion) {
        value = null
        value = try {
            Core.bridge.photoFolders(shared)
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    val loose = stringResource(R.string.loose_files)
    LazyColumn(Modifier.fillMaxSize()) {
        item(key = "scope") {
            Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(selected = !shared, onClick = { shared = false }, label = { Text(stringResource(R.string.my_photos)) })
                FilterChip(selected = shared, onClick = { shared = true }, label = { Text(stringResource(R.string.shared_photos)) })
            }
        }
        val all = folders
        when {
            all == null -> item { SkeletonLines(6) }
            all.isEmpty() -> item {
                Text(
                    stringResource(R.string.no_photos),
                    Modifier.fillMaxWidth().padding(48.dp),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            else -> items(all, key = { it.directoryId + "/" + it.path }) { folder ->
                val name = folder.path.ifEmpty { loose }
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clickable {
                            val scope = if (shared) PhotoScope.SHARED else PhotoScope.MINE
                            model.open(Page.Photos(name, photoFilter(scope, directory = folder.directoryId, folder = folder.path)))
                        }
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val shape = RoundedCornerShape(8.dp)
                    val cover = folder.cover
                    if (cover != null) {
                        PhotoPicture(cover, Modifier.size(56.dp).clip(shape))
                    } else {
                        Box(Modifier.size(56.dp).clip(shape).background(MaterialTheme.colorScheme.surfaceContainerHigh))
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.StartEllipsis)
                        Text(
                            stringResource(R.string.photo_count, folder.count.toInt()),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}

/** Where photos were taken, the place with most first. */
@Composable
private fun PhotoPlaces(model: AppModel) {
    val places by produceState<List<nl.g4d.girens.core.PhotoPlace>?>(null, model.photosVersion) {
        value = try {
            Core.bridge.photoPlaces()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    LazyVerticalGrid(
        holders,
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val all = places
        when {
            all == null -> items(6) { SkeletonCard(ratio = 1f) }
            all.isEmpty() -> item(span = { GridItemSpan(maxLineSpan) }) {
                Text(
                    stringResource(R.string.no_photos),
                    Modifier.fillMaxWidth().padding(48.dp),
                    textAlign = TextAlign.Center,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            else -> items(all, key = { it.id }) { place ->
                HolderCard(place.cover, place.name, place.count.toInt()) {
                    model.open(Page.Photos(place.name, photoFilter(place = place.id)))
                }
            }
        }
    }
}

/** Asks for a name. */
@Composable
fun NameDialog(
    title: String,
    initial: String,
    done: String,
    onClose: () -> Unit,
    label: String = stringResource(R.string.album_name),
    onDone: (String) -> Unit,
) {
    // The whole name is selected: typing replaces it, an arrow key goes on from it.
    var field by remember { mutableStateOf(TextFieldValue(initial, TextRange(0, initial.length))) }
    val name = field.text
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        text = {
            OutlinedTextField(
                field,
                onValueChange = { field = it },
                Modifier.tvFields().focusRequester(focus),
                singleLine = true,
                label = { Text(label) },
            )
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onClose()
                    onDone(name.trim())
                },
                enabled = name.isNotBlank(),
            ) { Text(done) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** Asks whether something that cannot be taken back is meant. */
@Composable
fun ConfirmDialog(title: String, about: String, done: String, onClose: () -> Unit, onDone: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        text = { Text(about) },
        confirmButton = {
            TextButton(
                onClick = {
                    onClose()
                    onDone()
                },
            ) { Text(done) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** The albums the user may add photos to, to choose one of; or a new one. */
@Composable
fun AlbumPicker(model: AppModel, onClose: () -> Unit, onChosen: (String) -> Unit) {
    val albums by produceState(emptyList<PhotoAlbum>(), model.photosVersion) {
        value = try {
            Core.bridge.photoAlbums().filter { it.canContribute }
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    var makes by remember { mutableStateOf(false) }
    if (makes) {
        NameDialog(stringResource(R.string.new_album), "", stringResource(R.string.create), onClose = onClose) { name ->
            model.act {
                val made = Core.bridge.createPhotoAlbum(name)
                onChosen(made.id)
            }
        }
        return
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.add_to_album)) },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
        text = {
            LazyColumn {
                item {
                    Row(Modifier.fillMaxWidth().clickable { makes = true }.padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Icon(Icons.Default.Add, null)
                        Spacer(Modifier.width(12.dp))
                        Text(stringResource(R.string.new_album))
                    }
                }
                items(albums, key = { it.id }) { album ->
                    Text(
                        album.name,
                        Modifier
                            .fillMaxWidth()
                            .clickable {
                                onClose()
                                onChosen(album.id)
                            }
                            .padding(vertical = 12.dp),
                    )
                }
            }
        },
    )
}
