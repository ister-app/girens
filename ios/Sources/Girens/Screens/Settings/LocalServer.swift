#if os(macOS)
import AppKit
import SwiftUI

// The server that comes with the app on a computer, for someone who has
// none, and lending a server elsewhere this computer to convert video with.
// Only a Mac has these: an iPhone runs no server.

/// What the questions about the server on this computer come down to, apart
/// from how they are asked.
enum LocalServerChoices {
    /// The fewest characters the server takes as a password.
    static let shortestPassword = 8

    /// The kinds of library a folder is asked for, with the name the library gets.
    static var kinds: [(kind: String, name: String)] {
        [
            ("MOVIE", L("local_films")),
            ("SHOW", L("local_series")),
            ("MUSIC", L("local_music")),
            ("BOOK", L("local_books")),
            ("COMIC", L("local_comics")),
            ("PHOTO", L("local_photos")),
        ]
    }

    /// The settings with the chosen folders put in: one library per kind
    /// that has folders. Libraries of kinds that are not asked for stay as
    /// they were, and so does the name of a library that exists.
    static func withFolders(
        _ settings: LocalServerSettings, _ chosen: [(kind: String, name: String, folders: [String])]
    ) -> LocalServerSettings {
        var settings = settings
        for (kind, name, folders) in chosen {
            let existing = settings.libraries.firstIndex { $0.kind == kind }
            switch (existing, folders.isEmpty) {
            case (let index?, true): settings.libraries.remove(at: index)
            case (let index?, false): settings.libraries[index].folders = folders
            case (nil, true): break
            case (nil, false): settings.libraries.append(LocalLibrary(name: name, kind: kind, folders: folders))
            }
        }
        return settings
    }

    /// Whether the server would take this account: only what can work is sent.
    static func accountFits(username: String, password: String, repeated: String) -> Bool {
        let name = username.trimmingCharacters(in: .whitespacesAndNewlines)
        return !name.isEmpty
            && !name.unicodeScalars.contains { $0.properties.isWhitespace }
            // Counted as the server counts them.
            && password.unicodeScalars.count >= shortestPassword
            && password == repeated
    }
}

/// The answers to the questions, as the form holds them while they are typed.
struct LocalServerAnswers {
    var username = NSUserName()
    var password = ""
    var repeated = ""
    var name: String
    var onNetwork: Bool
    /// The folders that were chosen, by the kind of what is in them.
    var folders: [String: [String]] = [:]
    var tmdb: String

    /// With the settings of a server that runs already, or for a new one.
    init(_ settings: LocalServerSettings? = nil) {
        name = settings?.name ?? Host.current().localizedName ?? "Mac"
        onNetwork = settings?.onNetwork ?? false
        tmdb = settings?.tmdbApiKey ?? ""
        for library in settings?.libraries ?? [] where folders[library.kind] == nil {
            folders[library.kind] = library.folders
        }
    }

    /// Whether the account of a new server is one the server would take.
    var accountFits: Bool {
        LocalServerChoices.accountFits(username: username, password: password, repeated: repeated)
    }

    /// `settings` as they are with these answers.
    @MainActor
    func settings(from settings: LocalServerSettings?) -> LocalServerSettings {
        let before = settings ?? LocalServerSettings(
            name: nil, onNetwork: false, address: nil, tmdbApiKey: nil, libraries: []
        )
        var after = LocalServerChoices.withFolders(
            before, LocalServerChoices.kinds.map { ($0.kind, $0.name, folders[$0.kind] ?? []) }
        )
        let called = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let key = tmdb.trimmingCharacters(in: .whitespacesAndNewlines)
        after.name = called.isEmpty ? nil : called
        after.onNetwork = onNetwork
        // Where the other devices sign in, which the server tells them itself.
        after.address = onNetwork ? bridge.localServerNetworkAddress() : nil
        after.tmdbApiKey = key.isEmpty ? nil : key
        return after
    }
}

/// The questions about the server on this computer, as sections of a form:
/// who runs it when it is new, what it is called, who may reach it, where
/// the media is and the key for posters.
struct LocalServerQuestions: View {
    @Binding var answers: LocalServerAnswers
    /// Whether the server is new: then the account of who runs it is asked too.
    let settingUp: Bool

    var body: some View {
        if settingUp {
            SwiftUI.Section {
                TextField(L("local_username"), text: $answers.username)
                    .textContentType(.username)
                    .autocorrectionDisabled()
                // Not kept anywhere: a password belongs nowhere but here.
                SecureField(L("password"), text: $answers.password)
                    .textContentType(.newPassword)
                SecureField(L("local_password_again"), text: $answers.repeated)
                    .textContentType(.newPassword)
            } header: {
                Text(L("local_account"))
            } footer: {
                Text(L("local_account_about"))
            }
        }
        SwiftUI.Section(L("local_server")) {
            TextField(L("local_name"), text: $answers.name)
            SettingsSwitch(
                title: L("local_on_network"), about: L("local_on_network_about"), on: answers.onNetwork
            ) { answers.onNetwork = $0 }
        }
        SwiftUI.Section {
            ForEach(LocalServerChoices.kinds, id: \.kind) { kind in
                FolderLines(title: kind.name, folders: Binding(
                    get: { answers.folders[kind.kind] ?? [] },
                    set: { answers.folders[kind.kind] = $0 }
                ))
            }
        } header: {
            Text(L("local_media"))
        } footer: {
            Text(L("local_media_about"))
        }
        SwiftUI.Section {
            TextField(L("local_tmdb_token"), text: $answers.tmdb)
                .autocorrectionDisabled()
            if let site = URL(string: "https://www.themoviedb.org/settings/api") {
                Link("themoviedb.org", destination: site)
            }
        } header: {
            Text(L("local_artwork"))
        } footer: {
            Text(L("local_artwork_about"))
        }
    }
}

/// One kind of media: the folders chosen for it, to add to and to take from.
private struct FolderLines: View {
    let title: String
    @Binding var folders: [String]

    private var about: String {
        switch folders.count {
        case 0: return L("local_no_folder")
        case 1: return folders[0]
        default: return LP("local_folders", folders.count)
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                    Text(about).font(.footnote).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                }
                Spacer(minLength: 8)
                Button(action: choose) {
                    Image(systemName: "folder.badge.plus")
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(L("local_add_folder"))
                .help(L("local_add_folder"))
            }
            ForEach(folders, id: \.self) { path in
                HStack {
                    Text(path).font(.footnote).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 8)
                    Button {
                        folders.removeAll { $0 == path }
                    } label: {
                        Image(systemName: "trash")
                    }
                    .buttonStyle(.borderless)
                    .accessibilityLabel(L("local_remove_folder"))
                    .help(L("local_remove_folder"))
                }
            }
        }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.title = L("local_choose_folder")
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        guard panel.runModal() == .OK else { return }
        for url in panel.urls where !folders.contains(url.path) {
            folders.append(url.path)
        }
    }
}

/// A new server on this computer, as a step of adding a server: the
/// questions it is set up with, in the form of the page.
struct LocalServerSetUp: View {
    @EnvironmentObject private var model: AppModel
    @State private var answers = LocalServerAnswers()

    var body: some View {
        LocalServerQuestions(answers: $answers, settingUp: true)
        SwiftUI.Section {
            MainButton(onClick: submit, enabled: answers.accountFits && !model.busy) {
                Text(L("local_set_up"))
            }
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        }
    }

    private func submit() {
        guard answers.accountFits, !model.busy else { return }
        model.setUpLocalServer(
            username: answers.username.trimmingCharacters(in: .whitespacesAndNewlines),
            password: answers.password,
            settings: answers.settings(from: nil)
        )
    }
}

/// What was chosen for the server on this computer when it was set up, to change.
struct LocalServerScreen: View {
    @EnvironmentObject private var model: AppModel
    /// The settings as the server has them; none until it told.
    @State private var settings: LocalServerSettings?
    @State private var answers = LocalServerAnswers()
    @State private var unread = false
    @State private var saving = false

    var body: some View {
        Group {
            if settings != nil {
                Form {
                    LocalServerQuestions(answers: $answers, settingUp: false)
                    SwiftUI.Section {
                        MainButton(onClick: save, enabled: !saving) {
                            Text(L("save"))
                        }
                        .listRowInsets(EdgeInsets())
                        .listRowBackground(Color.clear)
                    }
                }
            } else if unread {
                Text(L("local_settings_unread")).foregroundStyle(.secondary).padding(40)
            } else {
                ScrollView { SkeletonTexts(count: 5) }
            }
        }
        .navigationTitle(SettingsPart.localServer.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do {
                let asked = try await bridge.localServerSettings()
                answers = LocalServerAnswers(asked)
                settings = asked
            } catch {
                NSLog("girens: %@", String(describing: error))
                unread = true
            }
        }
    }

    private func save() {
        guard !saving else { return }
        let wanted = answers.settings(from: settings)
        // The server stops and starts with them, which takes a few seconds.
        saving = true
        Task {
            do {
                try await bridge.saveLocalServerSettings(settings: wanted)
                settings = wanted
                model.say(L("local_settings_saved"))
            } catch {
                NSLog("girens: %@", String(describing: error))
                model.say(L("local_settings_refused") + ": " + said(error))
            }
            saving = false
        }
    }
}

/// What the settings show about this computer and the connected server.
struct ThisComputer: Equatable {
    /// Whether this computer can be lent to the server to convert video with.
    var helps = false
    /// Whether the server is the one this app runs on this computer.
    var local = false
    /// Where other devices reach that server, when they may.
    var address: String?

    /// As it is now. `admin` tells whether the user runs the server: only
    /// then are the settings of the server on this computer theirs to see.
    @MainActor
    static func ask(admin: Bool) async -> ThisComputer {
        var known = ThisComputer()
        known.helps = (try? await bridge.canHelpTranscode()) ?? false
        if admin {
            known.local = (try? await bridge.isOnLocalServer()) ?? false
        }
        if known.local, let settings = try? await bridge.localServerSettings(), settings.onNetwork {
            known.address = bridge.localServerNetworkAddress()
        }
        return known
    }

    /// Whether there is anything to show.
    var shows: Bool { helps || local }
}

/// The sections of the settings about this computer: lending it to a server
/// elsewhere, or the settings of the server it runs itself.
struct ThisComputerSections: View {
    let computer: ThisComputer
    let onOpen: (SettingsPart) -> Void

    var body: some View {
        if computer.helps {
            SwiftUI.Section(L("this_computer")) {
                HelperSwitch()
                BackgroundSwitch()
            }
        }
        if computer.local {
            SwiftUI.Section {
                SettingsLine(
                    symbol: "folder.badge.gearshape", title: L("local_folders_settings"),
                    about: L("local_folders_settings_about")
                ) { onOpen(.localServer) }
                // Where the other devices of the house sign in, when they may.
                if let address = computer.address {
                    LabeledContent(L("local_address")) {
                        Text(address).textSelection(.enabled)
                    }
                }
                BackgroundSwitch()
            } header: {
                Text(L("this_computer"))
            } footer: {
                Text(L("local_runs_here"))
            }
        }
    }
}

/// Whether closing the window leaves Girens, and what this computer does
/// for others, running.
private struct BackgroundSwitch: View {
    @AppStorage(MacBackground.setting) private var stays = true

    var body: some View {
        SettingsSwitch(title: L("background_keep"), about: L("background_keep_about"), on: stays) { stays = $0 }
    }
}

extension HelperStanding {
    /// What to tell about where this computer stands with the server.
    var text: String {
        switch self {
        case .notAdded: return L("helper_not_added")
        case .starting: return L("helper_starting")
        case .waiting: return L("helper_waiting")
        case .ready: return L("helper_ready")
        case .working: return L("helper_working")
        case .unreachable: return L("helper_unreachable")
        case .removed: return L("helper_removed")
        }
    }

    /// Whether the computer is part of the cluster, or asked to be.
    var added: Bool { self != .notAdded && self != .removed }
}

/// Lending the server this computer to convert video with: a switch, with
/// where the computer stands under its name.
private struct HelperSwitch: View {
    @EnvironmentObject private var model: AppModel
    @State private var standing = HelperStanding.notAdded
    @State private var on = false
    /// While the server is asked to add or remove this computer.
    @State private var changing = false

    var body: some View {
        SettingsSwitch(title: L("helper_help"), about: standing.text, on: on, onChange: change)
            .disabled(changing)
            .task {
                if let now = try? await bridge.helperStanding() {
                    standing = now
                    on = now.added
                }
                // The standing changes by what happens at the server; it is
                // looked at for as long as the line is there.
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(2))
                    if Task.isCancelled { break }
                    if !changing, let now = try? await bridge.helperStanding(), !changing {
                        standing = now
                    }
                }
            }
    }

    private func change(_ wanted: Bool) {
        guard !changing else { return }
        on = wanted
        changing = true
        Task {
            do {
                if wanted {
                    try await bridge.helpTranscode()
                } else {
                    try await bridge.stopHelpingTranscode()
                }
            } catch {
                NSLog("girens: %@", String(describing: error))
                model.say(L(wanted ? "helper_add_failed" : "helper_remove_failed"))
                on = !wanted
            }
            if let now = try? await bridge.helperStanding() {
                standing = now
            }
            changing = false
        }
    }
}
#endif
