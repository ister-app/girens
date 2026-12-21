package nl.g4d.girens.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext
import nl.g4d.girens.CoreService
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import nl.g4d.girens.R

@Composable
private fun Centered(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), contentAlignment = Alignment.Center) {
        Column(
            Modifier.widthIn(max = 420.dp).verticalScroll(rememberScrollState()).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) { content() }
    }
}

@Composable
fun StartingScreen() {
    Centered { CircularProgressIndicator() }
}

@Composable
fun UnreachableScreen(model: AppModel) {
    Centered {
        Text(stringResource(R.string.could_not_connect), textAlign = TextAlign.Center)
        Button(onClick = model::retry) { Text(stringResource(R.string.retry)) }
        TextButton(onClick = model::otherServer) { Text(stringResource(R.string.other_server)) }
        TextButton(onClick = model::signOut) { Text(stringResource(R.string.sign_out)) }
    }
}

@Composable
fun SignInScreen(model: AppModel) {
    var address by rememberSaveable { mutableStateOf("") }
    Centered {
        Text(stringResource(R.string.app_name), style = MaterialTheme.typography.displaySmall)
        Spacer(Modifier.height(12.dp))
        Button(onClick = model::signInPlex, Modifier.fillMaxWidth(), enabled = !model.busy) {
            Text(stringResource(R.string.sign_in_plex))
        }
        HorizontalDivider(Modifier.padding(vertical = 12.dp))
        Text(stringResource(R.string.sign_in_ister_title), style = MaterialTheme.typography.titleMedium)
        OutlinedTextField(
            address,
            onValueChange = { address = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.sign_in_ister_address)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { if (address.isNotBlank()) model.signInIster(address) }),
        )
        OutlinedButton(
            onClick = { model.signInIster(address) },
            Modifier.fillMaxWidth(),
            enabled = address.isNotBlank() && !model.busy,
        ) { Text(stringResource(R.string.sign_in_ister)) }
        if (model.busy) CircularProgressIndicator()
    }
}

@Composable
fun WaitingScreen(model: AppModel, stage: Stage.Waiting, openBrowser: (String) -> Unit) {
    // The browser is in front now, and the core has to stay awake behind it.
    val context = LocalContext.current.applicationContext
    DisposableEffect(Unit) {
        CoreService.waitForSignIn(context)
        onDispose { CoreService.done(context) }
    }
    Centered {
        CircularProgressIndicator()
        Text(
            stringResource(if (stage.plex) R.string.sign_in_plex_waiting else R.string.sign_in_ister_waiting),
            textAlign = TextAlign.Center,
        )
        OutlinedButton(onClick = { openBrowser(stage.login.url) }) {
            Text(stringResource(R.string.open_browser_again))
        }
        TextButton(onClick = model::cancelSignIn) { Text(stringResource(R.string.cancel)) }
    }
}

@Composable
fun ChooseServerScreen(model: AppModel, stage: Stage.ChooseServer) {
    Centered {
        Text(stringResource(R.string.choose_server), style = MaterialTheme.typography.titleLarge)
        for (server in stage.servers) {
            ListItem(onClick = { model.connect(server.id) }, enabled = !model.busy) { Text(server.name) }
        }
        if (model.busy) CircularProgressIndicator()
        TextButton(onClick = model::signOut) { Text(stringResource(R.string.sign_out)) }
    }
}
