package nl.g4d.girens.ui

import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind

// What a library of photos of a Plex server holds. (The photos of an Ister
// server have a tab of their own.)

private const val ALBUM_PAGE = 100

/** An album of photos: what is in it, each page fetched when it comes in view. */
@Composable
fun PhotoAlbumScreen(model: AppModel, album: Item, padding: PaddingValues) {
    val listed = listed("album:${album.id}", model.homeVersion, size = ALBUM_PAGE, failed = { model.messages.tryEmit(it.message.orEmpty()) }) { offset, size ->
        val page = Core.bridge.childrenPage(album.id, offset, size)
        Answered(page.items, page.total.toInt())
    }
    val grid = rememberLazyGridState()
    Box(Modifier.fillMaxSize().padding(padding)) {
        LazyVerticalGrid(
            GridCells.Adaptive(104.dp),
            Modifier.fillMaxSize(),
            grid,
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item(key = "title", span = { GridItemSpan(maxLineSpan) }) {
                Text(album.title, style = MaterialTheme.typography.headlineSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (listed.total == 0) {
                item(span = { GridItemSpan(maxLineSpan) }) { Text(stringResource(R.string.empty)) }
            } else {
                places(listed, bone = { SkeletonCard(ratio = 1f) }) { _, one -> ItemCard(one) { model.open(Page.Details(one)) } }
            }
        }
        ScrollHandle(grid)
    }
}

/**
 * A photo, as large as it fits, with the other photos of its album a swipe
 * away.
 */
@Composable
fun PlexPhotoScreen(photo: Item, padding: PaddingValues) {
    // Until the album answered there is the photo itself.
    val around by produceState(listOf(photo), photo.id) {
        val album = photo.parentId ?: return@produceState
        value = try {
            Core.bridge.children(album).filter { it.kind == Kind.PHOTO && !it.photoAlbum }
        } catch (err: BridgeException) {
            listOf(photo)
        }.takeIf { all -> all.any { it.id == photo.id } } ?: listOf(photo)
    }
    val start = around.indexOfFirst { it.id == photo.id }.coerceAtLeast(0)
    val state = rememberPagerState(initialPage = start, pageCount = { around.size })
    // When the album is known: to the place of the photo in it.
    LaunchedEffect(around) { state.scrollToPage(start) }
    Box(Modifier.fillMaxSize().background(Color.Black).padding(padding)) {
        HorizontalPager(state, Modifier.fillMaxSize(), key = { around[it].id }) { page ->
            val one = around[page]
            FetchedPicture(
                one.cover?.let { "${one.id}|$it|whole" },
                one.coverBlur,
                Modifier.fillMaxSize(),
                scale = ContentScale.Fit,
                plain = true,
            ) { size ->
                // A square of the longer side: the server keeps the shape
                // of the photo, which is then large enough either way.
                val side = maxOf(size.width, size.height).toUInt()
                Core.bridge.cover(one.id, one.cover!!, side, side)
            }
        }
        if (around.size > 1) {
            Text(
                "${state.currentPage + 1} / ${around.size}",
                Modifier.align(Alignment.BottomCenter).padding(12.dp),
                color = Color.White,
                style = MaterialTheme.typography.labelMedium,
            )
        }
    }
}
