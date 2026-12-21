package nl.g4d.girens.ui

import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Held
import nl.g4d.girens.PhotoBackup
import nl.g4d.girens.R

/**
 * The backup of the photos of this device to the server in use: whether
 * it is on, when it may run, how it is doing and a way to run it now.
 */
@Composable
fun BackupSettings(model: AppModel, padding: PaddingValues) {
    val context = LocalContext.current
    val account = model.account?.id
    var on by remember { mutableStateOf(PhotoBackup.isFor(account)) }
    // On for another server: switching it on here moves it.
    val elsewhere = PhotoBackup.enabled && !PhotoBackup.isFor(account)
    var wifi by remember { mutableStateOf(PhotoBackup.wifiOnly) }
    var charging by remember { mutableStateOf(PhotoBackup.chargingOnly) }
    val status by PhotoBackup.status.collectAsState()
    val asks = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { answers ->
        if (answers.values.all { it }) {
            on = true
            PhotoBackup.enable(context, true, account)
        } else {
            model.messages.tryEmit(context.getString(R.string.backup_needs_permission))
        }
    }

    fun switch(to: Boolean) {
        when {
            !to -> {
                on = false
                PhotoBackup.enable(context, false, account)
            }
            PhotoBackup.permitted(context) -> {
                on = true
                PhotoBackup.enable(context, true, account)
            }
            else -> asks.launch(PhotoBackup.permissions)
        }
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Text(
            stringResource(R.string.backup_intro),
            Modifier.padding(start = 4.dp, end = 4.dp, bottom = 16.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SettingsGroup {
            SwitchLine(
                stringResource(R.string.backup_on),
                stringResource(R.string.backup_elsewhere).takeIf { elsewhere && !on },
                on,
                ::switch,
            )
            if (on) {
                HorizontalDivider()
                SwitchLine(stringResource(R.string.backup_wifi_only), null, wifi) {
                    wifi = it
                    PhotoBackup.setWifiOnly(context, it)
                }
                HorizontalDivider()
                SwitchLine(stringResource(R.string.backup_charging_only), stringResource(R.string.backup_charging_about), charging) {
                    charging = it
                    PhotoBackup.setChargingOnly(context, it)
                }
            }
        }
        if (on) {
            Column(Modifier.padding(start = 4.dp, end = 4.dp, top = 24.dp)) {
                if (status.running) {
                    Text(stringResource(R.string.backup_running, status.done, status.of), style = MaterialTheme.typography.bodyLarge)
                    LinearProgressIndicator(
                        progress = { if (status.of > 0) status.done.toFloat() / status.of else 0f },
                        Modifier.fillMaxWidth().padding(top = 8.dp),
                    )
                } else {
                    val state = when {
                        status.held == Held.NO_PERMISSION -> stringResource(R.string.backup_needs_permission)
                        status.held == Held.NO_WIFI -> stringResource(R.string.backup_waits_for_wifi)
                        status.held == Held.NO_SERVER -> stringResource(R.string.backup_no_server)
                        status.lastRun == 0L -> stringResource(R.string.backup_never)
                        status.waiting == 0 && status.failed == 0 -> stringResource(R.string.backup_complete)
                        else -> pluralStringResource(R.plurals.backup_waiting, status.waiting, status.waiting)
                    }
                    Text(state, style = MaterialTheme.typography.bodyLarge)
                    if (status.lastRun > 0) {
                        val ago = DateUtils.getRelativeTimeSpanString(
                            status.lastRun,
                            System.currentTimeMillis(),
                            DateUtils.MINUTE_IN_MILLIS,
                        ).toString()
                        val failed = status.failed.takeIf { it > 0 }
                            ?.let { pluralStringResource(R.plurals.photos_failed, it, it) }
                        Text(
                            listOfNotNull(stringResource(R.string.backup_last_run, ago), failed).joinToString(" · "),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    FilledTonalButton(onClick = { PhotoBackup.runNow(context) }, Modifier.padding(top = 12.dp)) {
                        Text(stringResource(R.string.backup_now))
                    }
                }
            }
        }
    }
}

/** A line of the settings with a switch at its end. */
@Composable
private fun SwitchLine(title: String, about: String?, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable { onChange(!checked) }.padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (about != null) {
                Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Switch(checked, onCheckedChange = onChange)
    }
}
