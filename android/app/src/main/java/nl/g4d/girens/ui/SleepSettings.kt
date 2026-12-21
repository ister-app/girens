package nl.g4d.girens.ui

import android.text.format.DateFormat
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.g4d.girens.R
import nl.g4d.girens.SleepPrefs
import java.util.Calendar

/**
 * How the sleep timer starts by itself: whether it does, between which
 * times, and after how long or how many items playback then pauses.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SleepSettings(padding: PaddingValues) {
    var auto by remember { mutableStateOf(SleepPrefs.auto) }
    var from by remember { mutableIntStateOf(SleepPrefs.from) }
    var until by remember { mutableIntStateOf(SleepPrefs.until) }
    var counts by remember { mutableStateOf(SleepPrefs.countsItems) }
    var minutes by remember { mutableIntStateOf(SleepPrefs.minutes) }
    var items by remember { mutableIntStateOf(SleepPrefs.items) }
    // Which of the two times is being set: 1 the first, 2 the second.
    var sets by remember { mutableIntStateOf(0) }
    val context = LocalContext.current

    fun shown(minutes: Int): String {
        val at = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, minutes / 60)
            set(Calendar.MINUTE, minutes % 60)
        }
        return DateFormat.getTimeFormat(context).format(at.time)
    }

    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        Text(
            stringResource(R.string.sleep_intro),
            Modifier.padding(start = 4.dp, end = 4.dp, bottom = 16.dp),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SettingsGroup {
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable { auto = !auto; SleepPrefs.auto = auto }
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(R.string.sleep_auto), style = MaterialTheme.typography.bodyLarge)
                    Text(
                        stringResource(R.string.sleep_auto_about),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(auto, onCheckedChange = { auto = it; SleepPrefs.auto = it })
            }
            if (auto) {
                HorizontalDivider()
                TimeLine(stringResource(R.string.sleep_from), shown(from)) { sets = 1 }
                HorizontalDivider()
                TimeLine(stringResource(R.string.sleep_until), shown(until)) { sets = 2 }
            }
        }
        if (auto) {
            Text(
                stringResource(R.string.sleep_default),
                Modifier.padding(start = 4.dp, top = 24.dp, bottom = 8.dp),
                style = MaterialTheme.typography.titleSmall,
            )
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (choice in SLEEP_MINUTES) {
                    FilterChip(
                        selected = !counts && minutes == choice,
                        onClick = {
                            counts = false
                            minutes = choice
                            SleepPrefs.countsItems = false
                            SleepPrefs.minutes = choice
                        },
                        label = { Text(stringResource(R.string.sleep_minutes, choice)) },
                    )
                }
            }
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (choice in SLEEP_ITEMS) {
                    FilterChip(
                        selected = counts && items == choice,
                        onClick = {
                            counts = true
                            items = choice
                            SleepPrefs.countsItems = true
                            SleepPrefs.items = choice
                        },
                        label = { Text(pluralStringResource(R.plurals.sleep_after_items, choice, choice)) },
                    )
                }
            }
        }
    }
    if (sets != 0) {
        val first = sets == 1
        val start = if (first) from else until
        val picker = rememberTimePickerState(start / 60, start % 60, DateFormat.is24HourFormat(context))
        AlertDialog(
            onDismissRequest = { sets = 0 },
            confirmButton = {
                TextButton(onClick = {
                    val chosen = picker.hour * 60 + picker.minute
                    if (first) {
                        from = chosen
                        SleepPrefs.from = chosen
                    } else {
                        until = chosen
                        SleepPrefs.until = chosen
                    }
                    sets = 0
                }) { Text(stringResource(R.string.ok)) }
            },
            dismissButton = { TextButton(onClick = { sets = 0 }) { Text(stringResource(R.string.cancel)) } },
            text = { TimePicker(picker) },
        )
    }
}

/** A line with a time of the day, to set it. */
@Composable
private fun TimeLine(title: String, time: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Text(time, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.primary)
    }
}
