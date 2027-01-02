import SwiftUI

/// A line of two texts, with something behind it.
private struct AdminLine<End: View>: View {
    let title: String
    let about: String?
    let end: End

    init(_ title: String, _ about: String?, @ViewBuilder end: () -> End) {
        self.title = title
        self.about = about
        self.end = end()
    }

    var body: some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).lineLimit(2)
                if let about, !about.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(about).font(.footnote).foregroundStyle(.secondary).lineLimit(3)
                }
            }
            Spacer(minLength: 8)
            end
        }
    }
}

extension AdminLine where End == EmptyView {
    init(_ title: String, _ about: String?) {
        self.init(title, about) { EmptyView() }
    }
}

/// The server and its libraries: who sees each, and having the server look at them again.
struct ServerAdminScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var version = 0
    @State private var details: ServerDetails?
    @State private var libraries: [AdminLibrary]?
    #if os(macOS)
    /// The computers that were added to convert video for the server.
    @State private var computers: [ClusterComputer] = []
    #endif

    var body: some View {
        Group {
            if let details, let libraries {
                form(details, libraries)
            } else {
                ScrollView { SkeletonTexts(count: 5) }
            }
        }
        .navigationTitle(SettingsPart.server.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            if let asked = try? await bridge.serverDetails() {
                details = asked
            }
        }
        .task(id: version) {
            if let asked = try? await bridge.adminLibraries() {
                libraries = asked
            }
            #if os(macOS)
            // A server that has no such thing shows none.
            if let asked = try? await bridge.clusterComputers() {
                computers = asked
            }
            #endif
        }
    }

    private func form(_ details: ServerDetails, _ libraries: [AdminLibrary]) -> some View {
        Form {
            SwiftUI.Section(L("server")) {
                AdminLine(details.name, details.url)
                ForEach(details.nodes, id: \.id) { node in
                    AdminLine(node.name, L("version", node.version) + " • " + node.url)
                }
            }
            SwiftUI.Section {
                ForEach(libraries, id: \.id) { library in
                    HStack {
                        Toggle(isOn: Binding(
                            get: { library.forAll },
                            set: { on in
                                model.act {
                                    try await bridge.setLibraryForAll(library: library.id, forAll: on)
                                    version += 1
                                }
                            }
                        )) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(library.title).lineLimit(2)
                                Text(L(library.forAll ? "library_for_all" : "library_restricted"))
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        Menu {
                            work(library)
                        } label: {
                            Image(systemName: "ellipsis.circle").frame(width: 44, height: 44).contentShape(Rectangle())
                        }
                        .accessibilityLabel(L("more"))
                    }
                    .contextMenu { work(library) }
                }
            } header: {
                Text(L("libraries"))
            } footer: {
                Text(L("library_for_all_hint"))
            }
            SwiftUI.Section(L("maintenance")) {
                Button(L("scan_all")) { start { try await bridge.scanLibraries(library: nil) } }
                Button(L("fetch_missing")) { start { try await bridge.fetchMissingMetadata(library: nil) } }
                Button(L("rebuild_search")) { start { try await bridge.rebuildSearchIndex() } }
                Button(L("mng_refresh_podcasts")) { start { try await bridge.refreshPodcasts() } }
            }
            #if os(macOS)
            ComputersSection(computers: computers) { version += 1 }
            #endif
        }
    }

    /// What the server can do with one library.
    @ViewBuilder
    private func work(_ library: AdminLibrary) -> some View {
        Button {
            start { try await bridge.scanLibraries(library: library.id) }
        } label: {
            Label(L("scan_library"), systemImage: "arrow.clockwise")
        }
        Button {
            start { try await bridge.fetchMissingMetadata(library: library.id) }
        } label: {
            Label(L("fetch_missing"), systemImage: "photo.on.rectangle")
        }
    }

    /// Has the server do something and says that it began.
    private func start(_ work: @escaping () async throws -> Void) {
        model.act {
            try await work()
            model.say(L("admin_started"))
        }
    }
}

#if os(macOS)
/// The computers that were added to convert video for the server, each with
/// what who runs the server can do with it. Nothing when there are none.
private struct ComputersSection: View {
    @EnvironmentObject private var model: AppModel
    let computers: [ClusterComputer]
    /// Called after one was let in or removed, to show the list as it is then.
    let changed: () -> Void

    var body: some View {
        if !computers.isEmpty {
            SwiftUI.Section {
                ForEach(computers, id: \.id) { computer in
                    AdminLine(computer.name, about(computer)) {
                        // One that somebody else added waits until it is let in.
                        if !computer.approved {
                            Button(L("helper_let_in")) {
                                change("helper_let_in_failed") {
                                    try await bridge.approveClusterComputer(id: computer.id)
                                }
                            }
                            .buttonStyle(.borderedProminent)
                        }
                        Button {
                            change("helper_remove_computer_failed") {
                                try await bridge.removeClusterComputer(id: computer.id)
                            }
                        } label: {
                            Image(systemName: "trash")
                        }
                        .accessibilityLabel(L("helper_remove_computer"))
                        .help(L("helper_remove_computer"))
                    }
                }
            } header: {
                Text(L("helper_computers"))
            } footer: {
                Text(L("helper_computers_about"))
            }
        }
    }

    /// Where it stands, who added it and what it runs on.
    private func about(_ computer: ClusterComputer) -> String {
        let state = !computer.approved ? L("helper_waiting_in")
            : computer.connected ? L("helper_connected")
            : L("helper_not_connected")
        return [state, computer.addedByName, computer.platform].compactMap { $0 }.joined(separator: " · ")
    }

    private func change(_ failed: String, _ work: @escaping () async throws -> Void) {
        Task {
            do {
                try await work()
                changed()
            } catch {
                NSLog("girens: %@", String(describing: error))
                model.say(L(failed))
            }
        }
    }
}
#endif

/// Who uses the server, and which of the libraries not everybody sees each is let into.
struct UsersAdminScreen: View {
    @EnvironmentObject private var model: AppModel
    @State private var version = 0
    @State private var users: [AdminUser]?
    @State private var libraries: [AdminLibrary]?
    @State private var opened: String?

    var body: some View {
        Group {
            if let users, let libraries {
                form(users, libraries.filter { !$0.forAll })
            } else {
                ScrollView { SkeletonTexts(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.users.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            if let asked = try? await bridge.adminLibraries() {
                libraries = asked
            }
        }
        .task(id: version) {
            if let asked = try? await bridge.adminUsers() {
                users = asked
            }
        }
    }

    private func form(_ users: [AdminUser], _ restricted: [AdminLibrary]) -> some View {
        Form {
            SwiftUI.Section {
                ForEach(users, id: \.id) { user in
                    let about = [user.email, user.admin ? L("admin") : nil]
                        .compactMap { $0 }
                        .joined(separator: " • ")
                    let line = AdminLine(user.name ?? user.email ?? user.id, about)
                    if user.admin || restricted.isEmpty {
                        line
                    } else {
                        DisclosureGroup(isExpanded: Binding(
                            get: { opened == user.id },
                            set: { opened = $0 ? user.id : nil }
                        )) {
                            ForEach(restricted, id: \.id) { library in
                                Toggle(library.title, isOn: Binding(
                                    get: { user.libraries.contains(library.id) },
                                    set: { on in
                                        model.act {
                                            try await bridge.setUserLibraryAccess(
                                                user: user.id, library: library.id, granted: on
                                            )
                                            version += 1
                                        }
                                    }
                                ))
                                .font(.subheadline)
                            }
                        } label: {
                            line
                        }
                    }
                }
            } footer: {
                Text(L(restricted.isEmpty ? "users_all_see_all" : "users_hint"))
            }
        }
    }
}

/// What the server is busy with, as it tells of every change.
struct ActivityAdminScreen: View {
    @State private var activity: ServerActivity?

    var body: some View {
        Group {
            if let known = activity {
                form(known)
            } else {
                ScrollView { SkeletonTexts(count: 4) }
            }
        }
        .navigationTitle(SettingsPart.activity.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            while !Task.isCancelled {
                // What was there stays until the server tells again.
                if let told = try? await bridge.watchServerActivity() {
                    activity = told
                } else {
                    // The server stopped telling, or could not be reached.
                    try? await Task.sleep(nanoseconds: 3_000_000_000)
                }
            }
        }
        .onDisappear {
            Task { try? await bridge.unwatchServerActivity() }
        }
    }

    private func form(_ known: ServerActivity) -> some View {
        Form {
            ForEach(known.nodes, id: \.node) { node in
                SwiftUI.Section(node.node) {
                    AdminLine(
                        L("work_done", Int(node.done ?? 0)),
                        (node.failed ?? 0) > 0 ? L("work_failed", Int(node.failed ?? 0)) : nil
                    )
                    if let about = node.about {
                        // The build, FFmpeg and database connections of the node.
                        HStack {
                            Text(about.text).font(.footnote).foregroundStyle(about.tone.color ?? .secondary)
                            Spacer(minLength: 8)
                            if let symbol = about.tone.symbol, let color = about.tone.color {
                                Image(systemName: symbol).foregroundStyle(color)
                            }
                        }
                    }
                    ForEach(Array(node.workingOn.enumerated()), id: \.offset) { _, work in
                        AdminLine(
                            work.subject ?? work.context ?? work.kind,
                            [work.subject != nil ? work.context : nil, work.step ?? work.kind]
                                .compactMap { $0 }
                                .joined(separator: " • ")
                        )
                    }
                    if node.workingOn.isEmpty {
                        AdminLine(L("work_idle"), nil)
                    }
                }
            }
            if !known.transcodes.isEmpty {
                SwiftUI.Section(L("transcodes")) {
                    ForEach(Array(known.transcodes.enumerated()), id: \.offset) { _, transcode in
                        AdminLine(
                            transcode.title ?? transcode.quality,
                            [transcode.quality, transcode.progress, transcode.node]
                                .compactMap { $0 }
                                .joined(separator: " • ")
                        )
                    }
                }
            }
            if !known.queues.isEmpty {
                SwiftUI.Section(L("queues_waiting")) {
                    ForEach(Array(known.queues.enumerated()), id: \.offset) { _, queue in
                        LabeledContent(queue.name) {
                            Text(String(queue.waiting)).monospacedDigit()
                        }
                    }
                }
            }
            if !known.failures.isEmpty {
                SwiftUI.Section(L("recent_failures")) {
                    ForEach(Array(known.failures.prefix(30).enumerated()), id: \.offset) { _, failure in
                        AdminLine(
                            failure.kind ?? failure.node,
                            [failure.message, String(failure.at.prefix(19)).replacingOccurrences(of: "T", with: " ")]
                                .compactMap { $0 }
                                .joined(separator: "\n")
                        )
                    }
                }
            }
            // How full the converters are and how the last conversions ended.
            ReportSections(sections: known.more)
        }
    }
}
