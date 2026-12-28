package nl.g4d.girens.ui

import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import nl.g4d.girens.Core
import nl.g4d.girens.DownloadPrefs
import nl.g4d.girens.R
import nl.g4d.girens.SleepPrefs
import nl.g4d.girens.core.ArtistList
import nl.g4d.girens.core.Account
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.SavedView
import nl.g4d.girens.core.BookFile
import nl.g4d.girens.core.BookFormat
import nl.g4d.girens.core.BookInfo
import nl.g4d.girens.core.ComicLibrary
import nl.g4d.girens.core.ComicSeries
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.BrowserLogin
import nl.g4d.girens.core.CastMember
import nl.g4d.girens.core.DownloadEvent
import nl.g4d.girens.core.Event
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Kept
import nl.g4d.girens.core.PlayerEvent
import nl.g4d.girens.core.Photo
import nl.g4d.girens.core.PhotoAlbum
import nl.g4d.girens.core.PhotoConfig
import nl.g4d.girens.core.PhotoFilter
import nl.g4d.girens.core.PlayerState
import nl.g4d.girens.core.RemoteState
import nl.g4d.girens.core.Section
import nl.g4d.girens.core.ServerChoice
import nl.g4d.girens.core.ServerInfo
import nl.g4d.girens.core.Skippable
import nl.g4d.girens.core.Start
import nl.g4d.girens.core.SubtitlePictures

/** Where the app is between starting and showing a server. */
/** The steps of adding a server: its kind first, then the sign-in that kind has. */
enum class SignInStep { Choose, Plex, Ister, Jellyfin }

sealed interface Stage {
    data object Starting : Stage
    data object SignIn : Stage
    /** Signing in through the browser; `plex` tells where. */
    data class Waiting(val login: BrowserLogin, val plex: Boolean) : Stage
    data class ChooseServer(val servers: List<ServerChoice>) : Stage
    /** The servers that are signed in on this device, to choose from. */
    data object Servers : Stage
    /** What is kept on this device, without a server. */
    data object Offline : Stage
    data class Connected(val server: ServerInfo) : Stage
}

/** The parts of a server, each with pages of its own above it. */
enum class Tab { Home, Search, Library, Settings }

/** A page above the first one of a tab. */
sealed interface Page {
    data class Library(val section: Section) : Page
    data class Details(val item: Item) : Page
    /** One of the pages behind the settings. */
    data class Settings(val part: SettingsPart) : Page
    /** Some of the photos: an album, a folder, a place, the favourites or the trash. */
    data class Photos(val title: String, val filter: PhotoFilter, val album: PhotoAlbum? = null) : Page

    /** A series of comics with its volumes. */
    data class Series(val series: ComicSeries) : Page

    /** What the server knows about the file of a film or an episode. */
    data class FileOnServer(val item: String) : Page

    /** What fits a view the user keeps. */
    data class View(val view: SavedView) : Page
}

/** The photos that are looked at one by one, and which of them shows. */
/** A book that is being read, and the file of it that is open. */
data class Reading(val book: BookInfo, val file: BookFile)

data class PhotoViewer(val photos: List<Photo>, val index: Int, val album: PhotoAlbum? = null)

enum class SettingsPart {
    Playback, Sleep, Language, Sharing, Downloads, PhotoBackup, NowPlaying, Devices, About, Server, Users, Activity,
    Diagnostics, FailedWork, Incomplete, Upkeep, ServerFile, NodeSettings, MissingFiles, PhotoFolders, Upload,
}

/** What plays, as the pages show it. */
data class Playing(
    val item: Item,
    val video: Boolean,
    val loading: Boolean,
    val paused: Boolean = false,
    val positionMs: Long = 0,
    val skippable: Skippable? = null,
)

/** How near its end an item is when stopping there counts as having played it out. */
private const val ENDING_MS = 8000L

/** How good the copy of a video is that the user keeps: the file as it is, or converted to a height. */
data class KeepQuality(val height: UInt?) {
    companion object {
        val all = listOf(KeepQuality(null), KeepQuality(720u), KeepQuality(480u))
    }
}

/** How many episodes of a series the user may ask to keep. */
val keepCounts = listOf(1, 2, 3, 5, 10)

/** How long after the server was asked to fetch an episode the pages ask again. */
private const val FETCH_WAIT_MS = 5000L

class AppModel : ViewModel() {
    private val bridge get() = Core.bridge

    var stage: Stage by mutableStateOf(Stage.Starting)
        private set

    /** Something is being asked of the server for the whole screen. */
    var busy by mutableStateOf(false)
        private set

    /** The servers that are signed in, as the overview lists them. */
    var accounts: List<Account> by mutableStateOf(emptyList())
        private set

    /** Whether each of them answers; absent while that is being asked. */
    val reachable = mutableStateMapOf<String, Boolean>()

    /** The server that is connected, also while the overview is in front. */
    private var connectedTo: Stage.Connected? = null

    var tab by mutableStateOf(Tab.Home)
        private set

    private val stacks = Tab.entries.associateWith { mutableStateListOf<Page>() }

    /** The pages above the first one of the tab that shows. */
    val pages get() = stacks.getValue(tab)

    /** The libraries of the server. */
    var sections: List<Section> by mutableStateOf(emptyList())
        private set

    /** The library the library tab shows; the first one while `null`. */
    var librarySection: Section? by mutableStateOf(null)

    /** Whether the library tab shows the whole library, not what to discover. */
    var browsing by mutableStateOf(false)

    /** The server the library tab showed last: another one opens on what there is to discover. */
    var libraryServer: String? = null

    /** The order each library is browsed in, by its uuid and what it is browsed by; asked when shown. */
    val sorts = mutableStateMapOf<Pair<String, Kind?>, String>()

    /** What each library is browsed by, by its uuid; asked when shown. */
    val views = mutableStateMapOf<String, Kind>()

    /** Counts up when the library tab is to ask the server again. */
    var libraryVersion by mutableStateOf(0)
        private set

    /** What is being searched for. */
    var query by mutableStateOf("")

    /** The library that is searched; all of them while `null`. */
    var searchSection: Section? by mutableStateOf(null)

    var playing: Playing? by mutableStateOf(null)
        private set

    /** The player with its queue and streams, renewed when they change. */
    var player: PlayerState? by mutableStateOf(null)
        private set

    /** Whether what plays starts over when it ends. */
    var repeat by mutableStateOf(false)
        private set

    /** How fast it plays, 1.0 being as it was made. */
    var speed by mutableStateOf(1.0)
        private set

    /** The subtitles that are pictures, to draw over the video now. */
    var subtitles: SubtitlePictures? by mutableStateOf(null)
        private set

    /** When playback pauses by itself, on the clock of `SystemClock.elapsedRealtime`. */
    var sleepAt: Long? by mutableStateOf(null)
        private set

    private var sleep: Job? = null

    /** How many items still play before playback pauses by itself, the one that plays among them. */
    var sleepItems: Int? by mutableStateOf(null)
        private set

    /** Whether playback is going to pause by itself. */
    val sleeps get() = sleepAt != null || sleepItems != null

    /** Whether playback begins from nothing: then the timer may start by itself. */
    private var begins = false

    /** The item that began to play last, to count the ones that follow it. */
    private var started: String? = null

    /** Pauses once so many items have played, the one that plays among them; `null` lets it play on. */
    fun sleepAfter(items: Int?) {
        sleepIn(null)
        sleepItems = items
    }

    /** Starts the timer as the user set it for the night, when it is night and none runs. */
    private fun sleepByItself() {
        if (sleeps || !SleepPrefs.auto || !SleepPrefs.isNight()) return
        if (SleepPrefs.countsItems) {
            sleepAfter(SleepPrefs.items)
            messages.tryEmit(SleepPrefs.plural(R.plurals.sleep_started_items, SleepPrefs.items))
        } else {
            sleepIn(SleepPrefs.minutes)
            messages.tryEmit(SleepPrefs.text(R.string.sleep_started, SleepPrefs.minutes))
        }
    }

    /** Pauses what plays after so many minutes; `null` lets it play on. */
    fun sleepIn(minutes: Int?) {
        sleep?.cancel()
        sleepItems = null
        sleepAt = minutes?.let { SystemClock.elapsedRealtime() + it * 60_000L }
        sleep = minutes?.let {
            viewModelScope.launch {
                delay(it * 60_000L)
                sleepAt = null
                guarded { bridge.pause() }
            }
        }
    }

    /** Whether the server has photos, and what goes with them. */
    var photoConfig: PhotoConfig? by mutableStateOf(null)
        private set

    /**
     * What the settings show of the server: asked once when it is connected, so
     * that no lines come into the page while it is looked at.
     */
    var serverSettings by mutableStateOf(ServerSettings())
        private set

    /** Whether the library tab shows the photos rather than a library. */
    var inPhotos by mutableStateOf(false)

    /** Counts up when photos were changed: marked, moved to the trash, put in an album. */
    var photosVersion by mutableStateOf(0)
        private set

    /** The libraries of comics of the server, which are browsed by series. */
    var comicLibraries: List<ComicLibrary> by mutableStateOf(emptyList())
        private set

    /** The library of comics the library tab shows, rather than a library of items. */
    var inComics: ComicLibrary? by mutableStateOf(null)

    /** The book that fills the screen, while one is read. */
    var reading: Reading? by mutableStateOf(null)

    /** Opens what there is to read of a book: the text rather than the pictures of its pages. */
    fun read(book: BookInfo) {
        val file = book.files.firstOrNull { it.format == BookFormat.EPUB }
            ?: book.files.firstOrNull { it.format != BookFormat.OTHER }
            ?: return
        reading = Reading(book, file)
    }

    /** The last of a queue of music that ran out: what to suggest more after. */
    var ended: Item? by mutableStateOf(null)

    /** The item a session is being chosen for, to add it to its queue. */
    var addsToSession: Item? by mutableStateOf(null)

    /** The item whose cover or background is being chosen. */
    var choosesArtwork: Item? by mutableStateOf(null)

    /** The item whose times it was played are shown. */
    var showsHistory: Item? by mutableStateOf(null)

    /** The item a playlist is being chosen for, to add it to. */
    var picksPlaylist: Item? by mutableStateOf(null)

    /** The dynamic playlist whose rules are being made or changed. */
    var editsSmart: SmartEditing? by mutableStateOf(null)

    /** The library whose views are listed, to open one of. */
    var showsViews: Section? by mutableStateOf(null)

    /** A view whose rules are being set. */
    var editsView: ViewEditing? by mutableStateOf(null)

    /** Counts up when the views the user keeps changed. */
    var viewsVersion by mutableStateOf(0)

    /** Whether the server keeps views: only an Ister server does. */
    val canViews get() = account?.kind == AccountKind.ISTER

    /** Shows a view that was just kept: a new one on its own page, a changed one where it was open. */
    fun viewKept(view: SavedView, new: Boolean) {
        viewsVersion++
        val at = pages.indexOfLast { it is Page.View && it.view.id == view.id }
        when {
            at >= 0 -> pages[at] = Page.View(view)
            new -> open(Page.View(view))
        }
    }

    /** What is being sent into a library, while and after it is sent. */
    var libraryUpload: LibraryUpload? by mutableStateOf(null)

    /** Whether the server keeps playlists that hold whatever fits their rules. */
    val canSmartPlaylists get() = connectedTo?.server?.canSmartPlaylists == true

    /** Asks the rules of a dynamic playlist and shows them to change. */
    fun editSmart(playlist: Item) {
        act {
            val known = bridge.smartPlaylist(playlist.id)
            if (known != null) editsSmart = SmartEditing(playlist, known)
            else messages.tryEmit(SleepPrefs.text(R.string.smart_only_on_server))
        }
    }

    /** Changes what the server holds (a playlist, say) and has the pages ask again. */
    fun change(work: suspend () -> Unit) {
        act {
            work()
            homeVersion++
        }
    }

    /** The photos that fill the screen, when one was opened. */
    var viewer: PhotoViewer? by mutableStateOf(null)

    /** Changes photos and has whoever lists them ask again. */
    /** How far the photos are that are being sent to the server; `null` when none are. */
    var uploading: Uploading? by mutableStateOf(null)
        private set

    /** Sends photos and videos of this device to the photos of the user. */
    fun uploadPhotos(context: android.content.Context, chosen: List<android.net.Uri>, album: String?) {
        if (uploading != null) return
        uploading = Uploading(0, chosen.size)
        viewModelScope.launch {
            val said = try {
                upload(context, chosen, album) { uploading = it }
            } finally {
                uploading = null
            }
            photosVersion++
            if (said.isNotEmpty()) messages.tryEmit(said)
        }
    }

    fun changePhotos(work: suspend () -> Unit) {
        act {
            work()
            photosVersion++
        }
    }

    /** What plays elsewhere and which other players there are. */
    var remote: RemoteState? by mutableStateOf(null)
        private set

    /** How loud what plays in place of this device is, 0 to 100, once it was changed here. */
    var castVolume by mutableStateOf<Int?>(null)
        private set

    /** Counts the presses on the volume buttons meant for the Chromecast: the interface shows how loud it is then. */
    var castVolumeShown by mutableIntStateOf(0)

    /** Sets how loud the Chromecast is that plays in place of this device. */
    fun setCastVolume(volume: Int) {
        val to = volume.coerceIn(0, 100)
        castVolume = to
        act { Core.bridge.setVolume(to) }
    }

    /** One step louder or softer, as the buttons on the side of the device ask. */
    fun stepCastVolume(up: Boolean) {
        val now = castVolume ?: player?.volume ?: 50
        setCastVolume(now + if (up) 5 else -5)
    }

    /** Whether copies are being fetched. */
    var downloading by mutableStateOf(false)
        private set

    /** How far the copy of each item is, from 0 to 1; absent when not known. */
    val downloadProgress = mutableStateMapOf<String, Float>()

    /** Counts up when what is kept on this device changed. */
    var downloadsVersion by mutableStateOf(0)
        private set

    /** What is kept on this device changed: the pages that list it ask again. */
    fun keptChanged() {
        downloadsVersion++
    }

    private suspend fun refreshRemote() {
        val before = elsewhere()
        remote = try {
            bridge.remoteState()
        } catch (err: BridgeException) {
            null
        }
        // How loud the one before was says nothing of the next.
        if (elsewhere() != before) castVolume = null
    }

    /** Keeps nothing on this device any more: no item and no book. */
    fun keepNothing() {
        act {
            bridge.cancelDownloads()
            for (entry in bridge.kept()) bridge.stopKeeping(entry.id)
            for (book in bridge.keptBooks()) bridge.forgetBook(book.fileId)
            bridge.runDownloads()
            downloadsVersion++
        }
    }

    /** Keeps an item on this device, or no longer. */
    /**
     * Keeps an item on this device, or no longer. With [next], only so many
     * episodes from where the user is, which make room as they are watched.
     */
    fun keep(item: Item, keep: Boolean, next: Int? = null, quality: KeepQuality? = null) {
        act {
            if (keep) {
                // A video is kept as asked; music goes by the setting for smaller copies.
                val converted = quality?.let { it.height != null } ?: DownloadPrefs.smaller
                bridge.keep(
                    Kept(
                        item.id,
                        converted = converted,
                        onlyUnwatched = next != null,
                        maxItems = next?.toUInt(),
                        height = quality?.height,
                    ),
                )
            } else {
                bridge.stopKeeping(item.id)
            }
            // Taking away needs no network; fetching may have to wait for one.
            if (!keep || DownloadPrefs.mayRun()) {
                bridge.runDownloads()
            } else {
                messages.tryEmit(SleepPrefs.text(R.string.download_waits_for_wifi))
            }
            downloadsVersion++
        }
    }

    private fun hear(event: DownloadEvent) {
        when (event) {
            is DownloadEvent.Busy -> {
                downloading = event.busy
                if (!event.busy) downloadProgress.clear()
                downloadsVersion++
            }
            is DownloadEvent.Progress -> event.fraction?.let { downloadProgress[event.id] = it.toFloat() }
            is DownloadEvent.Ended -> {
                downloadProgress.remove(event.item.id)
                downloadsVersion++
            }
            is DownloadEvent.ListChanged -> downloadsVersion++
            // Something was watched or played that another copy follows.
            is DownloadEvent.Wanted -> if (DownloadPrefs.mayRun()) act { bridge.runDownloads() }
            else -> {}
        }
    }

    /** Whether the player fills the screen. */
    var playerOpen by mutableStateOf(false)

    /** Whether the app is a small window above other apps, with only the video in it. */
    var small by mutableStateOf(false)

    /** Whether the app shows on a television; told by what shows it. */
    var television = false

    /** How many keys were pressed: a page that waits to give the remote a place sees by it that the user went on. */
    var pressed = 0L

    /** An item that was partly watched and asks where to start. */
    var asksResume: Item? by mutableStateOf(null)
        private set

    /** Sentences for the user. */
    val messages = MutableSharedFlow<String>(extraBufferCapacity = 8)

    /** Pages to open in the browser. */
    val browse = MutableSharedFlow<String>(extraBufferCapacity = 2)

    /** Counts up when what the start page shows may have changed. */
    var homeVersion by mutableStateOf(0)
        private set

    private var login: Job? = null

    init {
        viewModelScope.launch { Core.events.collect(::hear) }
        viewModelScope.launch {
            // A car may have connected before the app came on screen: what
            // plays for it is not to be connected anew.
            val there = Core.connecting.withLock {
                val there = try {
                    bridge.server() != null
                } catch (err: BridgeException) {
                    false
                }
                if (!there) start()
                there
            }
            if (there) connected()
        }
    }

    /** Does `work`, and tells the user when it fails. */
    fun act(work: suspend () -> Unit) {
        viewModelScope.launch { guarded(work) }
    }

    private suspend fun guarded(work: suspend () -> Unit): Boolean = try {
        work()
        true
    } catch (err: CancellationException) {
        throw err
    } catch (err: BridgeException) {
        Log.w("girens", "${err.javaClass.simpleName}: ${err.message}")
        messages.tryEmit(err.message ?: err.javaClass.simpleName)
        false
    }

    /** Whether the last start ended on a server that did not answer, rather than on one that refused. */
    private var unreachable = false

    private suspend fun start() {
        unreachable = false
        try {
            bridge.prepare()
            loadAccounts()
            if (accounts.none { it.active }) {
                stage = if (accounts.isEmpty()) Stage.SignIn else Stage.Servers
                return
            }
            bridge.restoreAccount()
            if (bridge.connectStoredServer()) {
                connected()
                return
            }
        } catch (err: BridgeException.Network) {
            messages.tryEmit(err.message.orEmpty())
            unreachable = true
            toOverview()
            return
        } catch (err: BridgeException) {
            // Choosing or signing in again is what is left.
        }
        chooseOrSignIn()
    }

    private suspend fun loadAccounts() {
        accounts = try {
            bridge.accounts()
        } catch (err: BridgeException) {
            emptyList()
        }
    }

    /** Asks each server whether it answers, for the overview. */
    private fun checkReachable() {
        reachable.clear()
        for (account in accounts) {
            viewModelScope.launch {
                reachable[account.id] = try {
                    bridge.accountReachable(account.id)
                } catch (err: BridgeException) {
                    false
                }
            }
        }
    }

    /** To the overview of the servers; what is connected stays so. */
    fun toOverview() {
        viewModelScope.launch {
            loadAccounts()
            stage = if (accounts.isEmpty()) Stage.SignIn else Stage.Servers
            checkReachable()
        }
    }

    /** Where going back from the overview or from adding a server leads. */
    private val behindOverview: Stage?
        get() {
            val server = connectedTo
            return when {
                stage == Stage.Servers -> server
                stage == Stage.SignIn && signInStep != SignInStep.Choose -> Stage.SignIn
                stage == Stage.SignIn && accounts.isNotEmpty() -> Stage.Servers
                stage is Stage.ChooseServer -> server ?: Stage.Servers.takeIf { accounts.size > 1 }
                else -> null
            }
        }

    val canLeaveOverview get() = behindOverview != null

    /** Away from the overview or from adding a server, to where one was. */
    fun leaveOverview() {
        // From signing in to one kind of server back to choosing the kind.
        if (stage == Stage.SignIn && signInStep != SignInStep.Choose) {
            signInStep = SignInStep.Choose
            return
        }
        behindOverview?.let { stage = it }
    }

    /** How far adding a server is: choosing its kind, or signing in to one. */
    var signInStep by mutableStateOf(SignInStep.Choose)

    /** The name of the server that is connected, for the overview. */
    val connectedName get() = connectedTo?.server?.name

    fun addServer() {
        signInStep = SignInStep.Choose
        stage = Stage.SignIn
    }

    /** To what is kept on this device, for when no server answers. */
    fun toOffline() {
        stage = Stage.Offline
    }

    /** Opens one of the servers of the overview. */
    fun openAccount(account: Account) {
        val server = connectedTo
        if (account.active && server != null) {
            stage = server
            return
        }
        stage = Stage.Starting
        viewModelScope.launch {
            forget()
            guarded { bridge.switchAccount(account.id) }
            start()
            // An Ister server that answers but lets nobody in: the sign-in
            // to it ran out, and signing in again is what opens it.
            val address = account.serverUrl
            if (stage == Stage.Servers && !unreachable && account.kind == AccountKind.ISTER && address != null) {
                signInIster(address)
            }
            // A Jellyfin server that no longer takes the session: its
            // address and the name are filled in to sign in again.
            if (stage == Stage.Servers && !unreachable && account.kind == AccountKind.JELLYFIN && address != null) {
                jellyfinAgain = address to account.name
                signInStep = SignInStep.Jellyfin
                stage = Stage.SignIn
            }
        }
    }

    /** Forgets a server and its sign-in on this device. */
    fun removeAccount(account: Account) {
        viewModelScope.launch {
            if (account.active) forget()
            guarded { bridge.removeAccount(account.id) }
            toOverview()
        }
    }

    /** Nothing is connected any more, or is about not to be. */
    private fun forget() {
        connectedTo = null
        serverSettings = ServerSettings()
        playing = null
        playerOpen = false
        sections = emptyList()
        librarySection = null
        searchSection = null
        sorts.clear()
        views.clear()
        query = ""
        stacks.values.forEach { it.clear() }
        tab = Tab.Home
    }

    private suspend fun chooseOrSignIn() {
        val servers = try {
            bridge.servers()
        } catch (err: BridgeException) {
            emptyList()
        }
        loadAccounts()
        stage = when {
            servers.size == 1 -> return connect(servers.first().id)
            servers.isNotEmpty() -> Stage.ChooseServer(servers)
            accounts.isNotEmpty() -> Stage.Servers
            else -> Stage.SignIn
        }
        if (stage == Stage.Servers) checkReachable()
    }

    private suspend fun connected() {
        // What another server answered is not what this one has.
        Answers.clear()
        val server = bridge.server() ?: return chooseOrSignIn()
        forget()
        loadAccounts()
        val now = Stage.Connected(server)
        connectedTo = now
        stage = now
        homeVersion++
        refreshPlayer()
        // Music goes on when the app is left with the back button: come back
        // to, the app shows what plays, as it did.
        val current = player?.current
        if (playing == null && current != null && !current.isVideo()) {
            val state = player
            playing = Playing(current, video = false, loading = false, paused = state?.paused == true, positionMs = state?.positionMs?.toLong() ?: 0L)
        }
        refreshRemote()
        inPhotos = false
        viewer = null
        inComics = null
        reading = null
        // Comics are only for reading, which a television is too far away for.
        comicLibraries = try {
            if (Core.tv) emptyList() else bridge.comicLibraries()
        } catch (err: BridgeException) {
            emptyList()
        }
        photoConfig = try {
            bridge.photoConfig()
        } catch (err: BridgeException) {
            null
        }
        downloading = try {
            bridge.downloadsBusy()
        } catch (err: BridgeException) {
            false
        }
        sections = try {
            bridge.sections()
        } catch (err: BridgeException) {
            emptyList()
        }
        loadServerSettings()
    }

    /**
     * Asks the server again which pages of the settings it has. An answer that
     * did not come leaves what was known, so that a page loses no lines over it.
     */
    fun refreshServerSettings() = act { loadServerSettings() }

    private suspend fun loadServerSettings() {
        val server = connectedTo
        val known = serverSettings
        val admin = try {
            bridge.isAdmin()
        } catch (err: BridgeException) {
            known.admin
        }
        val found = ServerSettings(
            // Only a server that keeps settings with the account has pages for them.
            account = try {
                bridge.accountSettings() != null
            } catch (err: BridgeException) {
                known.account
            },
            admin = admin,
            // A server that tells what went wrong on it has a page for that too.
            diagnostics = admin && try {
                bridge.hasDiagnostics()
            } catch (err: BridgeException) {
                known.diagnostics
            },
        )
        // Another server may have been connected while this one answered.
        if (connectedTo === server) serverSettings = found
    }

    /** Whether the server lets the user keep copies on this device. */
    val canDownload get() = connectedTo?.server?.canDownload == true

    /** The account whose server is connected. */
    val account get() = accounts.firstOrNull { it.active }

    fun connect(server: String) {
        viewModelScope.launch {
            busy = true
            val done = guarded { bridge.connectServer(server) }
            busy = false
            if (done) connected()
        }
    }

    fun signInPlex() {
        login = viewModelScope.launch {
            guarded {
                val started = bridge.startPlexLogin()
                stage = Stage.Waiting(started, plex = true)
                // A television has no browser: the page is shown as a code to scan.
                if (!Core.tv) browse.tryEmit(started.url)
                while (!bridge.finishPlexLogin()) delay(2000)
                chooseOrSignIn()
            }
            if (stage is Stage.Waiting) stage = Stage.SignIn
        }
    }

    /** Signs in at plex.tv without the browser; `code` is empty without two-factor authentication. */
    fun signInPlexPassword(name: String, password: String, code: String) {
        viewModelScope.launch {
            busy = true
            val done = guarded { bridge.plexPasswordLogin(name.trim(), password, code.trim()) }
            busy = false
            if (done) chooseOrSignIn()
        }
    }

    /** Connects to a Plex server by its address and a token, without a plex.tv account. */
    fun connectPlexServer(url: String, token: String) {
        viewModelScope.launch {
            busy = true
            val done = guarded { bridge.connectUrl(url.trim(), token.trim()) }
            busy = false
            if (done) connected()
        }
    }

    /** The name of the Ister server at `address`, or `null` when none answers there. */
    suspend fun findIster(address: String): String? = try {
        bridge.findIster(address.trim())
    } catch (err: BridgeException) {
        null
    }

    fun signInIster(address: String) {
        login = viewModelScope.launch {
            busy = true
            guarded {
                // A television has no browser for the provider to come back
                // to: there the user signs in on another device, with a code.
                val started = if (Core.tv) bridge.startIsterDeviceLogin(address.trim()) else bridge.startIsterLogin(address.trim())
                busy = false
                stage = Stage.Waiting(started, plex = false)
                if (!Core.tv) browse.tryEmit(started.url)
                bridge.finishIsterLogin()
                connected()
            }
            busy = false
            if (stage is Stage.Waiting) stage = Stage.SignIn
        }
    }

    /** The address and the name of a Jellyfin account whose session ran out, to sign in again. */
    var jellyfinAgain by mutableStateOf<Pair<String, String>?>(null)

    /** The code of a Jellyfin server that waits to be approved on another device. */
    var jellyfinCode by mutableStateOf<String?>(null)
        private set

    /** The Jellyfin server at `address`, or `null` when none answers there. */
    suspend fun findJellyfin(address: String): nl.g4d.girens.core.JellyfinFound? = try {
        bridge.findJellyfin(address.trim())
    } catch (err: BridgeException) {
        null
    }

    /** Signs in with a name and a password; `refused` is what to say when the server takes neither. */
    fun signInJellyfin(address: String, name: String, password: String, refused: String) {
        viewModelScope.launch {
            busy = true
            val done = try {
                bridge.jellyfinLogin(address.trim(), name.trim(), password)
                true
            } catch (err: BridgeException.Unauthorized) {
                messages.tryEmit(refused)
                false
            } catch (err: BridgeException) {
                Log.w("girens", "${err.javaClass.simpleName}: ${err.message}")
                messages.tryEmit(err.message ?: err.javaClass.simpleName)
                false
            }
            busy = false
            if (done) {
                jellyfinAgain = null
                connected()
            }
        }
    }

    /** Signs in with a code (Quick Connect), which is shown until it was approved elsewhere. */
    fun signInJellyfinCode(address: String) {
        login = viewModelScope.launch {
            busy = true
            guarded {
                jellyfinCode = bridge.startJellyfinCode(address.trim())
                busy = false
                while (!bridge.finishJellyfinCode()) delay(2000)
                jellyfinCode = null
                jellyfinAgain = null
                connected()
            }
            busy = false
            jellyfinCode = null
        }
    }

    fun cancelJellyfinCode() {
        login?.cancel()
        jellyfinCode = null
        busy = false
        act { bridge.cancelLogin() }
    }

    fun cancelSignIn() {
        login?.cancel()
        stage = Stage.SignIn
        act { bridge.cancelLogin() }
    }

    /** To the list of servers of the account, to use another. */
    fun otherServer() {
        viewModelScope.launch {
            val servers = try {
                bridge.servers()
            } catch (err: BridgeException) {
                emptyList()
            }
            if (servers.isNotEmpty()) stage = Stage.ChooseServer(servers)
        }
    }

    fun signOut() {
        account?.let(::removeAccount)
    }

    /** Something on the server changed that pages show. */
    fun changed() {
        homeVersion++
    }

    fun open(page: Page) {
        // A chapter stands for its book, which is what it opens: a book is
        // taken as a whole.
        val book = (page as? Page.Details)?.item?.takeIf { it.isChapter() }?.parentId
        if (book != null) {
            act { pages.add(Page.Details(bridge.item(book))) }
            return
        }
        pages.add(page)
    }

    /** Has the page of `item` show its new name. */
    fun renamed(item: Item, name: String) {
        val at = pages.indexOfLast { it is Page.Details && it.item.id == item.id }
        if (at >= 0) pages[at] = Page.Details(item.copy(title = name))
    }

    /** To a tab; to its first page when it is showing already. */
    fun select(to: Tab) {
        if (to == tab) pages.clear() else tab = to
    }

    /** The library tab with this library. */
    fun showLibrary(section: Section) {
        librarySection = section
        tab = Tab.Library
        pages.clear()
    }

    /** The search tab, looking in this library. */
    fun searchIn(section: Section) {
        searchSection = section
        tab = Tab.Search
        pages.clear()
    }

    fun refreshLibrary() {
        libraryVersion++
    }

    /**
     * The kind of items a library is browsed by, when that is not what it
     * holds itself: the albums or tracks of music, the episodes of series.
     */
    fun browsedBy(section: Section): Kind? = views[section.uuid]?.takeIf { it != section.kind && it in section.kinds }

    /** Browses a library by another kind of items, and remembers that. */
    fun browseBy(section: Section, kind: Kind) {
        views[section.uuid] = kind
        act { bridge.setSectionView(section.uuid, kind.takeIf { it != section.kind }) }
    }

    /** The order a library is in, for what it is browsed by now. */
    fun sortOf(section: Section): String? = sorts[section.uuid to browsedBy(section)]

    /** Browses a library in another order, and remembers that. */
    fun sort(section: Section, sort: String) {
        val of = browsedBy(section)
        sorts[section.uuid to of] = sort
        act { bridge.setSectionSort(section.uuid, of, sort) }
    }

    /** Finds out what a library was browsed by last, and in which order. */
    suspend fun recallView(section: Section) {
        try {
            val kind = views[section.uuid] ?: bridge.sectionView(section.uuid) ?: section.kind
            val of = kind.takeIf { it != section.kind }
            val known = section.uuid to of
            if (known !in sorts) bridge.sectionSort(section.uuid, of)?.let { sorts[known] = it }
            // Last: the library shows from here on, and then in its order.
            if (section.uuid !in views) views[section.uuid] = kind
        } catch (err: BridgeException) {
            // As the server has it then.
            if (section.uuid !in views) views[section.uuid] = section.kind
        }
    }

    fun shuffle(section: Section) {
        act { bridge.playSection(section.id, browsedBy(section), sortOf(section), true) }
    }

    /** Whether there is something to go back to within the server. */
    val canGoBack get() = reading != null || viewer != null || playerOpen || pages.isNotEmpty() || tab != Tab.Home

    /** Where going back from the page that shows leads: the tab and its pages then. */
    val behind: Pair<Tab, List<Page>>?
        get() = when {
            pages.isNotEmpty() -> tab to pages.dropLast(1)
            tab != Tab.Home -> Tab.Home to stacks.getValue(Tab.Home)
            else -> null
        }

    /** One page back; `false` when the first page of Home is showing. */
    fun back(): Boolean {
        if (reading != null) {
            reading = null
            return true
        }
        if (viewer != null) {
            viewer = null
            return true
        }
        if (playerOpen) {
            playerOpen = false
            return true
        }
        if (pages.removeLastOrNull() != null) return true
        if (tab != Tab.Home) {
            tab = Tab.Home
            return true
        }
        return false
    }

    fun play(item: Item, shuffle: Boolean = false, start: Start = Start.Ask) {
        // What the server has yet to fetch cannot be played: it is asked for.
        if (item.pending) return fetchPending(item)
        // The page of a video opens at once: the server takes a moment to make the queue,
        // and until then nothing would tell that the tap was taken. Not when the core is
        // to ask where to start first. The core tells when it does not start after all.
        // A television has no bar of what plays: there the player comes up for music too.
        val shown = (item.isVideo() || television) && playing == null && (start != Start.Ask || item.viewOffsetMs <= 0u)
        if (shown) {
            ended = null
            begins = true
            playing = Playing(item, video = false, loading = true)
            playerOpen = true
        } else if (television && playing != null && !item.isVideo()) {
            // Something plays already: the player shows it until this takes its place.
            playerOpen = true
        }
        act { bridge.play(item.id, shuffle, start, shown) }
    }

    /** Has the server fetch an episode it only knows from the feed, and says so. */
    private fun fetchPending(item: Item) {
        viewModelScope.launch {
            val text = try {
                bridge.fetchPending(item.id)
                R.string.fetching_episode
            } catch (err: BridgeException) {
                Log.w("girens", "${err.javaClass.simpleName}: ${err.message}")
                R.string.fetch_episode_failed
            }
            messages.tryEmit(SleepPrefs.text(text))
            if (text != R.string.fetching_episode) return@launch
            // The server needs a moment: the page asks again for what it lists.
            fetching = true
            delay(FETCH_WAIT_MS)
            homeVersion++
        }
    }

    /** Whether the server was asked to fetch something whose arrival no page has looked for yet. */
    private var fetching = false

    /** Has the pages ask again when the server was asked to fetch something; for a page that comes back. */
    fun fetchedSince() {
        if (!fetching) return
        fetching = false
        homeVersion++
    }

    /** Plays one of the lists of tracks of an artist from [track] on. */
    fun playArtistList(artist: String, list: ArtistList, track: Item) {
        showsAhead(track)
        act { bridge.playArtistList(artist, list, track.id) }
    }

    fun playFromPlaylist(playlist: Item, item: Item) {
        showsAhead(item)
        act { bridge.playPlaylistItem(playlist.id, item.id) }
    }

    /**
     * What the player shows before the core has said anything of what was
     * asked for, and that only: the core does not know of it, so it is taken
     * away here when the core is done without anything to play.
     */
    private var ahead: Playing? = null

    /**
     * On a television the player comes up at the press, with [track] as
     * loading: making the queue takes the server a moment, and there is no
     * bar of what plays to tell that the press was taken.
     */
    private fun showsAhead(track: Item) {
        if (!television || track.isVideo()) return
        if (playing == null) {
            ended = null
            begins = true
            playing = Playing(track, video = false, loading = true).also { ahead = it }
        }
        playerOpen = true
    }

    fun answerResume(start: Start?) {
        asksResume = null
        act { if (start == null) bridge.stop() else bridge.startCurrent(start) }
    }

    fun stop() {
        playerOpen = false
        act { bridge.stop() }
    }

    private suspend fun refreshPlayer() {
        player = try {
            bridge.playerState()
        } catch (err: BridgeException) {
            null
        }
    }

    private suspend fun hear(event: Event) {
        when (event) {
            is Event.Message -> messages.tryEmit(event.text)
            is Event.Player -> hear(event.event)
            is Event.Downloads -> hear(event.event)
            is Event.RemoteChanged -> refreshRemote()
            else -> {}
        }
    }

    private suspend fun hear(event: PlayerEvent) {
        when (event) {
            is PlayerEvent.Busy -> {
                busy = event.busy
                // Done, and nothing came of it: the player shown ahead of it goes.
                if (!event.busy && ahead != null && playing === ahead) {
                    begins = false
                    playing = null
                    playerOpen = false
                }
                if (!event.busy) ahead = null
            }
            is PlayerEvent.Loading -> {
                ended = null
                // A television has no bar of what plays to show that it began:
                // there the player comes up for music too, once, when it begins.
                val fresh = playing == null
                if (fresh) begins = true
                playing = Playing(event.item, video = playing?.video ?: false, loading = true)
                if (event.item.isVideo() || fresh && television) playerOpen = true
            }
            is PlayerEvent.AskResume -> asksResume = event.item
            is PlayerEvent.Started -> {
                // Another item began: one less to go before playback pauses.
                val counted = sleepItems
                if (counted != null && !begins && started != null && started != event.item.id) {
                    if (counted <= 1) {
                        sleepItems = null
                        guarded { bridge.pause() }
                    } else {
                        sleepItems = counted - 1
                    }
                }
                started = event.item.id
                if (begins) {
                    begins = false
                    sleepByItself()
                }
                playing = Playing(event.item, event.video, loading = false)
                if (event.video) playerOpen = true
                refreshPlayer()
            }
            is PlayerEvent.Paused -> playing = playing?.copy(paused = event.paused)
            is PlayerEvent.Position -> playing = playing?.copy(positionMs = event.positionMs.toLong())
            is PlayerEvent.Skippable -> playing = playing?.copy(skippable = event.part)
            is PlayerEvent.QueueChanged, is PlayerEvent.StreamsChanged -> refreshPlayer()
            is PlayerEvent.RepeatChanged -> repeat = event.repeat
            is PlayerEvent.SpeedChanged -> speed = event.speed
            is PlayerEvent.Subtitles -> subtitles = event.pictures
            is PlayerEvent.Stopped -> {
                begins = false
                started = null
                // A queue of music that played to its end, and was not stopped: the
                // last of it was nearly over and nothing came after.
                val last = playing
                val length = last?.item?.durationMs?.toLong() ?: 0L
                ended = last?.item?.takeIf {
                    !last.video && !last.loading && player?.hasNext != true &&
                        length > 0 && last.positionMs >= length - ENDING_MS
                }
                playing = null
                playerOpen = false
                asksResume = null
                subtitles = null
                sleepIn(null)
                // What was watched moved on the start page.
                homeVersion++
                refreshPlayer()
            }
            else -> {}
        }
    }
}

/** Which pages of the settings the connected server has for this user. */
data class ServerSettings(
    /** Whether the server keeps settings with the account. */
    val account: Boolean = false,
    /** Whether the user runs the server. */
    val admin: Boolean = false,
    /** Whether the server tells what went wrong on it. */
    val diagnostics: Boolean = false,
)
