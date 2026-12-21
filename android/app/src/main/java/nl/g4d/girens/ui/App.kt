package nl.g4d.girens.ui

import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import nl.g4d.girens.R

@Composable
fun GirensTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val context = LocalContext.current
    val colors = when {
        android.os.Build.VERSION.SDK_INT >= 31 ->
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    MaterialTheme(colorScheme = colors, content = content)
}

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

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App(model: AppModel, openBrowser: (String) -> Unit) {
    val snackbar = remember { SnackbarHostState() }
    LaunchedEffect(Unit) { model.messages.collect { if (it.isNotBlank()) snackbar.showSnackbar(it) } }
    LaunchedEffect(Unit) { model.browse.collect(openBrowser) }

    Surface(Modifier.fillMaxSize()) {
        when (val stage = model.stage) {
            Stage.Starting -> StartingScreen()
            Stage.SignIn -> SignInScreen(model)
            is Stage.Waiting -> WaitingScreen(model, stage, openBrowser)
            is Stage.ChooseServer -> ChooseServerScreen(model, stage)
            Stage.Unreachable -> UnreachableScreen(model)
            is Stage.Connected -> Pages(model, stage, snackbar)
        }
        if (model.stage !is Stage.Connected) {
            Box(Modifier.fillMaxSize()) { SnackbarHost(snackbar, Modifier.align(androidx.compose.ui.Alignment.BottomCenter)) }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Pages(model: AppModel, stage: Stage.Connected, snackbar: SnackbarHostState) {
    val page = model.pages.lastOrNull()
    val playing = model.playing
    var query by rememberQuery()
    BackHandler(enabled = model.playerOpen || model.pages.isNotEmpty()) { model.back() }

    Scaffold(
        topBar = {
            if (page == null) {
                HomeTopBar(model, stage)
            } else {
                TopAppBar(
                    title = {
                        when (page) {
                            is Page.Library -> Text(page.section.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            is Page.Details -> {}
                            Page.Search -> SearchField(query) { query = it }
                        }
                    },
                    navigationIcon = {
                        IconButton(onClick = { model.back() }) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                        }
                    },
                )
            }
        },
        bottomBar = { if (playing != null && !model.playerOpen) MiniPlayer(model, playing) },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        when (page) {
            null -> HomeScreen(model, padding)
            is Page.Library -> LibraryScreen(model, page.section, padding)
            is Page.Details -> DetailsScreen(model, page.item, padding)
            Page.Search -> SearchScreen(model, query, padding)
        }
    }
    if (playing != null && model.playerOpen) PlayerScreen(model, playing)
    ResumeDialog(model)
}
