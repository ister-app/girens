package nl.g4d.girens.ui

import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.EncodeHintType
import com.google.zxing.BarcodeFormat
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.Offset
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.Canvas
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Scaffold
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.input.PasswordVisualTransformation
import kotlinx.coroutines.delay
import nl.g4d.girens.R

@Composable
private fun Centered(width: Dp = 420.dp, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), contentAlignment = Alignment.Center) {
        Column(
            Modifier.widthIn(max = width).verticalScroll(rememberScrollState()).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) { content() }
    }
}

@Composable
fun StartingScreen() {
    Centered { CircularProgressIndicator() }
}

/**
 * Adding a server, a step at a time: first what kind it is, then the
 * ways that kind has to sign in.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SignInScreen(model: AppModel) {
    val step = model.signInStep
    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Text(
                        when (step) {
                            SignInStep.Choose -> stringResource(R.string.add_server_title)
                            SignInStep.Plex -> "Plex"
                            SignInStep.Ister -> "Ister"
                            SignInStep.Jellyfin -> "Jellyfin"
                        },
                    )
                },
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
    ) { padding ->
        Column(
            Modifier
                .fillMaxSize()
                .padding(padding)
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(Modifier.widthIn(max = 480.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                when (step) {
                    SignInStep.Choose -> ChooseKind(model)
                    SignInStep.Plex -> PlexSignIn(model)
                    SignInStep.Ister -> IsterSignIn(model)
                    SignInStep.Jellyfin -> JellyfinSignIn(model)
                }
                if (model.busy) CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
            }
        }
    }
}

@Composable
private fun ChooseKind(model: AppModel) {
    Text(
        stringResource(R.string.choose_kind),
        Modifier.padding(bottom = 4.dp),
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    KindCard("Plex", stringResource(R.string.kind_plex_about)) { model.signInStep = SignInStep.Plex }
    KindCard("Ister", stringResource(R.string.kind_ister_about)) { model.signInStep = SignInStep.Ister }
    KindCard("Jellyfin", stringResource(R.string.kind_jellyfin_about)) { model.signInStep = SignInStep.Jellyfin }
}

/** One of the kinds of server to choose between: its name behind its first letter, and what it takes. */
@Composable
private fun KindCard(name: String, about: String, onClick: () -> Unit) {
    OutlinedCard(onClick = onClick, Modifier.fillMaxWidth()) {
        Row(Modifier.padding(20.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(
                Modifier.size(48.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    name.take(1),
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(name, style = MaterialTheme.typography.titleLarge)
                Text(about, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** A way to sign in that is used less: folded until it is asked for. */
@Composable
private fun Folded(title: String, about: String, content: @Composable () -> Unit) {
    var open by rememberSaveable(title) { mutableStateOf(false) }
    OutlinedCard(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().clickable { open = !open }.padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium)
                Text(about, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Icon(if (open) Icons.Default.KeyboardArrowUp else Icons.Default.KeyboardArrowDown, null)
        }
        AnimatedVisibility(open) {
            Column(
                Modifier.padding(start = 16.dp, end = 16.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) { content() }
        }
    }
}

@Composable
private fun PlexSignIn(model: AppModel) {
    // The usual way, as a card like the others, but open and with the one yellow button.
    OutlinedCard(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column {
                Text(stringResource(R.string.sign_in_plex_browser), style = MaterialTheme.typography.titleMedium)
                Text(
                    stringResource(if (LocalTv.current) R.string.sign_in_plex_browser_about_tv else R.string.sign_in_plex_browser_about),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            MainButton(onClick = model::signInPlex, Modifier.fillMaxWidth(), enabled = !model.busy) {
                Text(stringResource(R.string.sign_in_title))
            }
        }
    }
    Text(
        stringResource(R.string.sign_in_other_ways),
        Modifier.padding(top = 8.dp),
        style = MaterialTheme.typography.labelLarge,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    Folded(stringResource(R.string.sign_in_password_title), stringResource(R.string.sign_in_password_about)) {
        var name by rememberSaveable { mutableStateOf("") }
        // Not kept when the app is put away: a password belongs nowhere but here.
        var password by remember { mutableStateOf("") }
        var code by rememberSaveable { mutableStateOf("") }
        val filled = name.isNotBlank() && password.isNotEmpty()
        val submit = { if (filled && !model.busy) model.signInPlexPassword(name, password, code) }
        OutlinedTextField(
            name,
            onValueChange = { name = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.username)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
        )
        OutlinedTextField(
            password,
            onValueChange = { password = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.password)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
        )
        OutlinedTextField(
            code,
            onValueChange = { code = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.verification_code)) },
            supportingText = { Text(stringResource(R.string.verification_code_about)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { submit() }),
        )
        OutlinedButton(onClick = submit, Modifier.fillMaxWidth(), enabled = filled && !model.busy) {
            Text(stringResource(R.string.sign_in_title))
        }
    }
    Folded(stringResource(R.string.sign_in_token_title), stringResource(R.string.sign_in_token_about)) {
        var url by rememberSaveable { mutableStateOf("") }
        var token by remember { mutableStateOf("") }
        val filled = url.isNotBlank() && token.isNotBlank()
        val submit = { if (filled && !model.busy) model.connectPlexServer(url, token) }
        OutlinedTextField(
            url,
            onValueChange = { url = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.plex_server_url)) },
            supportingText = { Text(stringResource(R.string.plex_server_url_about)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
        )
        OutlinedTextField(
            token,
            onValueChange = { token = it },
            Modifier.fillMaxWidth(),
            label = { Text(stringResource(R.string.token)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { submit() }),
        )
        OutlinedButton(onClick = submit, Modifier.fillMaxWidth(), enabled = filled && !model.busy) {
            Text(stringResource(R.string.connect))
        }
    }
}

@Composable
private fun IsterSignIn(model: AppModel) {
    var address by rememberSaveable { mutableStateOf("") }
    // What answers at the address, looked up a moment after the typing stops.
    var looking by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf<String?>(null) }
    var missing by remember { mutableStateOf(false) }
    LaunchedEffect(address) {
        looking = false
        found = null
        missing = false
        if (address.isBlank()) return@LaunchedEffect
        delay(600)
        looking = true
        val name = model.findIster(address)
        looking = false
        found = name
        missing = name == null
    }
    val submit = { if (address.isNotBlank() && !model.busy) model.signInIster(address) }
    OutlinedTextField(
        address,
        onValueChange = { address = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.sign_in_ister_address)) },
        supportingText = {
            Text(
                when {
                    looking -> stringResource(R.string.ister_looking)
                    found != null -> stringResource((if (LocalTv.current) R.string.ister_found_tv else R.string.ister_found), found.orEmpty())
                    missing -> stringResource(R.string.ister_not_found)
                    address.isBlank() -> stringResource(R.string.ister_address_about)
                    else -> stringResource(R.string.ister_opens_browser)
                },
            )
        },
        isError = missing,
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { submit() }),
    )
    MainButton(onClick = submit, Modifier.fillMaxWidth(), enabled = address.isNotBlank() && !model.busy) {
        Text(stringResource(R.string.sign_in_ister))
    }
}

@Composable
private fun JellyfinSignIn(model: AppModel) {
    val again = model.jellyfinAgain
    var address by rememberSaveable { mutableStateOf(again?.first.orEmpty()) }
    var name by rememberSaveable { mutableStateOf(again?.second.orEmpty()) }
    // Not kept when the app is put away: a password belongs nowhere but here.
    var password by remember { mutableStateOf("") }
    // What answers at the address, looked up a moment after the typing stops.
    var looking by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf<nl.g4d.girens.core.JellyfinFound?>(null) }
    var missing by remember { mutableStateOf(false) }
    LaunchedEffect(address) {
        looking = false
        found = null
        missing = false
        if (address.isBlank()) return@LaunchedEffect
        delay(600)
        looking = true
        val server = model.findJellyfin(address)
        looking = false
        found = server
        missing = server == null
    }

    // A code that waits to be approved takes the place of the form.
    val code = model.jellyfinCode
    if (code != null) {
        val context = LocalContext.current.applicationContext
        // The other device is in hand now, and the core has to stay awake.
        DisposableEffect(Unit) {
            CoreService.waitForSignIn(context)
            onDispose { CoreService.done(context) }
        }
        OutlinedCard(Modifier.fillMaxWidth()) {
            Column(
                Modifier.fillMaxWidth().padding(20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(stringResource(R.string.jellyfin_code_waiting), style = MaterialTheme.typography.titleMedium)
                Text(
                    stringResource(R.string.jellyfin_code_how),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
                Text(
                    code.toList().joinToString(" "),
                    style = MaterialTheme.typography.displaySmall,
                    fontFamily = androidx.compose.ui.text.font.FontFamily.Monospace,
                )
                CircularProgressIndicator()
                TextButton(onClick = model::cancelJellyfinCode) { Text(stringResource(R.string.cancel)) }
            }
        }
        return
    }

    val filled = address.isNotBlank() && name.isNotBlank()
    val refused = stringResource(R.string.jellyfin_refused)
    val submit = { if (filled && !model.busy) model.signInJellyfin(address, name, password, refused) }
    if (again != null) {
        Text(
            stringResource(R.string.session_ended, again.first),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.error,
        )
    }
    OutlinedTextField(
        address,
        onValueChange = { address = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.sign_in_ister_address)) },
        supportingText = {
            Text(
                when {
                    looking -> stringResource(R.string.ister_looking)
                    found != null -> stringResource(R.string.jellyfin_found, found?.name.orEmpty())
                    missing -> stringResource(R.string.jellyfin_not_found)
                    else -> stringResource(R.string.jellyfin_address_about)
                },
            )
        },
        isError = missing,
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Next),
    )
    OutlinedTextField(
        name,
        onValueChange = { name = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.jellyfin_username)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
    )
    OutlinedTextField(
        password,
        onValueChange = { password = it },
        Modifier.fillMaxWidth(),
        label = { Text(stringResource(R.string.password)) },
        singleLine = true,
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
        keyboardActions = KeyboardActions(onGo = { submit() }),
    )
    MainButton(onClick = submit, Modifier.fillMaxWidth(), enabled = filled && !model.busy) {
        Text(stringResource(R.string.sign_in_jellyfin))
    }
    // Only where the server takes a code.
    if (found?.quickConnect == true) {
        OutlinedCard(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Column {
                    Text(stringResource(R.string.jellyfin_code), style = MaterialTheme.typography.titleMedium)
                    Text(
                        stringResource(R.string.jellyfin_code_about),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                OutlinedButton(
                    onClick = { model.signInJellyfinCode(address) },
                    Modifier.fillMaxWidth(),
                    enabled = !model.busy,
                ) { Text(stringResource(R.string.jellyfin_code)) }
            }
        }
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
    val tv = LocalTv.current
    Centered(if (tv) 640.dp else 420.dp) {
        if (tv) {
            Text(
                stringResource(if (stage.plex) R.string.sign_in_plex else R.string.sign_in_ister),
                style = MaterialTheme.typography.headlineSmall,
                textAlign = TextAlign.Center,
            )
            // No browser here: the page goes to a phone, which scans it. The
            // code to type stands beside it, so that all of it is in view.
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                QrCode(stage.login.url, Modifier.size(240.dp))
                Column(
                    Modifier.weight(1f),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(stringResource(R.string.sign_in_scan), style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
                    LinkCode(stage)
                }
            }
            CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
        } else {
            CircularProgressIndicator()
            Text(
                stringResource(if (stage.plex) R.string.sign_in_plex_waiting else R.string.sign_in_ister_waiting),
                textAlign = TextAlign.Center,
            )
            LinkCode(stage)
            OutlinedButton(onClick = { openBrowser(stage.login.url) }) {
                Text(stringResource(R.string.open_browser_again))
            }
        }
        TextButton(onClick = model::cancelSignIn) { Text(stringResource(R.string.cancel)) }
    }
}

/** The code to type on another device, and where. */
@Composable
private fun LinkCode(stage: Stage.Waiting) {
    val code = stage.login.linkCode ?: return
    val page = stage.login.linkPage ?: return
    Text(
        stringResource(R.string.link_code_about, page.substringAfter("://")),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
    Text(code, style = MaterialTheme.typography.displaySmall, fontFamily = FontFamily.Monospace, maxLines = 1)
}

/** `text` as a QR code, dark on white whatever the theme: a camera reads it that way. */
@Composable
fun QrCode(text: String, modifier: Modifier = Modifier) {
    val squares = remember(text) {
        QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 4))
    }
    Canvas(modifier.clip(RoundedCornerShape(12.dp)).background(Color.White)) {
        val side = size.minDimension / squares.width
        for (y in 0 until squares.height) {
            for (x in 0 until squares.width) {
                if (squares[x, y]) drawRect(Color.Black, Offset(x * side, y * side), Size(side + 0.5f, side + 0.5f))
            }
        }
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
        TextButton(onClick = model::toOverview) { Text(stringResource(R.string.to_servers)) }
    }
}
