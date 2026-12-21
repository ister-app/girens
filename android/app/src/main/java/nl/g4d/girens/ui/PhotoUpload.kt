package nl.g4d.girens.ui

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.PhotoUploaded
import java.io.File
import java.io.IOException

/** How far a batch of photos is on its way to the server. */
data class Uploading(val done: Int, val of: Int)

/**
 * What starts choosing photos and videos of this device to send to the
 * photos of the user, into `album` when one is named. The pictures are
 * chosen with the picker of Android, which hands over only what is chosen:
 * the app asks for no access to the rest.
 */
@Composable
fun rememberPhotoAdder(model: AppModel, album: String?): () -> Unit {
    val context = LocalContext.current.applicationContext
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(100)) { chosen ->
        if (chosen.isNotEmpty()) model.uploadPhotos(context, chosen, album)
    }
    return { picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
}

/** Shows how far the photos are that are being sent; nothing when none are. */
@Composable
fun UploadProgress(model: AppModel) {
    val uploading = model.uploading ?: return
    AlertDialog(
        // It goes on until it is done: a photo half sent is no use to anyone.
        onDismissRequest = {},
        confirmButton = {},
        text = {
            Column {
                LinearProgressIndicator(progress = { uploading.done.toFloat() / uploading.of }, Modifier.fillMaxWidth())
                Spacer(Modifier.height(16.dp))
                Text(stringResource(R.string.uploading_photos, (uploading.done + 1).coerceAtMost(uploading.of), uploading.of))
            }
        },
    )
}

/** A file to send, copied out of what the picker handed over. */
private class Picked(val file: File, val name: String, val takenMs: Long?)

/**
 * Copies what the picker gave to a file of the app: the core reads files,
 * and it reads this one twice, once for its hash and once to send it.
 */
private suspend fun picked(context: Context, uri: Uri, number: Int): Picked = withContext(Dispatchers.IO) {
    var name: String? = null
    var taken: Long? = null
    context.contentResolver.query(uri, null, null, null, null)?.use { row ->
        if (row.moveToFirst()) {
            fun long(column: String) = row.getColumnIndex(column).takeIf { it >= 0 && !row.isNull(it) }?.let { row.getLong(it) }
            name = row.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 }?.let { row.getString(it) }
            // When it was taken; the day the file was last written when the
            // device does not know, which a camera writes in seconds.
            taken = long("datetaken")?.takeIf { it > 0 } ?: long("date_modified")?.takeIf { it > 0 }?.let { it * 1000 }
        }
    }
    val dir = File(context.cacheDir, "upload").apply { mkdirs() }
    val file = File(dir, "photo-$number")
    val from = context.contentResolver.openInputStream(uri) ?: throw IOException("cannot read $uri")
    from.use { input -> file.outputStream().use { input.copyTo(it) } }
    Picked(file, name ?: "photo-$number", taken)
}

/** Sends `chosen` one after the other and tells how that went. */
suspend fun upload(context: Context, chosen: List<Uri>, album: String?, onProgress: (Uploading) -> Unit): String {
    var added = 0
    var known = 0
    var failed = 0
    chosen.forEachIndexed { index, uri ->
        onProgress(Uploading(index, chosen.size))
        var copy: File? = null
        try {
            val one = picked(context, uri, index)
            copy = one.file
            when (Core.bridge.uploadPhoto(one.file.path, one.name, one.takenMs, album)) {
                PhotoUploaded.ADDED -> added++
                PhotoUploaded.DUPLICATE -> known++
            }
        } catch (err: BridgeException) {
            failed++
        } catch (err: IOException) {
            failed++
        } finally {
            copy?.delete()
        }
    }
    val resources = context.resources
    return listOfNotNull(
        added.takeIf { it > 0 }?.let { resources.getQuantityString(R.plurals.photos_added, it, it) },
        known.takeIf { it > 0 }?.let { resources.getQuantityString(R.plurals.photos_known, it, it) },
        failed.takeIf { it > 0 }?.let { resources.getQuantityString(R.plurals.photos_failed, it, it) },
    ).joinToString(" · ")
}
