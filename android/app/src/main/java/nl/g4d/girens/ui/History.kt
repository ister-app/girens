package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.AccountKind
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import nl.g4d.girens.core.Play
import java.text.DateFormat
import java.util.Date

/** Whether the server keeps the times `item` was played, to show and to take back. */
fun AppModel.keepsHistory(item: Item): Boolean =
    account?.kind == AccountKind.ISTER && Core.bridge.hasPlayHistory(item.id)

/**
 * The times the user played an item, newest first, each to take back; of
 * an album or an artist the times any of its tracks was played. A single
 * item can be marked as played just now.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HistorySheet(model: AppModel, item: Item) {
    var plays by remember { mutableStateOf<List<Play>?>(null) }
    var version by remember { mutableIntStateOf(0) }
    LaunchedEffect(item.id, version) {
        plays = try {
            Core.bridge.playHistory(item.id)
        } catch (err: BridgeException) {
            emptyList()
        }
    }
    // There is no playing an album or an artist "just now": that is its tracks.
    val single = item.kind != Kind.ALBUM && item.kind != Kind.ARTIST || item.isBook()
    val format = remember { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT) }
    ModalBottomSheet(onDismissRequest = { model.showsHistory = null }) {
        Row(
            Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.play_history), style = MaterialTheme.typography.titleMedium)
                Text(
                    item.title,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (single && !item.isBook()) {
                FilledTonalButton(onClick = {
                    model.act {
                        Core.bridge.markWatched(item.id)
                        version++
                        model.changed()
                    }
                }) { Text(stringResource(R.string.played_now)) }
            }
        }
        val known = plays
        when {
            known == null -> Box(Modifier.fillMaxWidth().height(120.dp), contentAlignment = Alignment.Center) {
                CircularProgressIndicator()
            }
            known.isEmpty() -> Text(
                stringResource(R.string.never_played),
                Modifier.padding(horizontal = 16.dp, vertical = 24.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            else -> LazyColumn(Modifier.fillMaxWidth()) {
                items(known, key = { it.id }) { play ->
                    Row(
                        Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                            val what = play.track ?: play.chapter?.let { stringResource(R.string.chapter_number, it.toInt() + 1) }
                            Text(
                                what ?: play.at?.let { format.format(Date(it * 1000)) }.orEmpty(),
                                style = MaterialTheme.typography.bodyLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            val about = listOfNotNull(
                                play.album,
                                play.at?.takeIf { what != null }?.let { format.format(Date(it * 1000)) },
                                stringResource(R.string.not_finished).takeIf { !play.finished },
                            ).joinToString(" · ")
                            if (about.isNotEmpty()) {
                                Text(
                                    about,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        IconButton(onClick = {
                            model.act {
                                Core.bridge.deletePlay(play.id)
                                version++
                                model.changed()
                            }
                        }) { Icon(Icons.Default.Delete, stringResource(R.string.forget_play)) }
                    }
                }
                item { Spacer(Modifier.height(24.dp)) }
            }
        }
    }
}
