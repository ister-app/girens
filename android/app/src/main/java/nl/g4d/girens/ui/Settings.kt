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
import nl.g4d.girens.AppearancePrefs
import nl.g4d.girens.Core
import nl.g4d.girens.PlaybackPrefs
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.R

/** What the user sets, and what there is to know about the server. */
@Composable
fun SettingsScreen(model: AppModel, stage: Stage.Connected, padding: PaddingValues) {
    val context = LocalContext.current
    val version = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull()
    }
    // Known since the server was connected, so that no lines come into the page
    // while it is looked at; asked again for what changed since.
    val has = model.serverSettings
    LaunchedEffect(stage.server.id) { model.refreshServerSettings() }
    val admin = has.admin
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        SettingsGroup {
            SettingsLine(
                icon = { Icon(painterResource(R.drawable.ic_play), null) },
                title = stringResource(R.string.playback),
                about = null,
                onClick = { model.open(Page.Settings(SettingsPart.Playback)) },
            )
            HorizontalDivider()
            SettingsLine(
                icon = { Icon(painterResource(R.drawable.ic_sleep), null) },
                title = stringResource(R.string.sleep_timer),
                about = null,
                onClick = { model.open(Page.Settings(SettingsPart.Sleep)) },
            )
            if (has.account) {
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_subtitles), null) },
                    title = stringResource(R.string.language_settings),
                    about = null,
                    onClick = { model.open(Page.Settings(SettingsPart.Language)) },
                )
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(Icons.Default.AccountCircle, null) },
                    title = stringResource(R.string.sharing_settings),
                    about = null,
                    onClick = { model.open(Page.Settings(SettingsPart.Sharing)) },
                )
            }
            if (stage.server.canDownload) {
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_download), null) },
                    title = stringResource(R.string.downloads),
                    about = stringResource(R.string.downloading).takeIf { model.downloading },
                    onClick = { model.open(Page.Settings(SettingsPart.Downloads)) },
                )
            }
            // A television takes no photos to keep.
            if (model.photoConfig?.canUpload == true && !LocalTv.current) {
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_restore), null) },
                    title = stringResource(R.string.photo_backup),
                    about = stringResource(R.string.on).takeIf { nl.g4d.girens.PhotoBackup.isFor(model.account?.id) },
                    onClick = { model.open(Page.Settings(SettingsPart.PhotoBackup)) },
                )
            }
            if (stage.server.canRemote) {
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_queue), null) },
                    title = stringResource(R.string.now_playing),
                    about = null,
                    onClick = { model.open(Page.Settings(SettingsPart.NowPlaying)) },
                )
            }
            if (model.account?.kind == nl.g4d.girens.core.AccountKind.ISTER) {
                HorizontalDivider()
                SettingsLine(
                    icon = { Icon(painterResource(R.drawable.ic_server), null) },
                    title = stringResource(R.string.devices),
                    about = null,
                    onClick = { model.open(Page.Settings(SettingsPart.Devices)) },
                )
            }
            HorizontalDivider()
            SettingsLine(
                icon = { Icon(Icons.Default.Info, null) },
                title = stringResource(R.string.about),
                about = null,
                onClick = { model.open(Page.Settings(SettingsPart.About)) },
            )
        }
        // Older versions of Android take no colours from the wallpaper.
        if (Build.VERSION.SDK_INT >= 31) {
            Spacer(Modifier.padding(top = 16.dp))
            SettingsGroup {
                SettingsSwitch(
                    stringResource(R.string.dynamic_colours),
                    stringResource(R.string.dynamic_colours_about),
                    AppearancePrefs.dynamicColours,
                ) { AppearancePrefs.dynamicColours = it }
            }
        }
        if (admin) {
            Spacer(Modifier.padding(top = 16.dp))
            SettingsGroup {
                val parts = listOfNotNull(
                    SettingsPart.Server,
                    SettingsPart.Users,
                    SettingsPart.PhotoFolders.takeIf { model.photoConfig?.available == true },
                    SettingsPart.Upload,
                    SettingsPart.Activity,
                    SettingsPart.Diagnostics.takeIf { has.diagnostics },
                )
                for ((index, part) in parts.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    SettingsLine(
                        icon = { Icon(painterResource(R.drawable.ic_server), null) },
                        title = part.title(),
                        about = null,
                        onClick = { model.open(Page.Settings(part)) },
                    )
                }
            }
        }
        Spacer(Modifier.padding(top = 16.dp))
        SettingsGroup {
            SettingsLine(
                icon = { Icon(painterResource(R.drawable.ic_server), null) },
                title = stage.server.name ?: stringResource(R.string.server),
                about = stage.server.host,
            )
            model.account?.let { account ->
                HorizontalDivider()
                SettingsLine(icon = { Icon(Icons.Default.AccountCircle, null) }, title = account.name, about = null)
            }
            HorizontalDivider()
            SettingsLine(
                icon = { Icon(painterResource(R.drawable.ic_server), null) },
                title = stringResource(R.string.servers),
                about = null,
                onClick = model::toOverview,
            )
            HorizontalDivider()
            SettingsLine(
                icon = { Icon(Icons.AutoMirrored.Filled.ExitToApp, null) },
                title = stringResource(R.string.sign_out),
                about = null,
                onClick = model::signOut,
            )
        }
        if (version != null) {
            Text(
                stringResource(R.string.version, version),
                Modifier.fillMaxWidth().padding(top = 16.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
            )
        }
    }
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
            // A television does not turn.
            if (!LocalTv.current) {
                HorizontalDivider()
                SettingsSwitch(
                    stringResource(R.string.video_rotates),
                    stringResource(R.string.video_rotates_about),
                    PlaybackPrefs.videoRotates,
                ) { PlaybackPrefs.videoRotates = it }
            }
        }
        if (stage.server.canChooseResolution && direct != "true") {
            Text(
                stringResource(R.string.resolution),
                Modifier.padding(start = 16.dp, top = 24.dp, bottom = 8.dp),
                style = MaterialTheme.typography.titleSmall,
            )
            SettingsGroup {
                for ((name, value) in RESOLUTIONS) {
                    Choice(name, resolution == value) {
                        resolution = value
                        set("transcode-media-to-resolution", value)
                    }
                }
            }
        }
    }
}

/** The sizes the server can convert video to, as the desktop offers them. */
private val RESOLUTIONS = listOf(
    "1080p" to "1920x1080",
    "720p" to "1280x720",
    "480p" to "854x480",
    "240p" to "427x240",
)

@Composable
fun SettingsSwitch(title: String, about: String?, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable { onChange(!on) }.padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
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

/** A line of the settings; one with `onClick` leads on. */
@Composable
fun SettingsLine(icon: @Composable () -> Unit, title: String, about: String?, onClick: (() -> Unit)? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.tvKey(title).clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        icon()
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (about != null) {
                Text(
                    about,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (onClick != null) {
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
