package nl.g4d.girens.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.withSign

/** Decoded pictures, by file; a fifth of the memory of the app at most. */
private val pictures = object : LruCache<String, ImageBitmap>((Runtime.getRuntime().maxMemory() / 5 / 1024).toInt()) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4 / 1024
}

/** The file each picture was last found in, by what was asked: to show it at once the next time. */
private val files = LruCache<String, String>(2000)

private fun asked(item: String, key: String, size: IntSize) = "$item|$key|${size.width}x${size.height}"

/** The picture when it is in memory already: no frame without it then. */
private fun remembered(item: String, key: String, size: IntSize): ImageBitmap? =
    files.get(asked(item, key, size))?.let(pictures::get)

/**
 * The picture `key` of `item` in a size that fits `size` pixels: the
 * server is asked for no more than is painted.
 */
private suspend fun picture(item: String, key: String, size: IntSize): ImageBitmap? {
    val file = try {
        Core.bridge.cover(item, key, size.width.toUInt(), size.height.toUInt())
    } catch (err: BridgeException) {
        null
    } ?: return null
    files.put(asked(item, key, size), file)
    pictures.get(file)?.let { return it }
    return withContext(Dispatchers.IO) {
        BitmapFactory.decodeFile(file)?.asImageBitmap()?.also { pictures.put(file, it) }
    }
}

/**
 * The picture of an item (its cover, or with `art` the wide picture behind
 * it). Until it is there its colours are shown, when the server told them.
 */
@Composable
fun Cover(item: Item, modifier: Modifier = Modifier, art: Boolean = false) {
    if (art && item.art != null) {
        Picture(item.id, item.art, modifier, item.artBlur)
    } else {
        Picture(item.id, item.cover, modifier, item.coverBlur)
    }
}

/**
 * The picture `key` of whatever the server knows as `id`: an item, or
 * someone of its cast. `blur` is a BlurHash of it.
 */
@Composable
fun Picture(id: String, key: String?, modifier: Modifier = Modifier, blur: String? = null) {
    // How large the picture is painted: known after the first layout.
    var size by remember { mutableStateOf(IntSize.Zero) }
    var bitmap by remember(id, key) { mutableStateOf<ImageBitmap?>(null) }
    // A picture that was in memory is there at once; one that had to be fetched fades in.
    val shown = remember(id, key) { Animatable(0f) }
    LaunchedEffect(id, key, size) {
        if (key == null || size.width == 0 || size.height == 0) return@LaunchedEffect
        val known = remembered(id, key, size)
        if (known != null) {
            bitmap = known
            shown.snapTo(1f)
            return@LaunchedEffect
        }
        val fetched = picture(id, key, size) ?: return@LaunchedEffect
        val first = bitmap == null
        bitmap = fetched
        if (first) shown.animateTo(1f, tween(220)) else shown.snapTo(1f)
    }
    Box(modifier.background(MaterialTheme.colorScheme.surfaceVariant).onSizeChanged { size = it }) {
        if (blur != null && shown.value < 1f) {
            val colours = remember(blur) { blurred(blur) }
            if (colours != null) {
                Image(
                    colours,
                    contentDescription = null,
                    Modifier.fillMaxSize(),
                    contentScale = ContentScale.FillBounds,
                    filterQuality = FilterQuality.Low,
                )
            }
        }
        bitmap?.let {
            Image(
                it,
                contentDescription = null,
                Modifier.fillMaxSize().graphicsLayer { alpha = shown.value },
                contentScale = ContentScale.Crop,
            )
        }
    }
}

/** Pictures made of BlurHashes, by hash. */
private val blurs = LruCache<String, ImageBitmap>(400)

private const val DIGITS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~"

private fun String.base83(from: Int, until: Int): Int {
    var value = 0
    for (index in from until until) {
        val digit = DIGITS.indexOf(this[index])
        if (digit < 0) return -1
        value = value * 83 + digit
    }
    return value
}

private fun linear(value: Int): Float {
    val part = value / 255f
    return if (part <= 0.04045f) part / 12.92f else ((part + 0.055f) / 1.055f).pow(2.4f)
}

private fun srgb(value: Float): Int {
    val part = value.coerceIn(0f, 1f)
    val out = if (part <= 0.0031308f) part * 12.92f else 1.055f * part.pow(1 / 2.4f) - 0.055f
    return (out * 255 + 0.5f).toInt().coerceIn(0, 255)
}

private fun signedSquare(value: Float) = (value * value).withSign(value)

/**
 * The small picture a BlurHash stands for (https://blurha.sh): a few
 * waves of colour, stretched over the place of the real picture. `null`
 * when the text is not one.
 */
private fun blurred(hash: String): ImageBitmap? {
    blurs.get(hash)?.let { return it }
    if (hash.length < 6) return null
    val sizes = hash.base83(0, 1)
    if (sizes < 0) return null
    val across = sizes % 9 + 1
    val down = sizes / 9 + 1
    if (hash.length != 4 + 2 * across * down) return null
    val strongest = (hash.base83(1, 2) + 1) / 166f
    val waves = Array(across * down) { index ->
        if (index == 0) {
            val colour = hash.base83(2, 6)
            if (colour < 0) return null
            floatArrayOf(linear(colour shr 16), linear(colour shr 8 and 255), linear(colour and 255))
        } else {
            val value = hash.base83(4 + index * 2, 6 + index * 2)
            if (value < 0) return null
            floatArrayOf(
                signedSquare((value / (19 * 19) - 9) / 9f) * strongest,
                signedSquare((value / 19 % 19 - 9) / 9f) * strongest,
                signedSquare((value % 19 - 9) / 9f) * strongest,
            )
        }
    }
    val width = 32
    val height = 32
    val pixels = IntArray(width * height)
    val cosX = Array(across) { wave -> FloatArray(width) { x -> cos(PI * x * wave / width).toFloat() } }
    val cosY = Array(down) { wave -> FloatArray(height) { y -> cos(PI * y * wave / height).toFloat() } }
    for (y in 0 until height) {
        for (x in 0 until width) {
            var red = 0f
            var green = 0f
            var blue = 0f
            for (j in 0 until down) {
                for (i in 0 until across) {
                    val weight = cosX[i][x] * cosY[j][y]
                    val wave = waves[i + j * across]
                    red += wave[0] * weight
                    green += wave[1] * weight
                    blue += wave[2] * weight
                }
            }
            pixels[x + y * width] = (255 shl 24) or (srgb(red) shl 16) or (srgb(green) shl 8) or srgb(blue)
        }
    }
    return Bitmap.createBitmap(pixels, width, height, Bitmap.Config.ARGB_8888).asImageBitmap().also { blurs.put(hash, it) }
}
