package nl.g4d.girens.ui

import android.app.Activity
import androidx.activity.BackEventCompat
import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.material3.ScaffoldDefaults
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.graphicsLayer
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.launch
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailDefaults
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.Key
import kotlinx.coroutines.delay
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import nl.g4d.girens.R

/** Hides the bars of the system for as long as `hidden`. */
@Composable
fun Immersive(hidden: Boolean) {
    val view = LocalView.current
    DisposableEffect(hidden) {
        val window = (view.context as? Activity)?.window
        val bars = window?.let { WindowCompat.getInsetsController(it, view) }
        bars?.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (hidden) bars?.hide(WindowInsetsCompat.Type.systemBars()) else bars?.show(WindowInsetsCompat.Type.systemBars())
        onDispose { bars?.show(WindowInsetsCompat.Type.systemBars()) }
    }
}

@Composable
fun App(model: AppModel, openBrowser: (String) -> Unit) {
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { model.messages.collect { if (it.isNotBlank()) snackbar.showSnackbar(it) } }
    LaunchedEffect(Unit) { model.browse.collect(openBrowser) }

    Surface(Modifier.fillMaxSize().tvFields()) {
        when (val stage = model.stage) {
            Stage.Starting -> StartingScreen()
            Stage.Servers -> ServersScreen(model)
            Stage.Offline -> OfflineScreen(model, snackbar)
            Stage.SignIn -> SignInScreen(model)
            is Stage.Waiting -> WaitingScreen(model, stage, openBrowser)
            is Stage.ChooseServer -> ChooseServerScreen(model, stage)
            is Stage.Connected -> Shell(model, stage, snackbar)
        }
        if (model.stage !is Stage.Connected && model.stage != Stage.Offline) {
            BackHandler(enabled = model.canLeaveOverview) { model.leaveOverview() }
            Box(Modifier.fillMaxSize()) { SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter)) }
        }
    }
}

@Composable
private fun TabIcon(tab: Tab) {
    when (tab) {
        Tab.Home -> Icon(Icons.Default.Home, null)
        Tab.Search -> Icon(Icons.Default.Search, null)
        Tab.Library -> Icon(painterResource(R.drawable.ic_library), null)
        Tab.Settings -> Icon(Icons.Default.Settings, null)
    }
}

@Composable
private fun tabName(tab: Tab) = stringResource(
    when (tab) {
        Tab.Home -> R.string.home
        Tab.Search -> R.string.search
        Tab.Library -> R.string.library
        Tab.Settings -> R.string.settings
    },
)

/** A page of a tab: the tab, how many pages lie under it and the page itself, the first one of the tab when `null`. */
private data class Layer(val tab: Tab, val depth: Int, val page: Page?)

/**
 * A swipe back from the edge of the screen: how far it is, and what it
 * takes away. That shrinks under the finger, and shows what is behind it.
 */
private class BackSwipe {
    val progress = Animatable(0f)

    /** How far the page that was swiped away has gone. */
    val out = Animatable(0f)
    var fromRight by mutableStateOf(false)

    /** Whether it takes a page away, and not what lies over the pages. */
    var onPage by mutableStateOf(false)

    /** The page that was swiped away, while it leaves. */
    var leaving by mutableStateOf<Layer?>(null)
}

private val SwipeEasing = CubicBezierEasing(0.1f, 0.1f, 0f, 1f)

/** As a swipe back has it: smaller, rounded and to the side the finger goes; further and fainter when it `leaves`. */
private fun Modifier.swipedBack(swipe: BackSwipe, leaves: Boolean = false): Modifier = graphicsLayer {
    val far = SwipeEasing.transform(swipe.progress.value)
    val gone = if (leaves) swipe.out.value else 0f
    if (far == 0f && gone == 0f) return@graphicsLayer
    val side = if (swipe.fromRight) -1f else 1f
    scaleX = 1f - 0.1f * far
    scaleY = scaleX
    // Up to a small margin from the edge of the screen.
    translationX = side * ((size.width * 0.05f - 8.dp.toPx()).coerceAtLeast(0f) * far + size.width * 0.2f * gone)
    alpha = 1f - gone
    shape = RoundedCornerShape(28.dp * far)
    clip = true
}

/**
 * A server: its four tabs, in a bar at the bottom of a narrow screen and
 * in a rail at the side of a wide one, with what plays above the bar.
 */
@Composable
private fun Shell(model: AppModel, stage: Stage.Connected, snackbar: SnackbarHostState) {
    val page = model.pages.lastOrNull()
    val playing = model.playing
    val kept = rememberSaveableStateHolder()
    val top = Layer(model.tab, model.pages.size, page)
    val swipe = remember { BackSwipe() }
    val scope = rememberCoroutineScope()
    // A swipe from the edge shows where it leads before it is let go; the
    // back button, and the remote of a television, go there at once.
    PredictiveBackHandler(enabled = model.canGoBack) { events ->
        val onPage = model.reading == null && model.viewer == null && !model.playerOpen
        try {
            events.collect { event ->
                if (swipe.leaving != null) {
                    swipe.leaving = null
                    swipe.out.snapTo(0f)
                }
                swipe.fromRight = event.swipeEdge == BackEventCompat.EDGE_RIGHT
                swipe.onPage = onPage
                swipe.progress.snapTo(event.progress)
            }
        } catch (stopped: CancellationException) {
            // Let go without going back: all returns to where it was.
            scope.launch {
                swipe.progress.animateTo(0f)
                swipe.onPage = false
            }
            throw stopped
        }
        if (onPage && swipe.progress.value > 0f) {
            swipe.leaving = Layer(model.tab, model.pages.size, model.pages.lastOrNull())
            model.back()
            scope.launch {
                swipe.out.animateTo(1f, tween(200))
                swipe.leaving = null
                swipe.onPage = false
                swipe.progress.snapTo(0f)
                swipe.out.snapTo(0f)
            }
        } else {
            model.back()
            swipe.progress.snapTo(0f)
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 600.dp
        val tv = LocalTv.current
        model.television = tv
        // On a television the remote is either among the tabs or in the
        // page: up and down stay within the one it is in.
        val inPage = remember { FocusRequester() }
        // The remote comes among the tabs at the one that shows.
        val shownTab = remember { FocusRequester() }
        // The picture behind the pages of a television.
        val backdrop = remember { if (tv) TvStage() else null }
        backdrop?.let { TvBackdrop(it) }
        CompositionLocalProvider(LocalTvStage provides backdrop) {
        // Every list of a television brings what the remote comes on to a third of
        // its height, and leaves it there while the card grows.
        TvPivoted(part = 0.3f) {
        // Away from the edges, which a television may not show.
        Row(if (tv) Modifier.padding(horizontal = 24.dp, vertical = 14.dp) else Modifier) {
            if (wide) {
                // On a television the tabs say what they are only while the remote is among them.
                var among by remember { mutableStateOf(false) }
                NavigationRail(
                    if (tv) {
                        // Right goes to the page, where the remote left it, and not to
                        // what is level with the tab in the bar above the page. A page
                        // with nothing to go to leaves the way to that bar.
                        Modifier
                            .onFocusChanged { among = it.hasFocus }
                            .onPreviewKeyEvent {
                                it.type == KeyEventType.KeyDown && it.key == Key.DirectionRight && runCatching { inPage.requestFocus() }.getOrDefault(false)
                            }
                            .focusProperties { onEnter = { shownTab.requestFocus() } }
                            .focusGroup()
                    } else {
                        Modifier
                    },
                    containerColor = if (tv) Color.Transparent else NavigationRailDefaults.ContainerColor,
                ) {
                    for (tab in Tab.entries) {
                        NavigationRailItem(
                            selected = model.tab == tab,
                            onClick = { model.select(tab) },
                            icon = { TabIcon(tab) },
                            label = { Text(tabName(tab), Modifier.alpha(if (tv && !among) 0f else 1f)) },
                            modifier = if (model.tab == tab) Modifier.focusRequester(shownTab) else Modifier,
                        )
                    }
                    // A television has no bar of what plays under its pages:
                    // the way to the player is here.
                    if (tv && playing != null) {
                        NavigationRailItem(
                            selected = false,
                            onClick = { model.playerOpen = true },
                            icon = { Cover(playing.item, Modifier.size(28.dp).clip(RoundedCornerShape(6.dp))) },
                            label = {
                                Text(
                                    stringResource(R.string.now_playing),
                                    Modifier.alpha(if (among) 1f else 0f),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                        )
                    }
                }
            }
            Scaffold(
                Modifier.weight(1f).focusGroup(),
                containerColor = if (tv) Color.Transparent else MaterialTheme.colorScheme.background,
                bottomBar = {
                    Column {
                        if (playing != null && !model.playerOpen && !tv) MiniPlayer(model, playing, lowest = wide)
                        val ended = model.ended
                        if (playing == null && ended != null && !tv) QueueEnded(model, ended, lowest = wide)
                        if (!wide) {
                            NavigationBar {
                                for (tab in Tab.entries) {
                                    NavigationBarItem(
                                        selected = model.tab == tab,
                                        onClick = { model.select(tab) },
                                        icon = { TabIcon(tab) },
                                        label = { Text(tabName(tab), maxLines = 1) },
                                    )
                                }
                            }
                        }
                    }
                },
                snackbarHost = { SnackbarHost(snackbar) },
            ) { padding ->
                val covered = model.playerOpen && playing != null || model.viewer != null || model.reading != null
                val leaving = swipe.leaving
                // What a swipe back leads to lies under the page while the finger is on its way.
                val behind = if (swipe.onPage && leaving == null) model.behind?.let { (tab, pages) -> Layer(tab, pages.size, pages.lastOrNull()) } else null
                // The pages end where the bar below them begins: one that is swiped away does not come out from behind it.
                Box(Modifier.fillMaxSize().padding(bottom = padding.calculateBottomPadding()).clipToBounds()) {
                    // Each page by what it is, all in one place: the one behind stays as it is,
                    // scrolled to where it was, when it becomes the one that shows.
                    val layers = buildList {
                        behind?.let { add(it) }
                        add(top)
                        if (leaving != null && leaving != top) add(leaving)
                    }
                    for ((at, layer) in layers.withIndex()) key(layer) {
                        val upper = at == layers.lastIndex
                        if (upper && (behind != null || leaving != null)) {
                            Box(
                                Modifier.fillMaxSize().drawBehind {
                                    val far = SwipeEasing.transform(swipe.progress.value)
                                    drawRect(Color.Black, alpha = 0.3f * (1f - far) * (1f - swipe.out.value))
                                },
                            )
                        }
                        val moved = when {
                            leaving != null -> if (layer == leaving && layer != top) Modifier.swipedBack(swipe, leaves = true) else Modifier
                            layer == top && swipe.onPage -> Modifier.swipedBack(swipe)
                            else -> Modifier
                        }
                        PageLayer(model, stage, layer, kept, tv, inPage, covered, moved)
                    }
                }
            }
        }
        }
        }
    }
    // Only what going back closes follows the finger; a film stays as it is.
    val reader = model.reading
    val viewer = model.viewer
    viewer?.let {
        Box(if (reader == null) Modifier.swipedBack(swipe) else Modifier, propagateMinConstraints = true) { PhotoViewerScreen(model, it) }
    }
    reader?.let { Box(Modifier.swipedBack(swipe), propagateMinConstraints = true) { ReaderScreen(model, it) } }
    // In a small window above other apps there is only the video, wherever the app was,
    // and what played when there is none.
    val video = playing != null && (playing.video || (playing.loading && playing.item.isVideo()))
    if (playing != null && (if (model.small) video else model.playerOpen)) {
        Box(if (reader == null && viewer == null && !video) Modifier.swipedBack(swipe) else Modifier, propagateMinConstraints = true) {
            PlayerScreen(model, playing)
        }
    } else if (model.small) {
        SmallWindowRest(model)
    }
    ResumeDialog(model)
    model.picksPlaylist?.let { PlaylistPicker(model, it) }
    model.editsSmart?.let { SmartPlaylistSheet(model, it) }
    model.showsViews?.let { ViewsSheet(model, it) }
    model.editsView?.let { ViewSheet(model, it) }
    model.showsHistory?.let { HistorySheet(model, it) }
    model.choosesArtwork?.let { ArtworkSheet(model, it) }
    model.addsToSession?.let { SessionPicker(model, it) }
}

/** A page of a tab under its own bar, over all of the room the pages have. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PageLayer(
    model: AppModel,
    stage: Stage.Connected,
    layer: Layer,
    kept: SaveableStateHolder,
    tv: Boolean,
    inPage: FocusRequester,
    covered: Boolean,
    modifier: Modifier = Modifier,
) {
    val page = layer.page
    // How much of the picture behind the pages of a television this page lets through.
    val backdrop = LocalTvStage.current
    LaunchedEffect(backdrop, layer) {
        if (backdrop == null) return@LaunchedEffect
        val cards = page == null && layer.tab != Tab.Settings || page is Page.Library || page is Page.View || page is Page.Series
        when {
            // A page about one item says so itself.
            page is Page.Details -> {}
            page == null && layer.tab == Tab.Home -> backdrop.veil = 0f
            cards -> backdrop.veil = 0.62f
            else -> {
                backdrop.item = null
                backdrop.veil = 0f
            }
        }
    }
    Scaffold(
        modifier,
        containerColor = if (tv) Color.Transparent else MaterialTheme.colorScheme.background,
        topBar = {
            // The page lies under its bar too, so that the remote of a
            // television does not find it below by itself.
            // The picture of an item runs to the top of the screen: its page brings its own bar,
            // and no bar at all here leaves it the room of the clock of the system to keep clear.
            if (page !is Page.Details) Box(if (tv) Modifier.focusProperties { down = inPage } else Modifier) {
                when {
                    page is Page.Library -> BackBar(model) {
                        Text(page.section.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    page is Page.Settings -> BackBar(model) { Text(page.part.title()) }
                    page is Page.FileOnServer -> BackBar(model) { Text(SettingsPart.ServerFile.title()) }
                    page is Page.View -> BackBar(model) { Text(page.view.name, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    page is Page.Remote -> BackBar(model) { Text(stringResource(R.string.now_playing)) }
                    page is Page.Photos -> BackBar(model) { Text(page.title, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    page is Page.Series -> BackBar(model) { Text(page.series.title, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    layer.tab == Tab.Home -> HomeTopBar(model, stage)
                    layer.tab == Tab.Search -> TopAppBar(colors = barColours(), title = { SearchField(model.query) { model.query = it } })
                    layer.tab == Tab.Library -> LibraryTopBar(model)
                    else -> TopAppBar(colors = barColours(), title = { Text(tabName(layer.tab)) })
                }
            }
        },
        // The bar under the pages has the bottom of the screen.
        contentWindowInsets = ScaffoldDefaults.contentWindowInsets.only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal),
    ) { padding ->
        // Each page keeps where it was scrolled to while another shows.
        kept.SaveableStateProvider("${layer.tab}/${layer.depth}/${page.hashCode()}") {
            TvPage(
                tv,
                inPage,
                covered = covered,
                claims = !(page == null && layer.tab == Tab.Search && model.query.isEmpty()),
                pressed = { model.pressed },
            ) {
                when (page) {
                    is Page.Library -> LibraryScreen(model, page.section, padding)
                    is Page.Details -> DetailsScreen(model, page.item, padding)
                    is Page.Settings -> SettingsPartPage(model, stage, page.part, padding)
                    is Page.FileOnServer -> ServerFileScreen(model, padding, page.item)
                    is Page.View -> ViewScreen(model, page.view, padding)
                    is Page.Remote -> RemoteScreen(model, page.session, padding)
                    is Page.Photos -> PhotosPage(model, page, padding)
                    is Page.Series -> SeriesScreen(model, page.series, padding)
                    null -> when (layer.tab) {
                        Tab.Home -> HomeScreen(model, padding)
                        Tab.Search -> SearchScreen(model, model.query, padding)
                        Tab.Library -> LibraryTab(model, stage.server.id, padding)
                        Tab.Settings -> SettingsScreen(model, stage, padding)
                    }
                }
            }
        }
    }
}

/**
 * A page as the remote of a television finds it: it is on the page when
 * that opens, and back where it was when the page above it closes.
 */
@Composable
private fun TvPage(
    tv: Boolean,
    inPage: FocusRequester,
    covered: Boolean,
    claims: Boolean,
    pressed: () -> Long,
    content: @Composable () -> Unit,
) {
    if (!tv) {
        content()
        return
    }
    val last = rememberSaveable { mutableStateOf<String?>(null) }
    val memory = remember { TvMemory(last) }
    // What the page shows may still be on its way: whatever it is mainly
    // for, or what was pressed last time, takes the remote when it is
    // there. A page that has neither gives it to the first thing it has.
    // The same when what lay over the page, like a film, has gone.
    LaunchedEffect(covered) {
        if (covered) return@LaunchedEffect
        // Not from a field that waits to be typed in, above the page.
        if (!claims && memory.last == null) {
            memory.arriving = false
            return@LaunchedEffect
        }
        memory.arriving = true
        delay(if (memory.last == null) 300 else 600)
        // Until there is something on the page to take it, however long a slow
        // server takes over that: a page left without the remote does not answer
        // to it. Not once the user pressed something: then it is where they put it.
        val before = pressed()
        for (turn in 0 until 400) {
            if (!memory.arriving) return@LaunchedEffect
            if (turn >= 40 && pressed() != before) break
            if (inPage.requestFocus()) memory.arriving = false else delay(150)
        }
        memory.arriving = false
    }
    CompositionLocalProvider(LocalTvMemory provides memory) {
        // The remote comes back on the page where it left it, from the tabs
        // as from the bar above the page.
        Box(Modifier.fillMaxSize().tvPart(row = null, self = inPage)) { content() }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun BackBar(model: AppModel, title: @Composable () -> Unit) {
    TopAppBar(
        colors = barColours(),
        title = title,
        navigationIcon = {
            IconButton(onClick = { model.back() }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
            }
        },
    )
}
