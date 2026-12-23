import SwiftUI

/// Where the project lives.
private let project = "https://github.com/ister-app/girens"

/// How long ago a moment was, in words.
private func ago(_ seconds: Int64) -> String {
    let formatter = RelativeDateTimeFormatter()
    formatter.unitsStyle = .full
    let then = Date(timeIntervalSince1970: TimeInterval(seconds))
    return formatter.localizedString(for: min(then, Date()), relativeTo: Date())
}

/// `ANDROID` as `Android`.
private func platformName(_ platform: String) -> String? {
    if platform.trimmingCharacters(in: .whitespaces).isEmpty {
        return nil
    }
    let lower = platform.lowercased()
    // The names Apple writes in a way of their own.
    if let written = ["ios": "iOS", "ipados": "iPadOS", "macos": "macOS", "tvos": "tvOS"][lower] {
        return written
    }
    return lower.prefix(1).uppercased() + lower.dropFirst()
}

/// The devices the user signed in on: which are on now, when the others
/// were last, and a way to give one another name or to forget it.
struct DevicesScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var version = 0
    @State private var devices: [KnownDevice]?
    @State private var renames: KnownDevice?
    @State private var name = ""
    @State private var removes: KnownDevice?

    var body: some View {
        Group {
            if let known = devices {
                if known.isEmpty {
                    Text(L("no_devices"))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    list(known)
                }
            } else {
                ScrollView { SkeletonLines(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.devices.title)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: version) {
            do {
                devices = try await bridge.myDevices()
            } catch {
                devices = devices ?? []
            }
        }
        .alert(
            L("rename"),
            isPresented: Binding(get: { renames != nil }, set: { if !$0 { renames = nil } }),
            presenting: renames
        ) { device in
            TextField(L("device_name"), text: $name)
            Button(L("rename")) {
                let named = name.trimmingCharacters(in: .whitespacesAndNewlines)
                if !named.isEmpty {
                    change { try await bridge.renameDevice(device: device.id, name: named) }
                }
            }
            Button(L("cancel"), role: .cancel) {}
        }
        .alert(
            L("remove_device"),
            isPresented: Binding(get: { removes != nil }, set: { if !$0 { removes = nil } }),
            presenting: removes
        ) { device in
            Button(L("remove"), role: .destructive) {
                change { try await bridge.removeDevice(device: device.id) }
            }
            Button(L("cancel"), role: .cancel) {}
        } message: { device in
            Text(L(device.own ? "remove_this_device_about" : "remove_device_about", device.name))
        }
    }

    private func list(_ known: [KnownDevice]) -> some View {
        List(known, id: \.id) { device in
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(device.name).lineLimit(1)
                    Text(about(device)).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 8)
                Menu {
                    actions(device)
                } label: {
                    Image(systemName: "ellipsis.circle").frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .accessibilityLabel(L("more"))
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                Button(role: .destructive) {
                    removes = device
                } label: {
                    Label(L("remove"), systemImage: "trash")
                }
                Button {
                    rename(device)
                } label: {
                    Label(L("rename"), systemImage: "pencil")
                }
            }
            .contextMenu { actions(device) }
        }
        .refreshable {
            if let asked = try? await bridge.myDevices() {
                devices = asked
            }
        }
    }

    @ViewBuilder
    private func actions(_ device: KnownDevice) -> some View {
        Button {
            rename(device)
        } label: {
            Label(L("rename"), systemImage: "pencil")
        }
        Button(role: .destructive) {
            removes = device
        } label: {
            Label(L("remove"), systemImage: "trash")
        }
    }

    private func rename(_ device: KnownDevice) {
        name = device.name
        renames = device
    }

    /// What the device is, whether it is this one, and when it was on.
    private func about(_ device: KnownDevice) -> String {
        let seen = device.lastSeen.map(ago)
        return [
            platformName(device.platform),
            device.own ? L("this_device") : nil,
            device.online ? L("online") : seen,
        ].compactMap { $0 }.joined(separator: " · ")
    }

    /// Does `work`, then asks the server for the devices again.
    private func change(_ work: @escaping () async throws -> Void) {
        model.act {
            try await work()
            version += 1
        }
    }
}

/// About the app: its version, where the project lives, and the sources
/// the server took its descriptions and pictures from, which ask to be
/// named.
struct AboutScreen: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.openURL) private var openURL
    @State private var sources: [Attribution] = []

    private var version: String? {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String
    }

    var body: some View {
        Form {
            SwiftUI.Section {
                SettingsPlain(title: L("app_name"), about: version.map { L("version", $0) })
                SettingsPlain(title: L("project_website"), about: project) { open(project) }
                SettingsPlain(title: L("report_a_problem"), about: project + "/-/issues") {
                    open(project + "/-/issues")
                }
            }
            if !sources.isEmpty {
                SwiftUI.Section {
                    ForEach(sources, id: \.self) { source in
                        let about = [source.notice, source.license, source.url]
                            .compactMap { $0 }
                            .joined(separator: "\n")
                        if let url = source.url {
                            SettingsPlain(title: source.name, about: about) { open(url) }
                        } else {
                            SettingsPlain(title: source.name, about: about)
                        }
                    }
                } header: {
                    Text(L("sources"))
                } footer: {
                    Text(L("sources_about"))
                }
            }
        }
        .navigationTitle(SettingsPart.about.title)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: model.account?.id) {
            sources = (try? await bridge.attributions()) ?? []
        }
    }

    private func open(_ address: String) {
        if let url = URL(string: address) {
            openURL(url)
        }
    }
}

/// A line of two texts, without an icon; one with `onClick` leads on.
private struct SettingsPlain: View {
    let title: String
    let about: String?
    var onClick: (() -> Void)?

    var body: some View {
        if let onClick {
            Button(action: onClick) {
                HStack {
                    texts
                    Spacer(minLength: 8)
                    Image(systemName: "arrow.up.forward")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.tertiary)
                }
                .contentShape(Rectangle())
            }
        } else {
            texts
        }
    }

    private var texts: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).foregroundStyle(Color.primary)
            if let about, !about.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text(about).font(.footnote).foregroundStyle(Color.secondary).multilineTextAlignment(.leading)
            }
        }
    }
}
