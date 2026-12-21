package nl.g4d.girens.ui

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item

/** Decoded pictures, by file; a fifth of the memory of the app at most. */
private val pictures = object : LruCache<String, ImageBitmap>((Runtime.getRuntime().maxMemory() / 5 / 1024).toInt()) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4 / 1024
}

private suspend fun picture(item: String, key: String): ImageBitmap? {
    val file = try {
        Core.bridge.cover(item, key, 2u)
    } catch (err: BridgeException) {
        null
    } ?: return null
    pictures.get(file)?.let { return it }
    return withContext(Dispatchers.IO) {
        BitmapFactory.decodeFile(file)?.asImageBitmap()?.also { pictures.put(file, it) }
    }
}

/**
 * The picture of an item (its cover, or with `art` the wide picture behind
 * it), on a quiet background until it is there.
 */
@Composable
fun Cover(item: Item, modifier: Modifier = Modifier, art: Boolean = false) {
    Picture(item.id, if (art) item.art ?: item.cover else item.cover, modifier)
}

/**
 * The picture `key` of whatever the server knows as `id`: an item, or
 * someone of its cast.
 */
@Composable
fun Picture(id: String, key: String?, modifier: Modifier = Modifier) {
    val bitmap by produceState<ImageBitmap?>(null, id, key) {
        value = key?.let { picture(id, it) }
    }
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant)) {
        bitmap?.let {
            Image(it, contentDescription = null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
    }
}
