package nl.g4d.girens.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import nl.g4d.girens.Core
import nl.g4d.girens.R
import nl.g4d.girens.core.AccountSettings
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.ControlScope
import nl.g4d.girens.core.SharingSettings
import nl.g4d.girens.core.VisibleScope
import java.util.Locale

/** The languages there are, by the three letters a server names them with. */
private val languages: Map<String, Locale> by lazy {
    Locale.getISOLanguages().mapNotNull { code ->
        val locale = Locale.forLanguageTag(code)
        try {
            locale.isO3Language.takeIf { it.isNotEmpty() }?.let { it to locale }
        } catch (err: java.util.MissingResourceException) {
            null
        }
    }.toMap()
}

/** What a language is called in the language of the phone. */
private fun languageName(code: String): String {
    val locale = languages[code] ?: Locale.forLanguageTag(code)
    val name = locale.getDisplayLanguage(Locale.getDefault())
    return name.ifEmpty { code }.replaceFirstChar { it.titlecase(Locale.getDefault()) }
}

@Composable
private fun SettingsHeading(title: String, hint: String?) {
    Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 24.dp, bottom = 8.dp)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        if (hint != null) {
            Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

/** Languages in the order they are wanted in, to move up, remove and add to. */
@Composable
private fun LanguageList(chosen: List<String>, onChange: (List<String>) -> Unit) {
    var adds by remember { mutableStateOf(false) }
    SettingsGroup {
        if (chosen.isEmpty()) {
            Text(
                stringResource(R.string.no_preference),
                Modifier.padding(16.dp),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        chosen.forEachIndexed { index, code ->
            Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("${index + 1}.  ${languageName(code)}", Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                if (index > 0) {
                    IconButton(
                        onClick = {
                            val moved = chosen.toMutableList()
                            moved.add(index - 1, moved.removeAt(index))
                            onChange(moved)
                        },
                    ) { Icon(Icons.Default.KeyboardArrowUp, stringResource(R.string.move_up)) }
                }
                IconButton(onClick = { onChange(chosen - code) }) { Icon(Icons.Default.Close, stringResource(R.string.remove)) }
            }
            HorizontalDivider()
        }
        SettingsLine(icon = { Icon(Icons.Default.Add, null) }, title = stringResource(R.string.add_language), about = null) { adds = true }
    }
    if (adds) {
        LanguagePicker(chosen, onClose = { adds = false }) { onChange(chosen + it) }
    }
}

/** Every language, the ones of the phone first, to find one by typing. */
@Composable
private fun LanguagePicker(taken: List<String>, onClose: () -> Unit, onChosen: (String) -> Unit) {
    var query by remember { mutableStateOf("") }
    val all = remember {
        val own = Locale.getDefault().let { runCatching { it.isO3Language }.getOrNull() }
        languages.keys.map { it to languageName(it) }.sortedWith(
            compareBy({ it.first != own && it.first != "eng" }, { it.second.lowercase() }),
        )
    }
    val shown = all.filter { (code, name) -> code !in taken && (query.isBlank() || name.contains(query.trim(), ignoreCase = true) || code == query.trim().lowercase()) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.add_language)) },
        confirmButton = { TextButton(onClick = onClose) { Text(stringResource(R.string.cancel)) } },
        text = {
            Column {
                OutlinedTextField(query, onValueChange = { query = it }, modifier = Modifier.tvFields(), singleLine = true, label = { Text(stringResource(R.string.search_language)) })
                LazyColumn(Modifier.heightIn(max = 360.dp).padding(top = 8.dp)) {
                    items(shown, key = { it.first }) { (code, name) ->
                        Text(
                            name,
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    onClose()
                                    onChosen(code)
                                }
                                .padding(vertical = 12.dp),
                        )
                    }
                }
            }
        },
    )
}

/** The languages to hear and to read, and what goes with them; kept with the account. */
@Composable
fun LanguageSettings(model: AppModel, padding: PaddingValues) {
    var settings by remember { mutableStateOf<AccountSettings?>(null) }
    LaunchedEffect(Unit) {
        settings = try {
            Core.bridge.accountSettings()
        } catch (err: BridgeException) {
            null
        }
    }
    fun save(changed: AccountSettings) {
        settings = changed
        model.act { Core.bridge.setAccountSettings(changed) }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        val known = settings
        if (known == null) {
            SkeletonLines(4)
            return@Column
        }
        Text(
            stringResource(R.string.language_applies),
            Modifier.padding(horizontal = 16.dp),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        SettingsHeading(stringResource(R.string.spoken_languages), stringResource(R.string.spoken_hint))
        LanguageList(known.audioLanguages) { save(known.copy(audioLanguages = it)) }
        SettingsHeading(stringResource(R.string.subtitle_languages), stringResource(R.string.subtitle_hint))
        LanguageList(known.subtitleLanguages) { save(known.copy(subtitleLanguages = it)) }
        SettingsHeading(stringResource(R.string.playback), null)
        SettingsGroup {
            SettingsSwitch(
                stringResource(R.string.hide_matching),
                stringResource(R.string.hide_matching_about),
                known.hideSubtitlesMatchingAudio,
            ) { save(known.copy(hideSubtitlesMatchingAudio = it)) }
            HorizontalDivider()
            SettingsSwitch(
                stringResource(R.string.auto_skip_intro),
                stringResource(R.string.auto_skip_intro_about),
                known.autoSkipIntro,
            ) { save(known.copy(autoSkipIntro = it)) }
        }
    }
}

/** The people who may, to tick. */
@Composable
private fun People(settings: SharingSettings, chosen: List<String>, onChange: (List<String>) -> Unit) {
    Column(Modifier.padding(start = 24.dp)) {
        for (person in settings.people) {
            Row(
                Modifier.fillMaxWidth().clickable { onChange(if (person.id in chosen) chosen - person.id else chosen + person.id) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(person.id in chosen, onCheckedChange = null, Modifier.padding(12.dp))
                Text(person.name)
            }
        }
    }
}

/** Who may see what the user plays and who may control it; kept with the account. */
@Composable
fun SharingSettingsScreen(model: AppModel, padding: PaddingValues) {
    var settings by remember { mutableStateOf<SharingSettings?>(null) }
    LaunchedEffect(Unit) {
        settings = try {
            Core.bridge.sharingSettings()
        } catch (err: BridgeException) {
            null
        }
    }
    fun save(changed: SharingSettings) {
        settings = changed
        model.act { Core.bridge.setSharingSettings(changed) }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp)) {
        val known = settings
        if (known == null) {
            SkeletonLines(4)
            return@Column
        }
        SettingsHeading(stringResource(R.string.now_playing_visibility), null)
        SettingsGroup {
            for ((scope, name) in listOf(
                VisibleScope.EVERYONE to R.string.scope_everyone,
                VisibleScope.PEOPLE to R.string.scope_people,
                VisibleScope.NOBODY to R.string.scope_private,
            )) {
                Choice(stringResource(name), known.visible == scope) { save(known.copy(visible = scope)) }
                if (scope == VisibleScope.PEOPLE && known.visible == scope) {
                    People(known, known.visibleTo) { save(known.copy(visibleTo = it)) }
                }
            }
        }
        SettingsHeading(stringResource(R.string.remote_control_sharing), null)
        SettingsGroup {
            for ((scope, name) in listOf(
                ControlScope.WHOEVER_SEES to R.string.scope_same,
                ControlScope.EVERYONE to R.string.scope_everyone,
                ControlScope.PEOPLE to R.string.scope_people,
                ControlScope.NOBODY to R.string.scope_private,
            )) {
                Choice(stringResource(name), known.control == scope) { save(known.copy(control = scope)) }
                if (scope == ControlScope.PEOPLE && known.control == scope) {
                    People(known, known.controlledBy) { save(known.copy(controlledBy = it)) }
                }
            }
        }
    }
}
