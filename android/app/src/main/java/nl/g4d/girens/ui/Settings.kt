package nl.g4d.girens.ui

import android.os.Build
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ExitToApp
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Info
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import android.app.Activity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.material3.Switch
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.runtime.key
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import kotlinx.coroutines.delay
import nl.g4d.girens.PhotoBackup
import nl.g4d.girens.SleepPrefs
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.AccountSettings
import nl.g4d.girens.core.ServerInfo
import nl.g4d.girens.AppearancePrefs
import nl.g4d.girens.Core
import nl.g4d.girens.PlaybackPrefs
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.R

/**
 * What the user sets, and what there is to know about the server: the
 * same groups in the same order as in the other applications. A phone
 * shows the list and opens a part on a page of its own; a television has
 * the list on the left and the part the remote is on to its right.
 */
@Composable
fun SettingsScreen(model: AppModel, stage: Stage.Connected, padding: PaddingValues) {
    // Known since the server was connected, so that no lines come into the page
    // while it is looked at; asked again for what changed since.
    LaunchedEffect(stage.server.id) { model.refreshServerSettings() }
    if (!LocalTv.current) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(horizontal = 16.dp)) {
            SettingsList(model, stage) { model.open(Page.Settings(it)) }
            Spacer(Modifier.height(16.dp))
        }
        return
    }
    // The part the remote is on, and the one that shows: that follows a
    // moment later, so that passing over the list does not load every page.
    var on by rememberSaveable { mutableStateOf<SettingsPart?>(null) }
    var shown by rememberSaveable { mutableStateOf<SettingsPart?>(null) }
    LaunchedEffect(on) {
        if (on != shown) delay(250)
        shown = on
    }
    val focus = LocalFocusManager.current
    // The lines by their part: the remote comes back from a page to the line it belongs to.
    val lines = remember { mutableMapOf<SettingsPart, FocusRequester>() }
    var inPart by remember { mutableStateOf(false) }
    BackHandler(inPart) { shown?.let { lines[it]?.requestFocus() } }
    Row(Modifier.fillMaxSize().padding(padding)) {
        Column(
            Modifier
                .width(340.dp)
                .fillMaxHeight()
                .verticalScroll(rememberScrollState())
                .padding(end = 16.dp)
                .focusProperties { onEnter = { shown?.let { lines[it]?.requestFocus() } } }
                .focusGroup(),
        ) {
            SettingsList(model, stage, shown = shown, lines = lines, onLine = { on = it }) {
                // The page is there already: the remote goes into it.
                on = it
                shown = it
                focus.moveFocus(FocusDirection.Right)
            }
            Spacer(Modifier.height(16.dp))
        }
        Box(Modifier.weight(1f).fillMaxHeight().onFocusChanged { inPart = it.hasFocus }.focusGroup()) {
            shown?.let { part ->
                key(part) {
                    Column {
                        Text(
                            part.title(),
                            Modifier.padding(start = 16.dp, top = 8.dp),
                            style = MaterialTheme.typography.titleLarge,
                        )
                        SettingsPartPage(model, stage, part, PaddingValues(0.dp))
                    }
                }
            }
        }
    }
}

/** The page of a part of the settings. */
@Composable
fun SettingsPartPage(model: AppModel, stage: Stage.Connected, part: SettingsPart, padding: PaddingValues) {
    when (part) {
        SettingsPart.Playback -> PlaybackSettings(model, stage, padding)
        SettingsPart.Sleep -> SleepSettings(padding)
        SettingsPart.Language -> LanguageSettings(model, padding)
        SettingsPart.Sharing -> SharingSettingsScreen(model, padding)
        SettingsPart.Downloads -> DownloadsScreen(model, padding)
        SettingsPart.PhotoBackup -> BackupSettings(model, padding)
        SettingsPart.NowPlaying -> NowPlayingScreen(model, padding)
        SettingsPart.Devices -> DevicesScreen(model, padding)
        SettingsPart.About -> AboutScreen(model, padding)
        SettingsPart.Server -> ServerAdminScreen(model, padding)
        SettingsPart.Users -> UsersAdminScreen(model, padding)
        SettingsPart.Activity -> ActivityAdminScreen(padding)
        SettingsPart.Diagnostics -> DiagnosticsScreen(model, padding)
        SettingsPart.FailedWork -> FailedWorkScreen(model, padding)
        SettingsPart.Incomplete -> IncompleteScreen(model, padding)
        SettingsPart.Upkeep -> UpkeepScreen(padding)
        SettingsPart.ServerFile -> ServerFileScreen(model, padding)
        SettingsPart.NodeSettings -> NodeSettingsScreen(padding)
        SettingsPart.MissingFiles -> MissingFilesScreen(model, padding)
        SettingsPart.PhotoFolders -> PhotoFoldersScreen(model, padding)
        SettingsPart.Upload -> UploadScreen(model, padding)
    }
}

/**
 * The groups of the settings and the lines in them. `onOpen` is for a
 * line that was pressed; `onLine` tells which part the remote of a
 * television is on, or that it is on a line without a page.
 */
@Composable
private fun SettingsList(
    model: AppModel,
    stage: Stage.Connected,
    shown: SettingsPart? = null,
    lines: MutableMap<SettingsPart, FocusRequester>? = null,
    onLine: ((SettingsPart?) -> Unit)? = null,
    onOpen: (SettingsPart) -> Unit,
) {
    val context = LocalContext.current
    val tv = LocalTv.current
    val server = stage.server
    val has = model.serverSettings
    val version = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull()
    }
    var signsOut by remember { mutableStateOf(false) }

    // A line that leads to a part: on a television the part shows beside it.
    fun leadsTo(part: SettingsPart): Modifier {
        if (onLine == null) return Modifier
        val line = lines?.getOrPut(part) { FocusRequester() }
        return (if (line != null) Modifier.focusRequester(line) else Modifier).onFocusChanged { if (it.isFocused) onLine(part) }
    }

    @Composable
    fun Part(part: SettingsPart, icon: Int, about: String? = null) {
        SettingsLine(
            icon = { Icon(painterResource(icon), null) },
            title = part.title(),
            about = about,
            modifier = leadsTo(part),
            selected = part == shown,
            onClick = { onOpen(part) },
        )
    }
    // A line that does something rather than lead to a page.
    val plain = if (onLine != null) Modifier.onFocusChanged { if (it.isFocused) onLine(null) } else Modifier

    SettingsHeader(stringResource(R.string.playback))
    SettingsGroup {
        Part(SettingsPart.Playback, R.drawable.ic_play, playbackSummary(server))
        if (server.hasAccountSettings) {
            HorizontalDivider()
            Part(SettingsPart.Language, R.drawable.ic_subtitles)
        }
        HorizontalDivider()
        Part(SettingsPart.Sleep, R.drawable.ic_sleep, stringResource(if (SleepPrefs.auto) R.string.on else R.string.off))
    }

    // A television takes no photos to keep, and has no wallpaper to take colours from.
    val backsUp = model.photoConfig?.canUpload == true && !tv
    // Older versions of Android take no colours from the wallpaper.
    val colours = Build.VERSION.SDK_INT >= 31 && !tv
    if (backsUp || colours) {
        SettingsHeader(stringResource(R.string.this_device))
        SettingsGroup {
            if (backsUp) {
                Part(
                    SettingsPart.PhotoBackup,
                    R.drawable.ic_cloud_upload,
                    stringResource(if (PhotoBackup.isFor(model.account?.id)) R.string.on else R.string.off),
                )
            }
            if (backsUp && colours) HorizontalDivider()
            if (colours) {
                SettingsSwitch(
                    stringResource(R.string.dynamic_colours),
                    stringResource(R.string.dynamic_colours_about),
                    AppearancePrefs.dynamicColours,
                    icon = { Icon(painterResource(R.drawable.ic_palette), null) },
                ) { AppearancePrefs.dynamicColours = it }
            }
        }
    }

    if (server.hasAccountSettings || server.hasDevices) {
        SettingsHeader(stringResource(R.string.sharing_and_devices))
        SettingsGroup {
            if (server.hasAccountSettings) Part(SettingsPart.Sharing, R.drawable.ic_group)
            if (server.hasAccountSettings && server.hasDevices) HorizontalDivider()
            if (server.hasDevices) Part(SettingsPart.Devices, R.drawable.ic_devices)
        }
    }

    SettingsHeader(stringResource(R.string.account))
    SettingsGroup {
        // Who is signed in, and where: to read, not to press.
        SettingsLine(
            icon = { Icon(Icons.Default.AccountCircle, null) },
            title = model.account?.name ?: server.name ?: stringResource(R.string.server),
            about = listOfNotNull(server.name.takeIf { model.account != null }, server.host).joinToString(" · "),
        )
        if (model.account?.kind == AccountKind.PLEX) {
            HorizontalDivider()
            SettingsLine(
                icon = { Icon(painterResource(R.drawable.ic_library), null) },
                title = stringResource(R.string.servers_of_account),
                about = null,
                modifier = plain,
                onClick = model::otherServer,
            )
        }
        HorizontalDivider()
        SettingsLine(
            icon = { Icon(painterResource(R.drawable.ic_server), null) },
            title = stringResource(R.string.servers),
            about = null,
            modifier = plain,
            onClick = model::toOverview,
        )
        HorizontalDivider()
        SettingsLine(
            icon = { Icon(Icons.AutoMirrored.Filled.ExitToApp, null, tint = MaterialTheme.colorScheme.error) },
            title = stringResource(R.string.sign_out),
            about = null,
            modifier = plain,
            colour = MaterialTheme.colorScheme.error,
            leads = false,
            onClick = { signsOut = true },
        )
    }

    if (has.admin) {
        SettingsHeader(stringResource(R.string.server_management))
        SettingsGroup {
            val parts = listOfNotNull(
                SettingsPart.Server to R.drawable.ic_server,
                SettingsPart.Users to R.drawable.ic_group,
                (SettingsPart.PhotoFolders to R.drawable.ic_folder).takeIf { model.photoConfig?.available == true },
                SettingsPart.Upload to R.drawable.ic_upload,
                SettingsPart.Activity to R.drawable.ic_activity,
                (SettingsPart.Diagnostics to R.drawable.ic_restore).takeIf { has.diagnostics },
            )
            for ((index, part) in parts.withIndex()) {
                if (index > 0) HorizontalDivider()
                Part(part.first, part.second)
            }
        }
    }

    SettingsHeader(stringResource(R.string.about))
    SettingsGroup {
        SettingsLine(
            icon = { Icon(Icons.Default.Info, null) },
            title = stringResource(R.string.app_name),
            about = version?.let { stringResource(R.string.version, it) },
            modifier = leadsTo(SettingsPart.About),
            selected = shown == SettingsPart.About,
            onClick = { onOpen(SettingsPart.About) },
        )
    }

    if (signsOut) {
        AlertDialog(
            onDismissRequest = { signsOut = false },
            title = { Text(stringResource(R.string.remove_server_title, model.account?.shownName() ?: server.name ?: server.host)) },
            text = { Text(stringResource(R.string.remove_server_text)) },
            confirmButton = {
                TextButton(onClick = { signsOut = false; model.signOut() }) { Text(stringResource(R.string.sign_out)) }
            },
            dismissButton = { TextButton(onClick = { signsOut = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
}

/** How things play now, in a few words under the line that leads to it. */
@Composable
private fun playbackSummary(server: ServerInfo): String? {
    val direct by rememberSetting("play-media-direct")
    val resolution by rememberSetting("transcode-media-to-resolution")
    return when {
        direct == null -> null
        direct == "true" -> stringResource(R.string.play_direct)
        !server.canChooseResolution -> null
        else -> resolutions.firstOrNull { it.value == resolution }?.let { stringResource(R.string.converted_to, it.name) }
    }
}

/** What a group of the settings is about, above it. */
@Composable
fun SettingsHeader(title: String) {
    Text(
        title,
        Modifier.padding(start = 16.dp, top = 24.dp, bottom = 8.dp),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
    )
}

@Composable
fun SettingsPart.title() = stringResource(
    when (this) {
        SettingsPart.Playback -> R.string.playback
        SettingsPart.Sleep -> R.string.sleep_timer
        SettingsPart.Language -> R.string.language_settings
        SettingsPart.Sharing -> R.string.sharing_settings
        SettingsPart.Downloads -> R.string.downloads
        SettingsPart.PhotoBackup -> R.string.photo_backup
        SettingsPart.NowPlaying -> R.string.now_playing
        SettingsPart.Devices -> R.string.devices
        SettingsPart.About -> R.string.about
        SettingsPart.Server -> R.string.admin_server
        SettingsPart.Users -> R.string.admin_users
        SettingsPart.Activity -> R.string.admin_activity
        SettingsPart.Diagnostics -> R.string.diagnostics
        SettingsPart.FailedWork -> R.string.failed_work
        SettingsPart.Incomplete -> R.string.incomplete
        SettingsPart.Upkeep -> R.string.upkeep_found
        SettingsPart.ServerFile -> R.string.server_file
        SettingsPart.NodeSettings -> R.string.node_settings
        SettingsPart.MissingFiles -> R.string.missing_files
        SettingsPart.PhotoFolders -> R.string.photo_folders
        SettingsPart.Upload -> R.string.upload
    },
)

/** A setting of the core, read once and written when the user changes it. */
@Composable
private fun rememberSetting(key: String): MutableState<String?> {
    val value = remember(key) { mutableStateOf<String?>(null) }
    LaunchedEffect(key) {
        value.value = try {
            Core.bridge.setting(key)
        } catch (err: BridgeException) {
            null
        }
    }
    return value
}

/** How the video and sound of the server are played. */
@Composable
fun PlaybackSettings(model: AppModel, stage: Stage.Connected, padding: PaddingValues) {
    var direct by rememberSetting("play-media-direct")
    var resolution by rememberSetting("transcode-media-to-resolution")
    var clips by rememberSetting("prefer-music-clips")
    var system by rememberSetting("system-player")
    // Kept by the server with the account, where it keeps such things.
    var account by remember { mutableStateOf<AccountSettings?>(null) }
    LaunchedEffect(stage.server.id) {
        if (stage.server.hasAccountSettings) {
            account = try {
                Core.bridge.accountSettings()
            } catch (err: BridgeException) {
                null
            }
        }
    }
    fun set(key: String, value: String) = model.act { Core.bridge.setSetting(key, value) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        SettingsGroup {
            SettingsSwitch(stringResource(R.string.play_direct), stringResource(R.string.play_direct_about), direct == "true") {
                direct = it.toString()
                set("play-media-direct", it.toString())
            }
            HorizontalDivider()
            SettingsSwitch(stringResource(R.string.system_player), stringResource(R.string.system_player_about), system == "true") {
                system = it.toString()
                set("system-player", it.toString())
            }
            HorizontalDivider()
            SettingsSwitch(stringResource(R.string.prefer_clips), stringResource(R.string.prefer_clips_about), clips == "true") {
                clips = it.toString()
                set("prefer-music-clips", it.toString())
            }
            account?.let { known ->
                HorizontalDivider()
                SettingsSwitch(
                    stringResource(R.string.auto_skip_intro),
                    stringResource(R.string.auto_skip_intro_about),
                    known.autoSkipIntro,
                ) {
                    val changed = known.copy(autoSkipIntro = it)
                    account = changed
                    model.act { Core.bridge.setAccountSettings(changed) }
                }
            }
            // A television does not turn.
            if (!LocalTv.current) {
                HorizontalDivider()
                SettingsSwitch(
                    stringResource(R.string.video_rotates),
                    stringResource(R.string.video_rotates_about),
                    PlaybackPrefs.videoRotates,
                ) { PlaybackPrefs.videoRotates = it }
            }
            val activity = LocalContext.current as? Activity
            if (activity != null && SmallWindow.can(activity, LocalTv.current)) {
                HorizontalDivider()
                SettingsSwitch(
                    stringResource(R.string.small_window),
                    stringResource(R.string.small_window_about),
                    PlaybackPrefs.smallWindow,
                ) { PlaybackPrefs.smallWindow = it }
            }
            // The television makes the video larger then; a phone has one size.
            if (LocalTv.current) {
                HorizontalDivider()
                SettingsSwitch(
                    stringResource(R.string.screen_follows),
                    stringResource(R.string.screen_follows_about),
                    PlaybackPrefs.screenFollows,
                ) { PlaybackPrefs.screenFollows = it }
            }
        }
        if (stage.server.canChooseResolution && direct != "true") {
            Text(
                stringResource(R.string.resolution),
                Modifier.padding(start = 16.dp, top = 24.dp, bottom = 8.dp),
                style = MaterialTheme.typography.titleSmall,
            )
            SettingsGroup {
                for (one in resolutions) {
                    Choice(one.name, resolution == one.value) {
                        resolution = one.value
                        set("transcode-media-to-resolution", one.value)
                    }
                }
            }
        }
    }
}

/** The sizes the server can convert video to: the same list in every application. */
private val resolutions by lazy { Core.bridge.transcodeResolutions() }

@Composable
fun SettingsSwitch(
    title: String,
    about: String?,
    on: Boolean,
    icon: (@Composable () -> Unit)? = null,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().clickable { onChange(!on) }.padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            icon()
            Spacer(Modifier.width(16.dp))
        }
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (about != null) {
                Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Switch(on, onCheckedChange = onChange)
    }
}

/** Lines of the settings that belong together, on a sheet of their own. */
@Composable
fun SettingsGroup(content: @Composable () -> Unit) {
    Surface(shape = RoundedCornerShape(16.dp), color = MaterialTheme.colorScheme.surfaceContainer) {
        Column { content() }
    }
}

/**
 * A line of the settings. One with `onClick` can be pressed, and has the
 * arrow of a line that leads to a page unless `leads` says it does not.
 * A `selected` one is the line whose page shows beside the list.
 */
@Composable
fun SettingsLine(
    icon: @Composable () -> Unit,
    title: String,
    about: String?,
    modifier: Modifier = Modifier,
    colour: Color = Color.Unspecified,
    leads: Boolean = true,
    selected: Boolean = false,
    onClick: (() -> Unit)? = null,
) {
    Row(
        modifier
            .fillMaxWidth()
            .then(if (selected) Modifier.background(MaterialTheme.colorScheme.secondaryContainer) else Modifier)
            .then(if (onClick != null) Modifier.tvKey(title).clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon()
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, color = colour, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (!about.isNullOrEmpty()) {
                Text(
                    about,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (onClick != null && leads) {
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
