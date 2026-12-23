package nl.g4d.girens.ui

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewModelScope
import java.io.FileInputStream
import java.io.IOException
import java.nio.ByteBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.AdminUser
import nl.g4d.girens.core.AlbumMember
import nl.g4d.girens.core.AlbumMembers
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.PhotoAlbum
import nl.g4d.girens.core.PhotoFolderOwner
import nl.g4d.girens.core.ReportLine
import nl.g4d.girens.core.ReportSection
import nl.g4d.girens.core.ReportTone
import nl.g4d.girens.core.ServerDirectory
import nl.g4d.girens.core.UploadEntry
import nl.g4d.girens.core.UploadPlan
import nl.g4d.girens.core.UploadPreview

/** Asks the server again whenever one of `keys` changes; nothing until it answered, an empty list when it refused. */
@Composable
private fun <T> listed(model: AppModel, vararg keys: Any?, ask: suspend () -> List<T>): List<T>? {
    val answer by produceState<List<T>?>(null, *keys) {
        value = try {
            ask()
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            emptyList()
        }
    }
    return answer
}

/** The folders the photos are in, and who each is for: one user, everybody or nobody. */
@Composable
fun PhotoFoldersScreen(model: AppModel, padding: PaddingValues) {
    var version by remember { mutableIntStateOf(0) }
    val folders: List<PhotoFolderOwner>? = listed(model, version) { Core.bridge.photoFolderOwners() }
    val users: List<AdminUser> = listed(model, 0) { Core.bridge.adminUsers() }.orEmpty()
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Text(
            stringResource(R.string.photo_folders_hint),
            Modifier.padding(start = 4.dp, bottom = 12.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (folders == null) {
            SkeletonLines(4)
            return@Column
        }
        if (folders.isEmpty()) {
            SettingsGroup { AdminLine(stringResource(R.string.photo_folders_none), null) }
            return@Column
        }
        SettingsGroup {
            for ((index, folder) in folders.withIndex()) {
                if (index > 0) HorizontalDivider()
                var menu by remember { mutableStateOf(false) }
                val album = folder.album
                val owner = when {
                    album != null -> stringResource(R.string.photo_folder_of_album, album)
                    folder.forAll -> stringResource(R.string.for_everybody)
                    folder.ownerName != null -> stringResource(R.string.for_user, folder.ownerName.orEmpty())
                    else -> stringResource(R.string.for_nobody)
                }
                val about = listOf(
                    owner,
                    folder.place,
                    stringResource(R.string.photo_count, folder.photos.toInt()),
                ).joinToString(" • ")

                fun give(user: String?, all: Boolean) {
                    menu = false
                    model.act {
                        Core.bridge.setPhotoFolderOwner(folder.id, user, all)
                        version++
                    }
                }
                AdminLine(folder.name.ifEmpty { stringResource(R.string.photos_in_no_folder) }, about) {
                    // The folder of an album goes with the album.
                    if (album == null) {
                        Box {
                            IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.choose_owner)) }
                            DropdownMenu(menu, onDismissRequest = { menu = false }) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.for_everybody)) },
                                    trailingIcon = { if (folder.forAll) Icon(Icons.Default.Check, null) },
                                    onClick = { give(null, true) },
                                )
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.for_nobody)) },
                                    trailingIcon = { if (!folder.forAll && folder.ownerId == null) Icon(Icons.Default.Check, null) },
                                    onClick = { give(null, false) },
                                )
                                for (user in users) {
                                    DropdownMenuItem(
                                        text = { Text(user.name ?: user.email ?: user.id) },
                                        trailingIcon = { if (!folder.forAll && folder.ownerId == user.id) Icon(Icons.Default.Check, null) },
                                        onClick = { give(user.id, false) },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The directories of the libraries, each to have checked for files that are gone. */
@Composable
fun MissingFilesScreen(model: AppModel, padding: PaddingValues) {
    val directories: List<ServerDirectory>? = listed(model, 0) { Core.bridge.serverDirectories(null) }
    val checking = stringResource(R.string.checking_directory)
    val already = stringResource(R.string.already_checking)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Text(
            stringResource(R.string.missing_files_hint),
            Modifier.padding(start = 4.dp, bottom = 12.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (directories == null) {
            SkeletonLines(4)
            return@Column
        }
        SettingsGroup {
            for ((index, directory) in directories.withIndex()) {
                if (index > 0) HorizontalDivider()
                AdminLine(directory.name, directory.about) {
                    TextButton(
                        onClick = {
                            model.act {
                                val started = Core.bridge.checkMissingFiles(directory.node, directory.id)
                                model.messages.tryEmit(if (started) checking else already)
                            }
                        },
                    ) { Text(stringResource(R.string.check)) }
                }
            }
        }
    }
}

/** Files that are sent into a library, and how far that is. */
class LibraryUpload(val title: String) {
    enum class State { Running, Done, Failed, Stopped }

    var state by mutableStateOf(State.Running)
    var text by mutableStateOf("")
    var fraction by mutableStateOf(0f)
    var error: String? by mutableStateOf(null)
    var job: Job? = null
    var node: String? = null
    var session: String? = null
}

/** A file that was chosen to send: where it is within what was chosen, and where to read it. */
private class Chosen(val path: String, val size: Long, val uri: Uri)

/** What was chosen to send: the name of the folder, if it was one, and its files. */
private class Selection(val name: String, val files: List<Chosen>, val folder: Boolean)

/** The files in a folder the user chose and below it, by name; hidden ones are left out. */
private fun walk(context: Context, tree: Uri): Selection {
    val resolver = context.contentResolver
    val root = DocumentsContract.getTreeDocumentId(tree)
    val columns = arrayOf(
        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
        DocumentsContract.Document.COLUMN_DISPLAY_NAME,
        DocumentsContract.Document.COLUMN_MIME_TYPE,
        DocumentsContract.Document.COLUMN_SIZE,
    )
    val name = resolver.query(DocumentsContract.buildDocumentUriUsingTree(tree, root), columns, null, null, null)?.use {
        if (it.moveToFirst()) it.getString(1) else null
    } ?: root.substringAfterLast('/').substringAfterLast(':')
    val found = mutableListOf<Chosen>()

    fun children(document: String, within: String) {
        class Child(val id: String, val name: String, val folder: Boolean, val size: Long)
        val listed = mutableListOf<Child>()
        resolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, document), columns, null, null, null)?.use {
            while (it.moveToNext()) {
                val child = it.getString(1) ?: continue
                if (child.startsWith(".")) continue
                listed += Child(it.getString(0), child, it.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR, it.getLong(3))
            }
        }
        for (child in listed.sortedBy { it.name }) {
            val path = if (within.isEmpty()) child.name else "$within/${child.name}"
            if (child.folder) children(child.id, path)
            else found += Chosen(path, child.size, DocumentsContract.buildDocumentUriUsingTree(tree, child.id))
        }
    }
    children(root, "")
    return Selection(name, found, folder = true)
}

/** Files the user chose one by one, each under its own name. */
private fun single(context: Context, uris: List<Uri>): Selection {
    val files = uris.mapNotNull { uri ->
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use {
            if (it.moveToFirst()) Chosen(it.getString(0) ?: return@use null, it.getLong(1), uri) else null
        }
    }.sortedBy { it.path }
    // A film in a file of its own goes in a folder of the same name.
    return Selection(files.firstOrNull()?.path?.substringBeforeLast('.').orEmpty(), files, folder = false)
}

/** The bytes of a file from `offset` on, as many as asked for. */
private fun piece(context: Context, uri: Uri, offset: Long, length: Int): ByteArray {
    val descriptor = context.contentResolver.openFileDescriptor(uri, "r") ?: throw IOException("Cannot open $uri")
    descriptor.use { open ->
        FileInputStream(open.fileDescriptor).channel.use { channel ->
            channel.position(offset)
            val buffer = ByteBuffer.allocate(length)
            while (buffer.hasRemaining()) {
                if (channel.read(buffer) < 0) throw IOException("The file ended before it was all read")
            }
            return buffer.array()
        }
    }
}

/**
 * Sends the files of `plan` into the library, each in pieces from where the
 * device has it. It goes on when the page is left; [AppModel.libraryUpload]
 * tells how far it is.
 */
private fun AppModel.sendToLibrary(context: Context, plan: UploadPlan, sources: Map<String, Uri>, title: String) {
    val upload = LibraryUpload(title)
    libraryUpload = upload
    upload.node = plan.node
    upload.job = viewModelScope.launch {
        try {
            val session = Core.bridge.startUpload(plan)
            upload.session = session.id
            val files = session.files.filter { it.open }
            val all = files.sumOf { it.size.toLong() }
            var before = 0L
            var done = 0

            fun tell(of: Long) {
                upload.fraction = if (all > 0) ((before + of).toFloat() / all).coerceIn(0f, 1f) else 1f
                upload.text = Core.bridge.uploadProgressText(done.toUInt(), files.size.toUInt(), (before + of).toULong(), all.toULong())
            }
            tell(0)
            for (file in files) {
                val uri = sources[file.path] ?: throw IOException("${file.path} was not chosen")
                val size = file.size.toLong()
                var offset = file.received.toLong()
                while (offset < size) {
                    val length = minOf(file.piece.toLong(), size - offset).toInt()
                    val bytes = withContext(Dispatchers.IO) { piece(context, uri, offset, length) }
                    // The server says where the file goes on: not always right after this piece.
                    offset = Core.bridge.uploadPiece(plan.node, session.id, file.id, offset.toULong(), bytes).toLong()
                    tell(offset)
                }
                Core.bridge.finishUploadFile(plan.node, session.id, file.id)
                before += size
                done++
                tell(0)
            }
            upload.state = LibraryUpload.State.Done
            refreshLibrary()
        } catch (err: CancellationException) {
            throw err
        } catch (err: BridgeException) {
            upload.error = err.message
            upload.state = LibraryUpload.State.Failed
        } catch (err: IOException) {
            upload.error = err.message
            upload.state = LibraryUpload.State.Failed
        } catch (err: SecurityException) {
            upload.error = err.message
            upload.state = LibraryUpload.State.Failed
        }
    }
}

/** Stops what is being sent; the server throws away the files that were not finished. */
private fun AppModel.stopLibraryUpload() {
    val upload = libraryUpload ?: return
    upload.job?.cancel()
    upload.state = LibraryUpload.State.Stopped
    val session = upload.session ?: return
    act { Core.bridge.stopUpload(upload.node, session) }
}

/** The lines of a preview that matter most first, and no more of them than a phone shows well. */
private fun List<ReportLine>.shownFirst(most: Int = 200): List<ReportLine> =
    sortedBy { if (it.tone == ReportTone.GOOD) 1 else 0 }.take(most)

/**
 * Sending a folder or files into a library: where to, what the server would
 * make of every file before anything is sent, and then how far it is.
 */
@Composable
fun UploadScreen(model: AppModel, padding: PaddingValues) {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    // Photos are sent from the photos themselves, to who they belong to.
    val directories: List<ServerDirectory>? = listed(model, 0) { Core.bridge.serverDirectories(null).filter { it.kind != "PHOTO" } }
    var directory by remember { mutableStateOf<ServerDirectory?>(null) }
    var picked by remember { mutableStateOf<Selection?>(null) }
    var reading by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var under by remember { mutableStateOf("") }
    var bare by remember { mutableStateOf(false) }
    var overwrite by remember { mutableStateOf(false) }
    var preview by remember { mutableStateOf<UploadPreview?>(null) }
    var busy by remember { mutableStateOf(false) }
    // What the preview was of: anything else asks for a new one.
    val form = listOf(directory?.id, picked, name, under, bare, overwrite)
    LaunchedEffect(form) { preview = null }

    fun chosen(read: () -> Selection) {
        reading = true
        scope.launch {
            try {
                val found = withContext(Dispatchers.IO) { read() }
                picked = found
                name = found.name
                bare = false
            } catch (err: SecurityException) {
                model.messages.tryEmit(err.message.orEmpty())
            } finally {
                reading = false
            }
        }
    }
    val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        if (tree != null) chosen { walk(context, tree) }
    }
    val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) chosen { single(context, uris) }
    }

    fun plan(): UploadPlan? {
        val to = directory ?: return null
        val files = picked?.files?.takeIf { it.isNotEmpty() } ?: return null
        return UploadPlan(
            directory = to.id,
            node = to.node,
            under = under.trim().ifEmpty { null },
            name = if (bare) null else name.trim().ifEmpty { null },
            overwrite = overwrite,
            entries = files.map { UploadEntry(it.path, it.size.toULong()) },
        )
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        val upload = model.libraryUpload
        if (upload != null) {
            UploadState(model, upload)
            return@Column
        }
        Text(
            stringResource(R.string.upload_hint),
            Modifier.padding(start = 4.dp, bottom = 4.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        AdminHeading(stringResource(R.string.upload_where))
        if (directories == null) {
            SkeletonLines(4)
            return@Column
        }
        SettingsGroup {
            for ((index, one) in directories.withIndex()) {
                if (index > 0) HorizontalDivider()
                Column(
                    Modifier
                        .fillMaxWidth()
                        .alpha(if (one.writable) 1f else 0.5f)
                        .clickable(enabled = one.writable) { directory = one },
                ) {
                    AdminLine(one.name, one.about) {
                        if (directory?.id == one.id) Icon(Icons.Default.Check, stringResource(R.string.chosen), tint = MaterialTheme.colorScheme.primary)
                    }
                }
            }
        }
        AdminHeading(stringResource(R.string.upload_what))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { folderPicker.launch(null) }, Modifier.weight(1f), enabled = !reading) {
                Text(stringResource(R.string.choose_folder))
            }
            OutlinedButton(onClick = { filePicker.launch(arrayOf("*/*")) }, Modifier.weight(1f), enabled = !reading) {
                Text(stringResource(R.string.choose_files))
            }
        }
        val files = picked
        when {
            reading -> LinearProgressIndicator(Modifier.fillMaxWidth().padding(top = 12.dp))
            files != null -> Text(
                listOfNotNull(
                    files.name.takeIf { files.folder },
                    pluralStringResource(R.plurals.file_count, files.files.size, files.files.size),
                ).joinToString(" • "),
                Modifier.padding(start = 4.dp, top = 8.dp),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        if (files != null && !reading) {
            OutlinedTextField(
                name,
                { name = it },
                Modifier.fillMaxWidth().padding(top = 12.dp),
                singleLine = true,
                enabled = !bare,
                label = { Text(stringResource(R.string.upload_name)) },
                supportingText = { Text(stringResource(R.string.upload_name_about)) },
            )
            OutlinedTextField(
                under,
                { under = it },
                Modifier.fillMaxWidth().padding(top = 4.dp),
                singleLine = true,
                label = { Text(stringResource(R.string.upload_under)) },
                supportingText = { Text(stringResource(R.string.upload_under_about)) },
            )
            SettingsGroup {
                AdminLine(stringResource(R.string.upload_bare), stringResource(R.string.upload_bare_about)) {
                    Switch(bare, onCheckedChange = { bare = it })
                }
                HorizontalDivider()
                AdminLine(stringResource(R.string.upload_overwrite), stringResource(R.string.upload_overwrite_about)) {
                    Switch(overwrite, onCheckedChange = { overwrite = it })
                }
            }
            val wanted = plan()
            OutlinedButton(
                onClick = {
                    val asked = wanted ?: return@OutlinedButton
                    busy = true
                    scope.launch {
                        try {
                            preview = Core.bridge.uploadPreview(asked)
                        } catch (err: BridgeException) {
                            model.messages.tryEmit(err.message.orEmpty())
                        } finally {
                            busy = false
                        }
                    }
                },
                Modifier.fillMaxWidth().padding(top = 16.dp),
                enabled = wanted != null && !busy,
            ) { Text(stringResource(R.string.upload_preview)) }
            if (directory == null) {
                Text(
                    stringResource(R.string.upload_choose_directory),
                    Modifier.padding(start = 4.dp, top = 4.dp),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            preview?.let { found ->
                ReportView(listOf(ReportSection("", listOf(ReportLine(found.summary, "", ReportTone.PLAIN)))))
                if (found.folders.isNotEmpty()) ReportView(listOf(ReportSection(stringResource(R.string.upload_folders), found.folders)))
                val shown = found.files.shownFirst()
                ReportView(listOf(ReportSection(stringResource(R.string.upload_files), shown)))
                if (shown.size < found.files.size) {
                    Text(
                        stringResource(R.string.upload_more_files, found.files.size - shown.size),
                        Modifier.padding(start = 4.dp, top = 8.dp),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                MainButton(
                    onClick = {
                        val asked = wanted ?: return@MainButton
                        val sources = files.files.associate { it.path to it.uri }
                        model.sendToLibrary(context, asked, sources, asked.name ?: files.name)
                    },
                    Modifier.fillMaxWidth().padding(top = 16.dp),
                    enabled = wanted != null && found.count > 0u,
                ) { Text(pluralStringResource(R.plurals.upload_send_count, found.count.toInt(), found.count.toInt())) }
            }
        }
    }
}

/** How far what is being sent is, with stopping it; and when it ended, how. */
@Composable
private fun UploadState(model: AppModel, upload: LibraryUpload) {
    AdminHeading(upload.title.ifEmpty { stringResource(R.string.upload) })
    SettingsGroup {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val running = upload.state == LibraryUpload.State.Running
            Text(
                when (upload.state) {
                    LibraryUpload.State.Running -> stringResource(R.string.upload_running)
                    LibraryUpload.State.Done -> stringResource(R.string.upload_done)
                    LibraryUpload.State.Failed -> stringResource(R.string.upload_failed)
                    LibraryUpload.State.Stopped -> stringResource(R.string.upload_stopped)
                },
                style = MaterialTheme.typography.bodyLarge,
            )
            LinearProgressIndicator(progress = { upload.fraction }, Modifier.fillMaxWidth())
            if (upload.text.isNotEmpty()) {
                Text(upload.text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            upload.error?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error) }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                if (running) {
                    TextButton(onClick = { model.stopLibraryUpload() }) { Text(stringResource(R.string.stop)) }
                } else {
                    // What failed half-way is thrown away on the server, so that the same can be sent again.
                    TextButton(
                        onClick = {
                            if (upload.state == LibraryUpload.State.Failed) model.stopLibraryUpload()
                            model.libraryUpload = null
                        },
                    ) { Text(stringResource(R.string.close)) }
                }
            }
        }
    }
    if (upload.state == LibraryUpload.State.Running) {
        Text(
            stringResource(R.string.upload_goes_on),
            Modifier.padding(start = 4.dp, top = 8.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/** What somebody may do in an album, by the name the server knows it by. */
private val ROLES = listOf(
    "VIEWER" to R.string.role_viewer,
    "CONTRIBUTOR" to R.string.role_contributor,
    "MANAGER" to R.string.role_manager,
)

/** Who is in an album of photos and what each may do there, and letting others in. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AlbumMembersSheet(model: AppModel, album: PhotoAlbum, onClose: () -> Unit) {
    var version by remember { mutableIntStateOf(0) }
    val known by produceState<AlbumMembers?>(null, album.id, version) {
        value = try {
            Core.bridge.photoAlbumMembers(album.id)
        } catch (err: BridgeException) {
            model.messages.tryEmit(err.message.orEmpty())
            AlbumMembers(emptyList(), emptyList())
        }
    }

    fun set(member: AlbumMember, role: String?) {
        model.act {
            Core.bridge.setPhotoAlbumMember(album.id, member.id, role)
            version++
        }
    }
    ModalBottomSheet(onDismissRequest = onClose) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(bottom = 16.dp)) {
            Text(stringResource(R.string.members), Modifier.padding(horizontal = 16.dp), style = MaterialTheme.typography.titleMedium)
            Text(
                album.name,
                Modifier.padding(horizontal = 16.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            val all = known
            if (all == null) {
                SkeletonLines(3)
                return@Column
            }
            if (all.members.isEmpty()) {
                Text(
                    stringResource(R.string.members_none),
                    Modifier.padding(16.dp),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            for (member in all.members) {
                var menu by remember(member.id) { mutableStateOf(false) }
                val role = ROLES.firstOrNull { it.first == member.role }?.second
                AdminLine(member.name, role?.let { stringResource(it) } ?: member.role) {
                    Box {
                        IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
                        DropdownMenu(menu, onDismissRequest = { menu = false }) {
                            for ((id, title) in ROLES) {
                                DropdownMenuItem(
                                    text = { Text(stringResource(title)) },
                                    trailingIcon = { if (id == member.role) Icon(Icons.Default.Check, null) },
                                    onClick = { menu = false; set(member, id) },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.remove), color = MaterialTheme.colorScheme.error) },
                                onClick = { menu = false; set(member, null) },
                            )
                        }
                    }
                }
            }
            if (all.others.isNotEmpty()) {
                Text(
                    stringResource(R.string.members_add),
                    Modifier.padding(start = 16.dp, top = 16.dp, bottom = 4.dp),
                    style = MaterialTheme.typography.titleSmall,
                    color = MaterialTheme.colorScheme.primary,
                )
                for (other in all.others) {
                    AdminLine(other.name, null) {
                        // Who is let in looks; more is given afterwards.
                        TextButton(onClick = { set(other, "VIEWER") }) { Text(stringResource(R.string.add)) }
                    }
                }
            }
        }
    }
}
