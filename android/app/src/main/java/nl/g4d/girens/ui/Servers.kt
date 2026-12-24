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
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Person
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.OutlinedCard
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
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
        AccountKind.JELLYFIN -> R.string.kind_jellyfin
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
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.servers)) },
                navigationIcon = {
                    // The remote of a television has a button to go back with.
                    if (model.canLeaveOverview && !LocalTv.current) {
                        IconButton(onClick = model::leaveOverview) {
                            Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.back))
                        }
                    }
                },
            )
        },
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
            // The one in use first and apart, so that it is plain which that is.
            val used = model.accounts.firstOrNull { it.active }
            val others = model.accounts.filter { !it.active }
            if (used != null) {
                item(key = "used") { ServersHeading(stringResource(R.string.in_use)) }
                item(key = used.id) {
                    ServerCard(used, model.reachable[used.id], model.connectedName, onOpen = { model.openAccount(used) }) {
                        removing = used
                    }
                }
                if (others.isNotEmpty()) item(key = "others") { ServersHeading(stringResource(R.string.other_servers)) }
            }
            items(others, key = { it.id }) { account ->
                ServerCard(account, model.reachable[account.id], null, onOpen = { model.openAccount(account) }) {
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
private fun ServersHeading(text: String) {
    Text(
        text,
        Modifier.padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 4.dp),
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
}

/**
 * A server of the overview: what it is called, what kind it is and whether
 * it answers. The one in use has `connected`, the name of what it is
 * connected to, and stands out by its colour, its edge and a check mark.
 */
@Composable
private fun ServerCard(account: Account, reachable: Boolean?, connected: String?, onOpen: () -> Unit, onRemove: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    val used = account.active
    val colours = MaterialTheme.colorScheme
    OutlinedCard(
        onClick = onOpen,
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
        colors = CardDefaults.outlinedCardColors(containerColor = if (used) colours.secondaryContainer else colours.surface),
        border = if (used) BorderStroke(2.dp, colours.primary) else CardDefaults.outlinedCardBorder(),
    ) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp, top = 14.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(44.dp).clip(CircleShape).background(if (used) colours.primary else colours.surfaceContainerHighest),
                contentAlignment = Alignment.Center,
            ) {
                val tint = if (used) colours.onPrimary else colours.onSurfaceVariant
                if (account.kind == AccountKind.PLEX) {
                    Icon(Icons.Default.Person, null, tint = tint)
                } else {
                    Icon(painterResource(R.drawable.ic_server), null, tint = tint)
                }
            }
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                val title = connected?.takeIf { it.isNotBlank() } ?: account.shownName()
                Text(
                    title,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = if (used) FontWeight.Bold else null,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val about = listOfNotNull(
                    account.kindName(),
                    account.shownName().takeIf { it != title },
                    account.name.takeIf { it.isNotBlank() && it != title && it != account.shownName() },
                )
                Text(
                    about.joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = colours.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (reachable != null) {
                    Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Surface(
                            Modifier.size(8.dp),
                            shape = CircleShape,
                            color = if (reachable) Color(0xFF3FA34D) else colours.error,
                        ) {}
                        Spacer(Modifier.width(6.dp))
                        Text(
                            stringResource(if (reachable) R.string.reachable else R.string.unreachable),
                            style = MaterialTheme.typography.bodySmall,
                            color = if (reachable) colours.onSurfaceVariant else colours.error,
                        )
                    }
                }
            }
            if (used) {
                Icon(painterResource(R.drawable.ic_check_circle), stringResource(R.string.in_use), tint = colours.primary)
            }
            Box {
                IconButton(onClick = { menu = true }) { Icon(Icons.Default.MoreVert, stringResource(R.string.more)) }
                DropdownMenu(menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.open_server)) },
                        onClick = { menu = false; onOpen() },
                    )
                    DropdownMenuItem(
                        text = { Text(stringResource(R.string.remove)) },
                        onClick = { menu = false; onRemove() },
                    )
                }
            }
        }
    }
}
