package nl.g4d.girens.ui

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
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
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import java.io.IOException
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.pow
import kotlin.math.withSign

/** Decoded pictures, by file; a fifth of the memory of the app at most. */
private val pictures = object : LruCache<String, ImageBitmap>((Runtime.getRuntime().maxMemory() / 5 / 1024).toInt()) {
    override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4 / 1024
}

/** The file each picture was last found in, by what was asked: to show it at once the next time. */
private val files = LruCache<String, String>(4000)

private fun asked(key: String, size: IntSize) = "$key|${size.width}x${size.height}"

/** How a picture is turned to stand upright; `sideways` when its sides change places by it. */
private class Turn(val matrix: Matrix, val sideways: Boolean)

/** How the picture in `file` is to be turned to stand upright, or null when it does. */
private fun turn(file: String): Turn? {
    val orientation = try {
        ExifInterface(file).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
    } catch (err: IOException) {
        // Not a kind of file that tells.
        return null
    }
    // Mirrored first, then turned clockwise.
    val (mirrored, degrees) = when (orientation) {
        ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> true to 0f
        ExifInterface.ORIENTATION_ROTATE_180 -> false to 180f
        ExifInterface.ORIENTATION_FLIP_VERTICAL -> true to 180f
        ExifInterface.ORIENTATION_TRANSPOSE -> true to 270f
        ExifInterface.ORIENTATION_ROTATE_90 -> false to 90f
        ExifInterface.ORIENTATION_TRANSVERSE -> true to 90f
        ExifInterface.ORIENTATION_ROTATE_270 -> false to 270f
        else -> return null
    }
    val matrix = Matrix().apply {
        if (mirrored) postScale(-1f, 1f)
        postRotate(degrees)
    }
    return Turn(matrix, degrees % 180f != 0f)
}

/**
 * Reads the picture in `file`, upright, no larger than about twice `size`:
 * a photo as the camera made it would not fit in memory many times.
 */
private fun decoded(file: String, size: IntSize): ImageBitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file, bounds)
    // A phone held upright still writes its photos lying down, with a note
    // to turn them, which the decoder leaves to us.
    val turn = turn(file)
    val (width, height) = if (turn?.sideways == true) size.height to size.width else size.width to size.height
    var sample = 1
    while (bounds.outWidth / (sample * 2) >= width * 2 && bounds.outHeight / (sample * 2) >= height * 2) sample *= 2
    val options = BitmapFactory.Options().apply {
        inSampleSize = sample
        // Kept where the screen is painted from: no copy in the memory of
        // the app, and none to make each time it is first drawn. A picture
        // there cannot be turned any more, so one that needs it goes later.
        inPreferredConfig = if (turn == null) Bitmap.Config.HARDWARE else Bitmap.Config.ARGB_8888
    }
    val read = BitmapFactory.decodeFile(file, options) ?: return null
    if (turn == null) return read.asImageBitmap()
    val upright = Bitmap.createBitmap(read, 0, 0, read.width, read.height, turn.matrix, true)
    if (upright !== read) read.recycle()
    val kept = upright.copy(Bitmap.Config.HARDWARE, false) ?: return upright.asImageBitmap()
    upright.recycle()
    return kept.asImageBitmap()
}

/**
 * The picture of an item (its cover, or with `art` the wide picture behind
 * it, with `still` the one of an episode itself and not of its series).
 * Until it is there its colours are shown, when the server told them.
 */
@Composable
fun Cover(item: Item, modifier: Modifier = Modifier, art: Boolean = false, still: Boolean = false) {
    if (art && item.art != null) {
        Picture(item.id, item.art, modifier, item.artBlur)
    } else if (still && item.still != null) {
        Picture(item.id, item.still, modifier, item.stillBlur)
    } else {
        Picture(item.id, item.cover, modifier, item.coverBlur)
    }
}

/**
 * The picture `key` of whatever the server knows as `id`: an item, or
 * someone of its cast. `blur` is a BlurHash of it. The server is asked for
 * no more than is painted.
 */
@Composable
fun Picture(id: String, key: String?, modifier: Modifier = Modifier, blur: String? = null) {
    FetchedPicture(key?.let { "$id|$it" }, blur, modifier) { size ->
        Core.bridge.cover(id, key!!, size.width.toUInt(), size.height.toUInt())
    }
}

/**
 * A picture the core fetches into a file: `fetch` gives the file for the
 * size it is painted at. `key` names the picture (nothing shows without
 * one); `blur` is a BlurHash of it, shown until the picture is there.
 */
@Composable
fun FetchedPicture(
    key: String?,
    blur: String?,
    modifier: Modifier = Modifier,
    scale: ContentScale = ContentScale.Crop,
    plain: Boolean = false,
    fetch: suspend (IntSize) -> String?,
) {
    // How large the picture is painted: known after the first layout.
    var size by remember { mutableStateOf(IntSize.Zero) }
    var bitmap by remember(key) { mutableStateOf<ImageBitmap?>(null) }
    // A picture that was in memory is there at once; one that had to be fetched fades in.
    val shown = remember(key) { Animatable(0f) }
    LaunchedEffect(key, size) {
        if (key == null || size.width == 0 || size.height == 0) return@LaunchedEffect
        val known = files.get(asked(key, size))?.let(pictures::get)
        if (known != null) {
            bitmap = known
            shown.snapTo(1f)
            return@LaunchedEffect
        }
        val file = try {
            fetch(size)
        } catch (err: BridgeException) {
            null
        } ?: return@LaunchedEffect
        files.put(asked(key, size), file)
        val fetched = pictures.get(file)
            ?: withContext(Dispatchers.IO) { decoded(file, size) }?.also { pictures.put(file, it) }
            ?: return@LaunchedEffect
        val first = bitmap == null
        bitmap = fetched
        if (first) shown.animateTo(1f, tween(220)) else shown.snapTo(1f)
    }
    Box(
        modifier
            .then(if (plain) Modifier else Modifier.background(MaterialTheme.colorScheme.surfaceVariant))
            .onSizeChanged { size = it },
    ) {
        if (blur != null && shown.value < 1f && !plain) BlurHash(blur, Modifier.fillMaxSize())
        bitmap?.let {
            Image(
                it,
                contentDescription = null,
                // One picture, with nothing over itself: it needs no place of its own to fade in.
                Modifier.fillMaxSize().graphicsLayer {
                    alpha = shown.value
                    compositingStrategy = CompositingStrategy.ModulateAlpha
                },
                contentScale = scale,
            )
        }
    }
}

/**
 * The colours of a picture, stretched over its place: what a BlurHash
 * stands for. Nothing when the text is not one.
 */
@Composable
fun BlurHash(blur: String, modifier: Modifier = Modifier) {
    // Worked out beside the thread that draws: a list that scrolls
    // needs many of them at once.
    val colours by produceState(blurs.get(blur), blur) {
        value = blurs.get(blur) ?: withContext(Dispatchers.Default) { blurred(blur) }
    }
    colours?.let {
        Image(
            it,
            contentDescription = null,
            modifier,
            contentScale = ContentScale.FillBounds,
            filterQuality = FilterQuality.Low,
        )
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
