package nl.g4d.girens.ui

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.launch
import nl.g4d.girens.Core
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.BrowserLogin
import nl.g4d.girens.core.Event
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.PlayerEvent
import nl.g4d.girens.core.PlayerState
import nl.g4d.girens.core.Section
import nl.g4d.girens.core.ServerChoice
import nl.g4d.girens.core.ServerInfo
import nl.g4d.girens.core.Skippable
import nl.g4d.girens.core.Start

/** Where the app is between starting and showing a server. */
sealed interface Stage {
    data object Starting : Stage
    data object SignIn : Stage
    /** Signing in through the browser; `plex` tells where. */
    data class Waiting(val login: BrowserLogin, val plex: Boolean) : Stage
    data class ChooseServer(val servers: List<ServerChoice>) : Stage
    /** The server that was used last does not answer. */
    data object Unreachable : Stage
    data class Connected(val server: ServerInfo) : Stage
}

/** A page of the app, above the start page. */
sealed interface Page {
    data class Library(val section: Section) : Page
    data class Details(val item: Item) : Page
    data object Search : Page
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

class AppModel : ViewModel() {
    private val bridge get() = Core.bridge

    var stage: Stage by mutableStateOf(Stage.Starting)
        private set

    /** Something is being asked of the server for the whole screen. */
    var busy by mutableStateOf(false)
        private set

    val pages = mutableStateListOf<Page>()

    var playing: Playing? by mutableStateOf(null)
        private set

    /** The player with its queue and streams, renewed when they change. */
    var player: PlayerState? by mutableStateOf(null)
        private set

    /** Whether the player fills the screen. */
    var playerOpen by mutableStateOf(false)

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
        viewModelScope.launch { start() }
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

    private suspend fun start() {
        try {
            bridge.prepare()
            bridge.restoreAccount()
            if (bridge.connectStoredServer()) {
                connected()
                return
            }
        } catch (err: BridgeException.Network) {
            stage = Stage.Unreachable
            return
        } catch (err: BridgeException) {
            // Signing in again is what is left.
        }
        chooseOrSignIn()
    }

    private suspend fun chooseOrSignIn() {
        val servers = try {
            bridge.servers()
        } catch (err: BridgeException) {
            emptyList()
        }
        stage = when {
            servers.size == 1 -> return connect(servers.first().id)
            servers.isNotEmpty() -> Stage.ChooseServer(servers)
            else -> Stage.SignIn
        }
    }

    private suspend fun connected() {
        val server = bridge.server() ?: return chooseOrSignIn()
        pages.clear()
        stage = Stage.Connected(server)
        homeVersion++
        refreshPlayer()
    }

    fun retry() {
        stage = Stage.Starting
        viewModelScope.launch { start() }
    }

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
                browse.tryEmit(started.url)
                while (!bridge.finishPlexLogin()) delay(2000)
                chooseOrSignIn()
            }
            if (stage is Stage.Waiting) stage = Stage.SignIn
        }
    }

    fun signInIster(address: String) {
        login = viewModelScope.launch {
            busy = true
            guarded {
                val started = bridge.startIsterLogin(address.trim())
                busy = false
                stage = Stage.Waiting(started, plex = false)
                browse.tryEmit(started.url)
                bridge.finishIsterLogin()
                connected()
            }
            busy = false
            if (stage is Stage.Waiting) stage = Stage.SignIn
        }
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
        viewModelScope.launch {
            guarded {
                bridge.accounts().firstOrNull { it.active }?.let { bridge.removeAccount(it.id) }
            }
            playing = null
            playerOpen = false
            pages.clear()
            start()
        }
    }

    /** Something on the server changed that pages show. */
    fun changed() {
        homeVersion++
    }

    fun open(page: Page) {
        pages.add(page)
    }

    /** One page back; `false` when the start page is showing. */
    fun back(): Boolean {
        if (playerOpen) {
            playerOpen = false
            return true
        }
        return pages.removeLastOrNull() != null
    }

    fun play(item: Item, shuffle: Boolean = false, start: Start = Start.Ask) {
        act { bridge.play(item.id, shuffle, start) }
    }

    fun playFromPlaylist(playlist: Item, item: Item) {
        act { bridge.playPlaylistItem(playlist.id, item.id) }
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
            else -> {}
        }
    }

    private suspend fun hear(event: PlayerEvent) {
        when (event) {
            is PlayerEvent.Busy -> busy = event.busy
            is PlayerEvent.Loading -> {
                playing = Playing(event.item, video = playing?.video ?: false, loading = true)
                if (event.item.isVideo()) playerOpen = true
            }
            is PlayerEvent.AskResume -> asksResume = event.item
            is PlayerEvent.Started -> {
                playing = Playing(event.item, event.video, loading = false)
                if (event.video) playerOpen = true
                refreshPlayer()
            }
            is PlayerEvent.Paused -> playing = playing?.copy(paused = event.paused)
            is PlayerEvent.Position -> playing = playing?.copy(positionMs = event.positionMs.toLong())
            is PlayerEvent.Skippable -> playing = playing?.copy(skippable = event.part)
            is PlayerEvent.QueueChanged, is PlayerEvent.StreamsChanged -> refreshPlayer()
            is PlayerEvent.Stopped -> {
                playing = null
                playerOpen = false
                asksResume = null
                // What was watched moved on the start page.
                homeVersion++
                refreshPlayer()
            }
            else -> {}
        }
    }
}
