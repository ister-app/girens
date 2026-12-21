package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import androidx.compose.runtime.produceState
import nl.g4d.girens.core.Account
import nl.g4d.girens.core.AccountKind

/** What a server is called in a list: its address, or the account. */
fun Account.shownName(): String =
    serverUrl?.substringAfter("://")?.trimEnd('/')?.takeIf { it.isNotEmpty() && kind != AccountKind.PLEX } ?: name

@Composable
private fun Account.kindName() = stringResource(
    when (kind) {
        AccountKind.PLEX -> R.string.kind_plex
        AccountKind.SERVER -> R.string.kind_server
        AccountKind.ISTER -> R.string.kind_ister
    },
)

/**
 * The servers that are signed in on this device: whether each answers,
 * and where one is opened, added or removed.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ServersScreen(model: AppModel) {
    var removing by remember { mutableStateOf<Account?>(null) }
    Scaffold(
        topBar = { TopAppBar(title = { Text(stringResource(R.string.servers)) }) },
        floatingActionButton = {
            ExtendedFloatingActionButton(
                onClick = model::addServer,
                icon = { Icon(Icons.Default.Add, null) },
                text = { Text(stringResource(R.string.add_server).trimEnd('…', '.')) },
                containerColor = MaterialTheme.colorScheme.primaryContainer,
                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            )
        },
    ) { padding ->
        if (model.accounts.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(padding), contentAlignment = Alignment.Center) {
                Text(stringResource(R.string.no_servers_yet))
            }
        }
        // What is kept on this device plays without a server.
        val copies by produceState(false, model.accounts, model.downloadsVersion) {
            value = try {
                Core.bridge.offlineItems().isNotEmpty() || Core.bridge.keptBooks().isNotEmpty()
            } catch (err: BridgeException) {
                false
            }
        }
        LazyColumn(Modifier.fillMaxSize(), contentPadding = padding) {
            if (copies) {
                item(key = "offline") {
                    Row(
                        Modifier.fillMaxWidth().clickable(onClick = model::toOffline).padding(horizontal = 16.dp, vertical = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(painterResource(R.drawable.ic_download), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        Spacer(Modifier.width(16.dp))
                        Text(stringResource(R.string.available_offline), style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
            items(model.accounts, key = { it.id }) { account ->
                ServerRow(account, model.reachable[account.id], onOpen = { model.openAccount(account) }) {
                    removing = account
                }
            }
            item { Spacer(Modifier.padding(PaddingValues(bottom = 88.dp))) }
        }
    }
    removing?.let { account ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text(stringResource(R.string.remove_server_title, account.shownName())) },
            text = { Text(stringResource(R.string.remove_server_text)) },
            confirmButton = {
                TextButton(onClick = { removing = null; model.removeAccount(account) }) {
                    Text(stringResource(R.string.remove))
                }
            },
            dismissButton = {
                TextButton(onClick = { removing = null }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }
}

@Composable
private fun ServerRow(account: Account, reachable: Boolean?, onOpen: () -> Unit, onRemove: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onOpen).padding(start = 16.dp, end = 4.dp, top = 12.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_server), null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(account.shownName(), style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (reachable != null) {
                    Surface(
                        Modifier.size(8.dp),
                        shape = CircleShape,
                        color = if (reachable) Color(0xFF3FA34D) else MaterialTheme.colorScheme.error,
                    ) {}
                    Spacer(Modifier.width(6.dp))
                }
                val state = when (reachable) {
                    true -> stringResource(R.string.reachable)
                    false -> stringResource(R.string.unreachable)
                    null -> null
                }
                val about = listOfNotNull(
                    state,
                    account.kindName(),
                    account.name.takeIf { it != account.shownName() },
                    stringResource(R.string.in_use).takeIf { account.active },
                )
                Text(
                    about.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Box {
            IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
            DropdownMenu(menu, onDismissRequest = { menu = false }) {
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.remove)) },
                    onClick = { menu = false; onRemove() },
                )
            }
        }
    }
}
