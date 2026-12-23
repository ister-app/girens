import SwiftUI

/// What the user sets, and what there is to know about the server.
struct SettingsScreen: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    /// Only a server that keeps settings with the account has these pages.
    @State private var account: AccountSettings?
    /// Who runs the server gets the pages to do so.
    @State private var admin = false
    /// Whether that server tells what went wrong on it.
    @State private var diagnostics = false
    @State private var signsOut = false

    private var version: String? {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
    }

    var body: some View {
        Form {
            SettingsGroup {
                line("play", .playback)
                line("moon.zzz", .sleep)
                if account != nil {
                    line("captions.bubble", .language)
                    line("person.2", .sharing)
                }
                if server.canDownload {
                    line("arrow.down.circle", .downloads, about: model.downloading ? L("downloading") : nil)
                }
                #if os(iOS)
                if model.photoConfig?.canUpload == true {
                    line(
                        "arrow.clockwise.icloud", .photoBackup,
                        about: PhotoBackup.isFor(model.account?.id) ? L("on") : nil
                    )
                }
                #endif
                if server.canRemote {
                    line("play.tv", .nowPlaying)
                }
                if model.account?.kind == .ister {
                    line("laptopcomputer.and.iphone", .devices)
                }
                line("info.circle", .about)
            }
            if admin {
                SettingsGroup {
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
            }
            SwiftUI.Section {
                SettingsLine(symbol: "server.rack", title: server.name ?? L("server"), about: server.host)
                if let account = model.account {
                    SettingsLine(symbol: "person.crop.circle", title: account.name)
                }
                SettingsLine(symbol: "square.stack.3d.up", title: L("servers")) { model.toOverview() }
                Button(role: .destructive) {
                    signsOut = true
                } label: {
                    Label(L("sign_out"), systemImage: "rectangle.portrait.and.arrow.right")
                }
            } footer: {
                if let version {
                    Text(L("version", version)).frame(maxWidth: .infinity).padding(.top, 8)
                }
            }
        }
        .navigationTitle(L("settings"))
        .confirmationDialog(L("sign_out"), isPresented: $signsOut, titleVisibility: .visible) {
            Button(L("sign_out"), role: .destructive) { model.signOut() }
            Button(L("cancel"), role: .cancel) {}
        }
        .task(id: server.id) {
            // What the server said last time shows until it answers again.
            account = Answers.get("settings/account")
            admin = Answers.get("settings/admin") ?? false
            if let asked = try? await bridge.accountSettings() {
                account = asked
                Answers.put("settings/account", asked)
            }
            diagnostics = Answers.get("settings/diagnostics") ?? false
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
        }
    }

    /// The line that leads to a page of the settings.
    private func line(_ symbol: String, _ part: SettingsPart, about: String? = nil) -> some View {
        SettingsLine(symbol: symbol, title: part.title, about: about) {
            model.open(.settings(part: part))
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
        }
    }
}

/// The sizes the server can convert video to, as the desktop offers them.
private let resolutions = [
    ("1080p", "1920x1080"),
    ("720p", "1280x720"),
    ("480p", "854x480"),
    ("240p", "427x240"),
]

/// How the video and sound of the server are played.
struct PlaybackSettings: View {
    @EnvironmentObject private var model: AppModel
    let server: ServerInfo

    @State private var direct: String?
    @State private var resolution: String?
    @State private var clips: String?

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
            }
            if server.canChooseResolution && direct != "true" {
                SwiftUI.Section(L("resolution")) {
                    ForEach(resolutions, id: \.1) { name, value in
                        SettingsChoice(title: name, selected: resolution == value) {
                            resolution = value
                            set("transcode-media-to-resolution", value)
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
