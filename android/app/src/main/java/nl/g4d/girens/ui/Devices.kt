package nl.g4d.girens.ui

import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.Attribution
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.KnownDevice

/** Where the project lives. */
private const val PROJECT = "https://gitlab.gnome.org/tijder/girens"

/**
 * The devices the user signed in on: which are on now, when the others
 * were last, and a way to give one another name or to forget it.
 */
@Composable
fun DevicesScreen(model: AppModel, padding: PaddingValues) {
    var version by remember { mutableIntStateOf(0) }
    val devices by produceState<List<KnownDevice>?>(null, version) {
        value = try {
            Core.bridge.myDevices()
        } catch (err: BridgeException) {
            value ?: emptyList()
        }
    }
    var renames by remember { mutableStateOf<KnownDevice?>(null) }
    var removes by remember { mutableStateOf<KnownDevice?>(null) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        val known = devices
        if (known == null) {
            SkeletonLines(4)
            return@Column
        }
        if (known.isEmpty()) {
            Text(stringResource(R.string.no_devices), color = MaterialTheme.colorScheme.onSurfaceVariant)
            return@Column
        }
        SettingsGroup {
            for ((index, device) in known.withIndex()) {
                if (index > 0) HorizontalDivider()
                var menu by remember(device.id) { mutableStateOf(false) }
                Row(
                    Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(device.name, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val seen = device.lastSeen?.let {
                            DateUtils.getRelativeTimeSpanString(it * 1000, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString()
                        }
                        val about = listOfNotNull(
                            device.platform.lowercase().replaceFirstChar(Char::uppercase),
                            stringResource(R.string.this_device).takeIf { device.own },
                            if (device.online) stringResource(R.string.online) else seen,
                        ).joinToString(" · ")
                        Text(
                            about,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Box {
                        IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
                        DropdownMenu(menu, onDismissRequest = { menu = false }) {
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.rename)) },
                                onClick = { menu = false; renames = device },
                            )
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.remove)) },
                                onClick = { menu = false; removes = device },
                            )
                        }
                    }
                }
            }
        }
    }
    renames?.let { device ->
        NameDialog(
            title = stringResource(R.string.rename),
            initial = device.name,
            done = stringResource(R.string.rename),
            onClose = { renames = null },
            label = stringResource(R.string.device_name),
        ) { name ->
            renames = null
            model.act {
                Core.bridge.renameDevice(device.id, name)
                version++
            }
        }
    }
    removes?.let { device ->
        ConfirmDialog(
            title = stringResource(R.string.remove_device),
            about = stringResource(
                if (device.own) R.string.remove_this_device_about else R.string.remove_device_about,
                device.name,
            ),
            done = stringResource(R.string.remove),
            onClose = { removes = null },
        ) {
            removes = null
            model.act {
                Core.bridge.removeDevice(device.id)
                version++
            }
        }
    }
}

/**
 * About the app: its version, where the project lives, and the sources
 * the server took its descriptions and pictures from, which ask to be
 * named.
 */
@Composable
fun AboutScreen(model: AppModel, padding: PaddingValues) {
    val context = LocalContext.current
    val links = LocalUriHandler.current
    val version = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull()
    }
    val sources by produceState<List<Attribution>>(emptyList(), model.account?.id) {
        value = try {
            Core.bridge.attributions()
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    fun open(url: String) {
        runCatching { links.openUri(url) }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        SettingsGroup {
            SettingsPlain(stringResource(R.string.app_name), version?.let { stringResource(R.string.version, it) })
            HorizontalDivider()
            SettingsPlain(stringResource(R.string.project_website), PROJECT) { open(PROJECT) }
            HorizontalDivider()
            SettingsPlain(stringResource(R.string.report_a_problem), "$PROJECT/-/issues") { open("$PROJECT/-/issues") }
        }
        if (sources.isNotEmpty()) {
            Text(
                stringResource(R.string.sources),
                Modifier.padding(start = 4.dp, top = 24.dp, bottom = 4.dp),
                style = MaterialTheme.typography.titleSmall,
            )
            Text(
                stringResource(R.string.sources_about),
                Modifier.padding(start = 4.dp, bottom = 8.dp),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            SettingsGroup {
                for ((index, source) in sources.withIndex()) {
                    if (index > 0) HorizontalDivider()
                    val about = listOfNotNull(source.notice, source.license, source.url).joinToString("\n")
                    SettingsPlain(source.name, about.ifEmpty { null }, source.url?.let { url -> { open(url) } })
                }
            }
        }
        Spacer(Modifier.padding(top = 16.dp))
    }
}

/** A line of two texts, without an icon; one with `onClick` leads on. */
@Composable
private fun SettingsPlain(title: String, about: String?, onClick: (() -> Unit)? = null) {
    Column(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Text(title, style = MaterialTheme.typography.bodyLarge)
        if (!about.isNullOrBlank()) {
            Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
