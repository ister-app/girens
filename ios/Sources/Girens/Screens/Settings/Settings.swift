import SwiftUI

/// What the user sets, and what there is to know about the server: the
/// same groups in the same order as in the other applications, each a
/// section with its name above it. Who is signed in comes first, as in
/// the settings of the system.
struct SettingsScreen: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    /// Who runs the server gets the pages to do so.
    @State private var admin = false
    /// Whether that server tells what went wrong on it.
    @State private var diagnostics = false
    @State private var signsOut = false
    /// How things play now, to say so on the line that leads there.
    @State private var playback: String?
    #if os(macOS)
    /// What there is to set about this computer and the server.
    @State private var computer = ThisComputer()
    #endif

    var body: some View {
        Form {
            SwiftUI.Section {
                SettingsLine(
                    symbol: "person.crop.circle.fill",
                    title: model.account?.name ?? server.name ?? L("server"),
                    about: signedInAt
                )
            }
            SwiftUI.Section(L("playback")) {
                line("play", .playback, about: playback)
                if server.hasAccountSettings {
                    line("captions.bubble", .language)
                }
                line("moon.zzz", .sleep, about: L(SleepPrefs.auto ? "on" : "off"))
            }
            #if os(iOS)
            if model.photoConfig?.canUpload == true {
                SwiftUI.Section(L("this_device")) {
                    line(
                        "arrow.clockwise.icloud", .photoBackup,
                        about: L(PhotoBackup.isFor(model.account?.id) ? "on" : "off")
                    )
                }
            }
            #endif
            if server.hasAccountSettings || server.hasDevices {
                SwiftUI.Section(L("sharing_and_devices")) {
                    if server.hasAccountSettings {
                        line("person.2", .sharing)
                    }
                    if server.hasDevices {
                        line("laptopcomputer.and.iphone", .devices)
                    }
                }
            }
            #if os(macOS)
            ThisComputerSections(computer: computer) { model.open(.settings(part: $0)) }
            #endif
            if admin {
                SwiftUI.Section(L("server_management")) {
                    ManagementLines(diagnostics: diagnostics) { model.open(.settings(part: $0)) }
                }
            }
            SwiftUI.Section(L("about")) {
                SettingsLine(symbol: "info.circle", title: L("app_name"), about: appVersion.map { L("version", $0) }) {
                    model.open(.settings(part: .about))
                }
            }
            SwiftUI.Section(L("account")) {
                AccountLines(signsOut: $signsOut)
            }
        }
        .navigationTitle(L("settings"))
        .signOutDialog($signsOut)
        .task(id: server.id) {
            // What the server said last time shows until it answers again.
            admin = Answers.get("settings/admin") ?? false
            diagnostics = Answers.get("settings/diagnostics") ?? false
            playback = await playbackSummary(server)
            if let asked = try? await bridge.isAdmin() {
                admin = asked
                Answers.put("settings/admin", asked)
                if asked, let has = try? await bridge.hasDiagnostics() {
                    diagnostics = has
                    Answers.put("settings/diagnostics", has)
                } else if !asked {
                    diagnostics = false
                }
            }
            #if os(macOS)
            computer = await ThisComputer.ask(admin: admin)
            #endif
        }
        // Back from the page where it was changed.
        .onAppear { Task { playback = await playbackSummary(server) } }
        #if os(macOS)
        .onAppear {
            Task {
                // Not before the server told who runs it: the task above asks then.
                if admin {
                    computer = await ThisComputer.ask(admin: admin)
                }
            }
        }
        #endif
    }

    /// The server, and where it is, under the name of who is signed in.
    private var signedInAt: String {
        [model.account == nil ? nil : server.name, server.host].compactMap { $0 }.joined(separator: " · ")
    }

    /// The line that leads to a page of the settings.
    private func line(_ symbol: String, _ part: SettingsPart, about: String? = nil) -> some View {
        SettingsLine(symbol: symbol, title: part.title, about: about) {
            model.open(.settings(part: part))
        }
    }
}

/// The version of the app, as its bundle has it.
var appVersion: String? {
    Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
}

/// How things play now, in a few words: as they are, or converted to a size.
@MainActor
func playbackSummary(_ server: ServerInfo) async -> String? {
    guard let direct = try? await bridge.setting(key: "play-media-direct") else { return nil }
    if direct == "true" {
        return L("play_direct")
    }
    guard server.canChooseResolution,
          let stored = try? await bridge.setting(key: "transcode-media-to-resolution"),
          let size = bridge.transcodeResolutions().first(where: { $0.value == stored })
    else { return nil }
    return L("converted_to", size.name)
}

/// The lines that lead to running the server, each with a picture of its own.
struct ManagementLines: View {
    @EnvironmentObject private var model: AppModel
    let diagnostics: Bool
    let onOpen: (SettingsPart) -> Void

    var body: some View {
        line("server.rack", .server)
        line("person.3", .users)
        if model.photoConfig?.available == true {
            line("photo.on.rectangle.angled", .photoFolders)
        }
        line(
            "square.and.arrow.up", .libraryUpload,
            about: model.libraryUpload.map { $0.failed == nil ? $0.text : L("mng_up_interrupted") }
        )
        line("waveform.path.ecg", .activity)
        if diagnostics {
            line("stethoscope", .diagnostics)
        }
    }

    private func line(_ symbol: String, _ part: SettingsPart, about: String? = nil) -> some View {
        SettingsLine(symbol: symbol, title: part.title, about: about) { onOpen(part) }
    }
}

/// Going to another server, and signing out of this one: that asks first.
struct AccountLines: View {
    @EnvironmentObject private var model: AppModel
    @Binding var signsOut: Bool

    var body: some View {
        if model.account?.kind == .plex {
            SettingsLine(symbol: "rectangle.stack", title: L("servers_of_account")) { model.otherServer() }
        }
        SettingsLine(symbol: "square.stack.3d.up", title: L("servers")) { model.toOverview() }
        Button(role: .destructive) {
            signsOut = true
        } label: {
            Label(L("sign_out"), systemImage: "rectangle.portrait.and.arrow.right")
        }
    }
}

extension View {
    /// Asks whether to sign out, and says what that forgets.
    func signOutDialog(_ shown: Binding<Bool>) -> some View {
        modifier(SignOutDialog(shown: shown))
    }
}

private struct SignOutDialog: ViewModifier {
    @EnvironmentObject private var model: AppModel
    @Binding var shown: Bool

    func body(content: Content) -> some View {
        content.confirmationDialog(
            L("remove_server_title", model.account?.shownName ?? ""), isPresented: $shown, titleVisibility: .visible
        ) {
            Button(L("sign_out"), role: .destructive) { model.signOut() }
            Button(L("cancel"), role: .cancel) {}
        } message: {
            Text(L("remove_server_text"))
        }
    }
}

extension SettingsPart {
    /// What the page is called, on its line and above it.
    var title: String {
        switch self {
        case .playback: return L("playback")
        case .sleep: return L("sleep_timer")
        case .language: return L("language_settings")
        case .sharing: return L("sharing_settings")
        case .downloads: return L("downloads")
        case .photoBackup: return L("photo_backup")
        case .nowPlaying: return L("now_playing")
        case .devices: return L("devices")
        case .about: return L("about")
        case .server: return L("admin_server")
        case .users: return L("admin_users")
        case .activity: return L("admin_activity")
        case .diagnostics: return L("diag_title")
        case .failedWork: return L("diag_failed")
        case .incomplete: return L("diag_incomplete")
        case .upkeep: return L("diag_upkeep")
        case .nodeSettings: return L("diag_settings")
        case .fileOnServer: return L("diag_file")
        case .conversion: return L("diag_conversion_title")
        case .photoFolders: return L("mng_photo_folders")
        case .libraryUpload: return L("mng_upload")
        case .directoryCheck: return L("mng_check_directory")
        #if os(macOS)
        case .localServer: return L("local_title")
        #endif
        }
    }
}

/// How the video and sound of the server are played.
struct PlaybackSettings: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    @State private var direct: String?
    @State private var resolution: String?
    @State private var clips: String?
    /// Kept by the server with the account, where it keeps such things.
    @State private var account: AccountSettings?

    /// The sizes the server can convert video to: the same list in every application.
    private let resolutions = bridge.transcodeResolutions()

    var body: some View {
        Form {
            SettingsGroup {
                SettingsSwitch(title: L("play_direct"), about: L("play_direct_about"), on: direct == "true") { on in
                    direct = String(on)
                    set("play-media-direct", String(on))
                }
                SettingsSwitch(title: L("prefer_clips"), about: L("prefer_clips_about"), on: clips == "true") { on in
                    clips = String(on)
                    set("prefer-music-clips", String(on))
                }
                if let known = account {
                    SettingsSwitch(
                        title: L("auto_skip_intro"), about: L("auto_skip_intro_about"), on: known.autoSkipIntro
                    ) { on in
                        var next = known
                        next.autoSkipIntro = on
                        account = next
                        model.act { try await bridge.setAccountSettings(settings: next) }
                    }
                }
            }
            if server.canChooseResolution && direct != "true" {
                SwiftUI.Section(L("resolution")) {
                    ForEach(resolutions, id: \.value) { size in
                        SettingsChoice(title: size.name, selected: resolution == size.value) {
                            resolution = size.value
                            set("transcode-media-to-resolution", size.value)
                        }
                    }
                }
            }
        }
        .navigationTitle(SettingsPart.playback.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            direct = try? await bridge.setting(key: "play-media-direct")
            resolution = try? await bridge.setting(key: "transcode-media-to-resolution")
            clips = try? await bridge.setting(key: "prefer-music-clips")
            if server.hasAccountSettings {
                account = try? await bridge.accountSettings()
            }
        }
    }

    private func set(_ key: String, _ value: String) {
        model.act { try await bridge.setSetting(key: key, value: value) }
    }
}

/// A setting that is on or off, with what it does under its name.
struct SettingsSwitch: View {
    let title: String
    let about: String?
    let on: Bool
    let onChange: (Bool) -> Void

    var body: some View {
        Toggle(isOn: Binding(get: { on }, set: { onChange($0) })) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                if let about {
                    Text(about).font(.footnote).foregroundStyle(.secondary)
                }
            }
        }
    }
}

/// Lines of the settings that belong together: a section of the `Form` or
/// `List` they are in.
struct SettingsGroup<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        SwiftUI.Section { content() }
    }
}

/// A line of the settings; one with `onClick` leads on.
struct SettingsLine<Icon: View>: View {
    let icon: Icon
    let title: String
    let about: String?
    let onClick: (() -> Void)?

    init(@ViewBuilder icon: () -> Icon, title: String, about: String?, onClick: (() -> Void)? = nil) {
        self.icon = icon()
        self.title = title
        self.about = about
        self.onClick = onClick
    }

    var body: some View {
        if let onClick {
            Button(action: onClick) {
                HStack(spacing: 8) {
                    line
                    Image(systemName: "chevron.forward")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.tertiary)
                }
                .contentShape(Rectangle())
            }
            #if os(macOS)
            // A line of the page, not a button on it.
            .buttonStyle(.plain)
            #endif
        } else {
            line
        }
    }

    private var line: some View {
        HStack(spacing: 14) {
            icon.foregroundStyle(.tint).frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(Color.primary).lineLimit(1)
                if let about {
                    Text(about).font(.footnote).foregroundStyle(Color.secondary).lineLimit(1)
                }
            }
            Spacer(minLength: 0)
        }
    }
}

extension SettingsLine where Icon == Image {
    /// A line with a symbol of the system for its icon.
    init(symbol: String, title: String, about: String? = nil, onClick: (() -> Void)? = nil) {
        self.init(icon: { Image(systemName: symbol) }, title: title, about: about, onClick: onClick)
    }
}

/// One of a few to choose from, in a section of a `Form`: the chosen one
/// has the check mark.
struct SettingsChoice: View {
    let title: String
    let selected: Bool
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack {
                Text(title).foregroundStyle(Color.primary)
                Spacer(minLength: 8)
                if selected {
                    Image(systemName: "checkmark").fontWeight(.semibold)
                }
            }
            .contentShape(Rectangle())
        }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// Someone or something to tick, in a section of a `Form`.
struct SettingsTick: View {
    let title: String
    let ticked: Bool
    let onClick: () -> Void

    var body: some View {
        Button(action: onClick) {
            HStack(spacing: 12) {
                Image(systemName: ticked ? "checkmark.circle.fill" : "circle")
                    .foregroundStyle(ticked ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary))
                Text(title).foregroundStyle(Color.primary)
                Spacer(minLength: 0)
            }
            .padding(.leading, 16)
            .contentShape(Rectangle())
        }
        .accessibilityAddTraits(ticked ? .isSelected : [])
    }
}
