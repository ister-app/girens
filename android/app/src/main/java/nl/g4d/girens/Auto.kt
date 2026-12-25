package nl.g4d.girens

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.media.MediaDescription
import android.media.browse.MediaBrowser.MediaItem
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.os.Process
import android.service.media.MediaBrowserService
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Section
import nl.g4d.girens.core.Start
import java.io.File
import java.io.FileNotFoundException

/**
 * What there is to listen to, for a car (Android Auto) and whatever else
 * browses media on Android: the libraries with sound and the playlists.
 * What is chosen, or asked for by voice, plays through the session of
 * [Playback].
 */
class BrowseService : MediaBrowserService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    override fun onCreate() {
        super.onCreate()
        sessionToken = Playback.token
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    override fun onGetRoot(clientPackageName: String, clientUid: Int, rootHints: Bundle?): BrowserRoot {
        // Who is not known to show media for the user sees an empty shelf.
        if (!trusted(clientPackageName, clientUid)) return BrowserRoot(NOTHING, null)
        val extras = Bundle().apply {
            putBoolean("android.media.browse.CONTENT_STYLE_SUPPORTED", true)
            // Covers side by side for what opens, a list for what plays.
            putInt("android.media.browse.CONTENT_STYLE_BROWSABLE_HINT", 2)
            putInt("android.media.browse.CONTENT_STYLE_PLAYABLE_HINT", 1)
        }
        return BrowserRoot(ROOT, extras)
    }

    private fun trusted(name: String, uid: Int): Boolean {
        if (uid == Process.myUid() || uid == Process.SYSTEM_UID) return true
        // The name has to be that of the app that asks, not one it made up.
        return name in BROWSERS && packageManager.getPackagesForUid(uid)?.contains(name) == true
    }

    override fun onLoadChildren(parentId: String, result: Result<List<MediaItem>>) {
        if (parentId == NOTHING) return result.sendResult(emptyList())
        result.detach()
        scope.launch {
            result.sendResult(
                try {
                    if (Core.connected()) Shelf.children(this@BrowseService, parentId) else emptyList<MediaItem>().also { Playback.needsSignIn() }
                } catch (err: BridgeException) {
                    Log.w("girens", "Nothing to browse in $parentId: ${err.message}")
                    emptyList()
                },
            )
        }
    }

    companion object {
        const val ROOT = "root"
        private const val NOTHING = "nothing"

        /** The apps that show the user's media for them: the car, the system, the assistant, a watch. */
        private val BROWSERS = setOf(
            "com.google.android.projection.gearhead",
            "com.google.android.autosimulator",
            "com.google.android.carassistant",
            "com.google.android.googlequicksearchbox",
            "com.google.android.wearable.app",
            "com.android.systemui",
            "com.android.bluetooth",
            "com.google.android.bluetooth",
        )
    }
}

/**
 * The shelves a car browses. An id says what a shelf holds or what a tap
 * plays:
 *
 * - `root`: the libraries with sound and the playlists; a single library is
 *   opened up at once;
 * - `section:<id>`: a library, as its page in the app suggests it: where the
 *   user can go on, what was played last, played most, rated highest and
 *   added last, each a few covers under a line that opens all of them, and
 *   then everything it holds;
 * - `deck:<id>`, `newest:<id>`, `ranked:<id>|<recent, most or rated>`: all of
 *   one of those rows;
 * - `all:<id>`: everything of a library;
 * - `item:<id>`: an artist, an album, a book, a podcast or a playlist;
 * - `play:<id>`: plays an item (a track within its album);
 * - `list:<playlist>|<id>`: plays a playlist from one of its items on;
 * - `shuffle:<id>`: plays a whole library in any order.
 */
object Shelf {
    /** A car shows no more than this of a shelf anyway, and a long answer does not fit in one message. */
    private const val MOST = 400u

    /** How many covers a row of a library shows before the line that opens all of them. */
    private const val FEW = 6u

    /** How many a row holds when it is opened. */
    private const val ROW = 60u

    /** Shows one entry as a line (1) or as a cover beside the others (2), whatever its shelf does. */
    private const val SHOWN_AS = "android.media.browse.CONTENT_STYLE_SINGLE_ITEM_HINT"

    /** How what an entry opens is shown. */
    private const val OPENS_AS = "android.media.browse.CONTENT_STYLE_BROWSABLE_HINT"

    private fun Section.hasSound() = kind == Kind.ARTIST || id.startsWith("book-") || id.startsWith("podcast-")

    private fun Section.isMusic() = kind == Kind.ARTIST && !id.startsWith("book-") && !id.startsWith("podcast-")

    private fun Item.hasSound() = when (kind) {
        Kind.ARTIST -> true
        // What the server has yet to fetch cannot be played.
        Kind.TRACK -> !pending
        // A book that is only to be read has no chapters to hear.
        Kind.ALBUM -> !id.startsWith("book-") || (leafCount ?: 0u) > 0u
        Kind.PLAYLIST -> playlistKind != "video"
        else -> false
    }

    suspend fun children(service: BrowseService, parent: String): List<MediaItem> {
        val bridge = Core.bridge
        val (what, id) = parent.split(':', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
        return when (what) {
            BrowseService.ROOT -> {
                val sections = bridge.sections().filter { it.hasSound() }
                val playlists = line("playlists:", service.getString(R.string.playlists))
                // A single library is opened up at once: fewer taps on the road.
                val single = sections.singleOrNull()
                if (single != null) inSection(service, single) + playlists
                else sections.map { shelf("section:${it.id}", it.title) } + playlists
            }
            "section" -> {
                val section = bridge.sections().firstOrNull { it.id == id } ?: return emptyList()
                inSection(service, section)
            }
            "deck" -> bridge.sectionOnDeck(id).filter { it.hasSound() }.map { entry(it, null) }
            "newest" -> {
                val section = bridge.sections().firstOrNull { it.id == id } ?: return emptyList()
                bridge.sectionNewest(section.id, section.kind, ROW).filter { it.hasSound() }.map { entry(it, null) }
            }
            "ranked" -> {
                val (library, rank) = id.split('|', limit = 2).takeIf { it.size == 2 } ?: return emptyList()
                val section = bridge.sections().firstOrNull { it.id == library } ?: return emptyList()
                val discover = bridge.sectionDiscover(section.id, section.kind, ROW)
                when (rank) {
                    "recent" -> discover.recentlyPlayed
                    "most" -> discover.mostPlayed
                    "rated" -> discover.highestRated
                    else -> emptyList()
                }.filter { it.hasSound() }.map { entry(it, null) }
            }
            "all" -> all(id)
            "playlists" -> bridge.playlists().filter { it.hasSound() }.map { entry(it, null) }
            "item" -> {
                val item = bridge.item(id)
                if (item.kind == Kind.PLAYLIST) {
                    bridge.playlistItems(id, 0u, MOST).items.filter { it.hasSound() }.map { entry(it, item) }
                } else {
                    bridge.children(id).filter { it.hasSound() }.map { entry(it, null) }
                }
            }
            else -> emptyList()
        }
    }

    /**
     * A library as its page in the app suggests it: a row for where the user
     * can go on and for what was played last, played most, rated highest
     * and added last, and under them everything it holds.
     */
    private suspend fun inSection(service: BrowseService, section: Section): List<MediaItem> = coroutineScope {
        val bridge = Core.bridge
        // A row the server does not answer for is left out; the others show.
        fun row(ask: suspend () -> List<Item>) = async {
            try {
                ask().filter { it.hasSound() }
            } catch (err: BridgeException) {
                emptyList()
            }
        }
        val deck = row { bridge.sectionOnDeck(section.id) }
        val newest = row { bridge.sectionNewest(section.id, section.kind, FEW) }
        val discover = async {
            try {
                bridge.sectionDiscover(section.id, section.kind, FEW)
            } catch (err: BridgeException) {
                null
            }
        }
        val suggested = discover.await()
        val rows = few("deck:${section.id}", service.getString(R.string.continue_watching), deck.await()) +
            few("ranked:${section.id}|recent", service.getString(R.string.recently_played), suggested?.recentlyPlayed.orEmpty()) +
            few("ranked:${section.id}|most", service.getString(R.string.most_played), suggested?.mostPlayed.orEmpty()) +
            few("ranked:${section.id}|rated", service.getString(R.string.highest_rated), suggested?.highestRated.orEmpty()) +
            few("newest:${section.id}", service.getString(R.string.recently_added), newest.await())
        val everything = line(
            "all:${section.id}",
            service.getString(if (section.isMusic()) R.string.artists else R.string.all_of),
        )
        if (!section.isMusic()) return@coroutineScope rows + everything
        rows + everything + MediaItem(
            MediaDescription.Builder()
                .setMediaId("shuffle:${section.id}")
                .setTitle(service.getString(R.string.shuffle))
                .setExtras(Bundle().apply { putInt(SHOWN_AS, 1) })
                .build(),
            MediaItem.FLAG_PLAYABLE,
        )
    }

    /** A row of a library: a line that opens all of it, and its first few as covers. Nothing when it is empty. */
    private fun few(id: String, title: String, items: List<Item>): List<MediaItem> {
        val shown = items.filter { it.hasSound() }
        if (shown.isEmpty()) return emptyList()
        return listOf(line(id, title)) + shown.take(FEW.toInt()).map { entry(it, null, cover = true) }
    }

    /** A shelf as a line across the screen, between rows of covers; what it opens shows as covers. */
    private fun line(id: String, title: String) = MediaItem(
        MediaDescription.Builder()
            .setMediaId(id)
            .setTitle(title)
            .setExtras(
                Bundle().apply {
                    putInt(SHOWN_AS, 1)
                    putInt(OPENS_AS, 2)
                },
            )
            .build(),
        MediaItem.FLAG_BROWSABLE,
    )

    private suspend fun all(section: String): List<MediaItem> =
        Core.bridge.sectionItems(section, null, 0u, MOST, null).items.filter { it.hasSound() }.map { entry(it, null) }

    private fun shelf(id: String, title: String) =
        MediaItem(MediaDescription.Builder().setMediaId(id).setTitle(title).build(), MediaItem.FLAG_BROWSABLE)

    /**
     * An item as a car shows it; `playlist` is the playlist it was found in.
     * With `cover` it shows as a cover beside the others, also when it plays.
     */
    fun entry(item: Item, playlist: Item?, cover: Boolean = false): MediaItem {
        val plays = item.kind == Kind.TRACK
        val id = when {
            plays && playlist != null -> "list:${playlist.id}|${item.id}"
            plays -> "play:${item.id}"
            else -> "item:${item.id}"
        }
        val description = MediaDescription.Builder()
            .setMediaId(id)
            .setTitle(item.title)
            .setSubtitle(if (plays) item.grandparentTitle ?: item.parentTitle else item.parentTitle)
            .apply { item.cover?.let { setIconUri(Covers.address(item.id, it)) } }
            .apply { if (cover) setExtras(Bundle().apply { putInt(SHOWN_AS, 2) }) }
            .build()
        return MediaItem(description, if (plays) MediaItem.FLAG_PLAYABLE else MediaItem.FLAG_BROWSABLE)
    }

    /** What matches a search, the best first: only what can be listened to. */
    suspend fun found(query: String): List<Item> =
        Core.bridge.searchAll(query, null, 30u).filter { it.hasSound() }

    /** Plays what the id of an entry stands for. */
    suspend fun play(id: String) {
        val bridge = Core.bridge
        if (!Core.connected()) return Playback.needsSignIn()
        val (what, rest) = id.split(':', limit = 2).let { it[0] to it.getOrElse(1) { "" } }
        when (what) {
            // Nobody answers a question on the road: go on where it was left.
            "play", "item" -> bridge.play(rest, false, Start.Resume, false)
            "list" -> rest.split('|', limit = 2).takeIf { it.size == 2 }?.let { bridge.playPlaylistItem(it[0], it[1]) }
            "shuffle" -> bridge.playSection(rest, null, null, true)
        }
    }

    /** Plays what was asked for by voice; without words, some music. */
    suspend fun playSearched(query: String?) {
        val bridge = Core.bridge
        if (!Core.connected()) return Playback.needsSignIn()
        val wanted = query?.trim().orEmpty()
        val item = if (wanted.isEmpty()) null else found(wanted).firstOrNull()
        when {
            item != null -> bridge.play(item.id, false, Start.Resume, false)
            bridge.playerState().current != null -> bridge.resume()
            else -> bridge.sections().firstOrNull { it.isMusic() }?.let { bridge.playSection(it.id, null, null, true) }
        }
    }
}

/**
 * Hands the covers of the shelves to whoever shows them: a car reads a
 * picture from an address of this app, not from the server.
 */
class Covers : ContentProvider() {
    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val parts = uri.pathSegments
        if (parts.size != 2) throw FileNotFoundException(uri.toString())
        val file = try {
            runBlocking { Core.bridge.cover(parts[0], parts[1], 320u, 320u) }
        } catch (err: BridgeException) {
            null
        } catch (err: UninitializedPropertyAccessException) {
            null
        } ?: throw FileNotFoundException(uri.toString())
        return ParcelFileDescriptor.open(File(file), ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri) = "image/*"
    override fun query(uri: Uri, projection: Array<String>?, selection: String?, selectionArgs: Array<String>?, sortOrder: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<String>?) = 0

    companion object {
        private const val AUTHORITY = "nl.g4d.girens.covers"

        fun address(item: String, key: String): Uri =
            Uri.Builder().scheme("content").authority(AUTHORITY).appendPath(item).appendPath(key).build()
    }
}
