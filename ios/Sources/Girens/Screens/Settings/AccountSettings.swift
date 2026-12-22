import SwiftUI

/// The languages there are: the two letters the system names each with, by
/// the three letters a server names it with.
private let languages: [String: String] = {
    var known: [String: String] = [:]
    for code in Locale.LanguageCode.isoLanguageCodes {
        if let two = code.identifier(.alpha2), let three = code.identifier(.alpha3) {
            known[three] = two
        }
    }
    return known
}()

/// What a language is called in the language of the phone.
private func languageName(_ code: String) -> String {
    let name = Locale.current.localizedString(forLanguageCode: languages[code] ?? code) ?? ""
    let shown = name.isEmpty ? code : name
    return shown.prefix(1).capitalized(with: Locale.current) + shown.dropFirst()
}

/// Which of the two lists of languages a language is added to.
private enum LanguageKind: String, Identifiable {
    case audio, subtitles

    var id: String { rawValue }
}

/// Languages in the order they are wanted in, to move, remove and add to.
private struct LanguageList: View {
    let title: String
    let hint: String
    let chosen: [String]
    let onAdd: () -> Void
    let onChange: ([String]) -> Void

    var body: some View {
        SwiftUI.Section {
            if chosen.isEmpty {
                Text(L("no_preference")).foregroundStyle(.secondary)
            }
            ForEach(Array(chosen.enumerated()), id: \.element) { index, code in
                HStack {
                    Text("\(index + 1).").foregroundStyle(.secondary).monospacedDigit()
                    Text(languageName(code))
                }
                .accessibilityElement(children: .combine)
                .accessibilityAction(named: Text(L("move_up"))) {
                    if index > 0 {
                        var moved = chosen
                        moved.swapAt(index, index - 1)
                        onChange(moved)
                    }
                }
            }
            .onMove { from, to in
                var moved = chosen
                moved.move(fromOffsets: from, toOffset: to)
                onChange(moved)
            }
            .onDelete { at in
                var fewer = chosen
                fewer.remove(atOffsets: at)
                onChange(fewer)
            }
            Button(action: onAdd) {
                Label(L("add_language"), systemImage: "plus")
            }
        } header: {
            Text(title)
        } footer: {
            Text(hint)
        }
    }
}

/// Every language, the ones of the phone first, to find one by typing.
private struct LanguagePicker: View {
    @Environment(\.dismiss) private var dismiss
    let taken: [String]
    let onChosen: (String) -> Void

    @State private var query = ""
    @State private var all: [(code: String, name: String)] = []

    private var shown: [(code: String, name: String)] {
        let asked = query.trimmingCharacters(in: .whitespaces)
        return all.filter { language in
            !taken.contains(language.code)
                && (asked.isEmpty
                    || language.name.localizedCaseInsensitiveContains(asked)
                    || language.code == asked.lowercased())
        }
    }

    var body: some View {
        NavigationStack {
            List(shown, id: \.code) { language in
                Button {
                    dismiss()
                    onChosen(language.code)
                } label: {
                    Text(language.name).foregroundStyle(Color.primary)
                }
            }
            .listStyle(.plain)
            .searchable(
                text: $query,
                placement: .underTitle,
                prompt: L("search_language")
            )
            .autocorrectionDisabled()
            .navigationTitle(L("add_language"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L("cancel")) { dismiss() }
                }
            }
        }
        .onAppear {
            if all.isEmpty {
                all = sorted()
            }
        }
    }

    private func sorted() -> [(code: String, name: String)] {
        let own = Locale.current.language.languageCode?.identifier(.alpha3)
        func first(_ code: String) -> Bool { code == own || code == "eng" }
        return languages.keys.map { (code: $0, name: languageName($0)) }.sorted { one, other in
            if first(one.code) != first(other.code) {
                return first(one.code)
            }
            return one.name.localizedCaseInsensitiveCompare(other.name) == .orderedAscending
        }
    }
}

/// The languages to hear and to read, and what goes with them; kept with the account.
struct LanguageSettings: View {
    @EnvironmentObject private var model: AppModel
    @State private var settings: AccountSettings?
    @State private var adds: LanguageKind?

    var body: some View {
        Group {
            if let known = settings {
                form(known)
            } else {
                ScrollView { SkeletonLines(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.language.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            settings = try? await bridge.accountSettings()
        }
    }

    private func form(_ known: AccountSettings) -> some View {
        Form {
            SwiftUI.Section {
                Text(L("language_applies")).font(.footnote).foregroundStyle(.secondary)
            }
            LanguageList(
                title: L("spoken_languages"),
                hint: L("spoken_hint"),
                chosen: known.audioLanguages,
                onAdd: { adds = .audio }
            ) { changed in
                var next = known
                next.audioLanguages = changed
                save(next)
            }
            LanguageList(
                title: L("subtitle_languages"),
                hint: L("subtitle_hint"),
                chosen: known.subtitleLanguages,
                onAdd: { adds = .subtitles }
            ) { changed in
                var next = known
                next.subtitleLanguages = changed
                save(next)
            }
            SwiftUI.Section(L("playback")) {
                SettingsSwitch(
                    title: L("hide_matching"),
                    about: L("hide_matching_about"),
                    on: known.hideSubtitlesMatchingAudio
                ) { on in
                    var next = known
                    next.hideSubtitlesMatchingAudio = on
                    save(next)
                }
                SettingsSwitch(
                    title: L("auto_skip_intro"),
                    about: L("auto_skip_intro_about"),
                    on: known.autoSkipIntro
                ) { on in
                    var next = known
                    next.autoSkipIntro = on
                    save(next)
                }
            }
        }
        .toolbar {
            if known.audioLanguages.count > 1 || known.subtitleLanguages.count > 1 {
                #if os(iOS)
                EditButton()
                #endif
            }
        }
        .sizedSheet(item: $adds) { kind in
            LanguagePicker(taken: kind == .audio ? known.audioLanguages : known.subtitleLanguages) { code in
                // Read again: what was known when the sheet opened may be old.
                guard var next = settings else { return }
                if kind == .audio {
                    next.audioLanguages.append(code)
                } else {
                    next.subtitleLanguages.append(code)
                }
                save(next)
            }
        }
    }

    private func save(_ changed: AccountSettings) {
        settings = changed
        model.act { try await bridge.setAccountSettings(settings: changed) }
    }
}

/// The people who may, to tick.
private struct People: View {
    let settings: SharingSettings
    let chosen: [String]
    let onChange: ([String]) -> Void

    var body: some View {
        ForEach(settings.people, id: \.id) { person in
            SettingsTick(title: person.name, ticked: chosen.contains(person.id)) {
                onChange(
                    chosen.contains(person.id) ? chosen.filter { $0 != person.id } : chosen + [person.id]
                )
            }
        }
    }
}

/// Who may see what the user plays and who may control it; kept with the account.
struct SharingSettingsScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var settings: SharingSettings?

    private let visible: [(VisibleScope, String)] = [
        (.everyone, "scope_everyone"),
        (.people, "scope_people"),
        (.nobody, "scope_private"),
    ]
    private let control: [(ControlScope, String)] = [
        (.whoeverSees, "scope_same"),
        (.everyone, "scope_everyone"),
        (.people, "scope_people"),
        (.nobody, "scope_private"),
    ]

    var body: some View {
        Group {
            if let known = settings {
                form(known)
            } else {
                ScrollView { SkeletonLines(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.sharing.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            settings = try? await bridge.sharingSettings()
        }
    }

    private func form(_ known: SharingSettings) -> some View {
        Form {
            SwiftUI.Section(L("now_playing_visibility")) {
                ForEach(visible, id: \.0) { scope, name in
                    SettingsChoice(title: L(name), selected: known.visible == scope) {
                        var next = known
                        next.visible = scope
                        save(next)
                    }
                    if scope == .people && known.visible == scope {
                        People(settings: known, chosen: known.visibleTo) { chosen in
                            var next = known
                            next.visibleTo = chosen
                            save(next)
                        }
                    }
                }
            }
            SwiftUI.Section(L("remote_control_sharing")) {
                ForEach(control, id: \.0) { scope, name in
                    SettingsChoice(title: L(name), selected: known.control == scope) {
                        var next = known
                        next.control = scope
                        save(next)
                    }
                    if scope == .people && known.control == scope {
                        People(settings: known, chosen: known.controlledBy) { chosen in
                            var next = known
                            next.controlledBy = chosen
                            save(next)
                        }
                    }
                }
            }
        }
    }

    private func save(_ changed: SharingSettings) {
        settings = changed
        model.act { try await bridge.setSharingSettings(settings: changed) }
    }
}
