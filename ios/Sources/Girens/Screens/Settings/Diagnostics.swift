import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Puts a text where the user can paste it from.
private func copyText(_ text: String) {
    #if os(iOS)
    UIPasteboard.general.string = text
    #else
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    #endif
}

extension ReportTone {
    /// The colour that says how a line is meant; none for a plain one.
    var color: Color? {
        switch self {
        case .plain: return nil
        case .good: return .green
        case .warning: return .orange
        case .bad: return .red
        }
    }

    var symbol: String? {
        switch self {
        case .plain: return nil
        case .good: return "checkmark.circle.fill"
        case .warning: return "exclamationmark.triangle.fill"
        case .bad: return "xmark.octagon.fill"
        }
    }
}

/// What the server tells about something, as the core put it into words:
/// lines under a heading, each a name with what is known under it. The
/// lines without a heading come first and say what to make of the rest.
/// For inside a `Form`; `filter` leaves only the lines that hold it.
struct ReportSections: View {
    let sections: [ReportSection]
    var filter = ""

    private var shown: [ReportSection] {
        let wanted = filter.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if wanted.isEmpty {
            return sections
        }
        return sections.compactMap { section in
            let lines = section.lines.filter { ($0.title + " " + $0.text).lowercased().contains(wanted) }
            return lines.isEmpty ? nil : ReportSection(title: section.title, lines: lines)
        }
    }

    var body: some View {
        ForEach(Array(shown.enumerated()), id: \.offset) { _, section in
            SwiftUI.Section {
                ForEach(Array(section.lines.enumerated()), id: \.offset) { _, line in
                    row(line, opening: section.title.isEmpty)
                }
            } header: {
                if !section.title.isEmpty {
                    Text(section.title)
                }
            }
        }
    }

    private func row(_ line: ReportLine, opening: Bool) -> some View {
        HStack(alignment: .center, spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                if opening {
                    // A sentence, with what to do about it under it.
                    Text(line.title).fontWeight(.semibold)
                    if !line.text.isEmpty {
                        Text(line.text).font(.footnote).foregroundStyle(.secondary)
                    }
                } else {
                    Text(line.title).font(.footnote).foregroundStyle(.secondary)
                    if !line.text.isEmpty {
                        Text(line.text).textSelection(.enabled)
                    }
                }
            }
            Spacer(minLength: 8)
            if let symbol = line.tone.symbol, let color = line.tone.color {
                Image(systemName: symbol).foregroundStyle(color)
            }
        }
    }
}

/// What a page shows until the server answered, and when it did not.
private struct Waiting: View {
    let failed: String?

    var body: some View {
        if let failed {
            ContentUnavailableView(
                L("diag_no_answer"), systemImage: "exclamationmark.triangle", description: Text(failed)
            )
        } else {
            ScrollView { SkeletonTexts(count: 5) }
        }
    }
}

/// Finding out what went wrong on the server: the pages there are.
struct DiagnosticsScreen: View {
    @EnvironmentObject private var model: AppModel
    /// How much work the server gave up on; not known until it answered.
    @State private var failedCount: UInt32?

    var body: some View {
        Form {
            SettingsGroup {
                line(
                    "exclamationmark.arrow.circlepath", .failedWork,
                    about: failedCount.map { $0 == 0 ? L("diag_nothing_failed") : LP("mng_failed_count", Int($0)) }
                )
                line("wrench.and.screwdriver", .upkeep)
                line("externaldrive.badge.questionmark", .directoryCheck)
            }
            SettingsGroup {
                line("puzzlepiece", .incomplete)
                line("doc.text.magnifyingglass", .fileOnServer(item: nil))
            }
            SettingsGroup {
                line("slider.horizontal.3", .nodeSettings)
            }
        }
        .navigationTitle(SettingsPart.diagnostics.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            // Again when the user comes back from the page of the work.
            failedCount = try? await bridge.failedWorkCount()
        }
    }

    private func line(_ symbol: String, _ part: SettingsPart, about: String? = nil) -> some View {
        SettingsLine(symbol: symbol, title: part.title, about: about) {
            model.open(.settings(part: part))
        }
    }
}

/// The work the server gave up on, to try again or to throw away.
struct FailedWorkScreen: View {
    /// What is asked before it is done.
    private enum Ask: Identifiable {
        case throwOne(FailedWork), tryAll, throwAll

        var id: String {
            switch self {
            case .throwOne(let work): return work.id
            case .tryAll: return "try-all"
            case .throwAll: return "throw-all"
            }
        }
    }

    @EnvironmentObject private var model: AppModel
    @State private var version = 0
    @State private var work: [FailedWork]?
    @State private var failed: String?
    @State private var opened: String?
    @State private var ask: Ask?

    var body: some View {
        Group {
            if let work {
                form(work)
            } else {
                Waiting(failed: failed)
            }
        }
        .navigationTitle(SettingsPart.failedWork.title)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: version) {
            do {
                work = try await bridge.failedWork()
                failed = nil
            } catch {
                failed = said(error)
            }
        }
        .confirmationDialog(
            question, isPresented: Binding(get: { ask != nil }, set: { if !$0 { ask = nil } }),
            titleVisibility: .visible, presenting: ask
        ) { ask in
            switch ask {
            case .throwOne(let one):
                Button(L("diag_throw_away_do"), role: .destructive) { settle(discard: true, ids: [one.id], kind: nil) }
            case .tryAll:
                Button(L("diag_try_again")) { settle(discard: false, ids: nil, kind: nil) }
            case .throwAll:
                Button(L("diag_throw_away_do"), role: .destructive) { settle(discard: true, ids: nil, kind: nil) }
            }
            Button(L("cancel"), role: .cancel) {}
        } message: { ask in
            switch ask {
            case .throwOne: Text(L("diag_throw_one_about"))
            case .tryAll: Text(L("diag_try_all_about"))
            case .throwAll: Text(L("diag_throw_all_about"))
            }
        }
    }

    private var question: String {
        switch ask {
        case .throwOne: return L("diag_throw_one_ask")
        case .tryAll: return L("diag_try_all_ask")
        case .throwAll: return L("diag_throw_all_ask")
        case nil: return ""
        }
    }

    private func form(_ work: [FailedWork]) -> some View {
        Form {
            SwiftUI.Section {
                if work.isEmpty {
                    Text(L("diag_nothing_failed")).foregroundStyle(.secondary)
                }
                ForEach(work, id: \.id) { one in
                    DisclosureGroup(isExpanded: Binding(
                        get: { opened == one.id },
                        set: { opened = $0 ? one.id : nil }
                    )) {
                        more(one)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(one.kind ?? L("diag_unknown_work")).lineLimit(2)
                            let about = [one.message, one.ago].compactMap { $0 }.joined(separator: " • ")
                            if !about.isEmpty {
                                Text(about).font(.footnote).foregroundStyle(.secondary).lineLimit(3)
                            }
                        }
                    }
                }
            } footer: {
                Text(L("diag_failed_about"))
            }
            if !work.isEmpty {
                SwiftUI.Section {
                    Button(L("diag_try_all")) { ask = .tryAll }
                    Button(L("diag_throw_all"), role: .destructive) { ask = .throwAll }
                }
            }
        }
    }

    /// What there is to know about one piece of work, and what to do with it.
    @ViewBuilder
    private func more(_ one: FailedWork) -> some View {
        if let queue = one.queue {
            LabeledContent(L("diag_failed_in")) { Text(queue).textSelection(.enabled) }
        }
        if let payload = one.payload {
            long(L("diag_about_what"), payload)
        }
        if let trace = one.trace {
            long(L("diag_where_failed"), trace)
        }
        Button(L("diag_try_again")) { settle(discard: false, ids: [one.id], kind: nil) }
        if let kind = one.kind {
            Button(L("diag_try_kind", kind)) { settle(discard: false, ids: nil, kind: kind) }
        }
        Button(L("diag_throw_away"), role: .destructive) { ask = .throwOne(one) }
    }

    /// A long text of the server, to read and to copy.
    private func long(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(title).font(.footnote).foregroundStyle(.secondary)
                Spacer()
                Button {
                    copyText(text)
                } label: {
                    Image(systemName: "doc.on.doc")
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(L("diag_copy"))
            }
            Text(text)
                .font(.caption.monospaced())
                .lineLimit(12)
                .textSelection(.enabled)
        }
    }

    private func settle(discard: Bool, ids: [String]?, kind: String?) {
        model.act {
            if discard {
                let count = try await bridge.discardFailedWork(ids: ids, kind: kind)
                model.say(LP("diag_thrown_away", Int(count)))
            } else {
                let count = try await bridge.retryFailedWork(ids: ids, kind: kind)
                model.say(LP("diag_tried_again", Int(count)))
            }
            version += 1
        }
    }
}

/// What is incomplete in the libraries, by what to look for.
struct IncompleteScreen: View {
    @EnvironmentObject private var model: AppModel
    private let checks = bridge.libraryChecks()
    @State private var check = ""
    @State private var library = ""
    @State private var libraries: [AdminLibrary] = []
    @State private var findings: Findings?
    @State private var failed: String?

    private var chosen: String { check.isEmpty ? (checks.first?.id ?? "") : check }

    var body: some View {
        Form {
            SwiftUI.Section {
                Picker(L("diag_check"), selection: Binding(get: { chosen }, set: { check = $0 })) {
                    ForEach(checks, id: \.id) { one in
                        Text(one.title).tag(one.id)
                    }
                }
                Picker(L("library"), selection: $library) {
                    Text(L("diag_all_libraries")).tag("")
                    // Photos belong to who made them: the server does not look there.
                    ForEach(libraries.filter { $0.kind != "PHOTO" }, id: \.id) { one in
                        Text(one.title).tag(one.id)
                    }
                }
            } footer: {
                Text(checks.first { $0.id == chosen }?.description ?? "")
            }
            if let findings {
                found(findings)
            } else if let failed {
                SwiftUI.Section { Text(failed).foregroundStyle(.secondary) }
            } else {
                SwiftUI.Section { SkeletonTexts(count: 5).listRowInsets(EdgeInsets()) }
            }
        }
        .navigationTitle(SettingsPart.incomplete.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            libraries = (try? await bridge.adminLibraries()) ?? []
        }
        .task(id: chosen + "|" + library) {
            findings = nil
            failed = nil
            do {
                findings = try await bridge.libraryFindings(checkId: chosen, library: library.isEmpty ? nil : library)
            } catch is CancellationError {
            } catch {
                failed = said(error)
            }
        }
    }

    @ViewBuilder
    private func found(_ findings: Findings) -> some View {
        let total = Int(findings.total)
        SwiftUI.Section(
            total > findings.items.count
                ? L("diag_found_first", total, findings.items.count) : LP("diag_found", total)
        ) {
            ForEach(findings.items, id: \.id) { item in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title ?? item.id).lineLimit(2)
                        Text([item.kind, item.detail].compactMap { $0 }.joined(separator: " • "))
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }
                    Spacer(minLength: 8)
                    if item.redo != nil {
                        Button {
                            redo([item])
                        } label: {
                            Image(systemName: "arrow.clockwise")
                        }
                        .buttonStyle(.borderless)
                        .accessibilityLabel(L("diag_redo_one"))
                    }
                }
            }
        }
        // Two folders for one title are not solved by trying again.
        if chosen != "DuplicateTmdbIds" && findings.items.contains(where: { $0.redo != nil }) {
            SwiftUI.Section {
                Button(L("diag_redo_all")) { redo(findings.items) }
            }
        }
    }

    /// Has the server try again for these, each kind with what is done for it.
    private func redo(_ items: [Finding]) {
        var byRedo: [(String, [String])] = []
        for item in items {
            guard let what = item.redo else { continue }
            if let at = byRedo.firstIndex(where: { $0.0 == what }) {
                byRedo[at].1.append(item.id)
            } else {
                byRedo.append((what, [item.id]))
            }
        }
        model.act {
            var started = 0
            for (what, ids) in byRedo {
                started += Int(try await bridge.redoFor(redo: what, ids: ids).started)
            }
            model.say(LP("diag_started_again", started))
        }
    }
}

/// A page that is one report of the server.
private struct ReportScreen: View {
    let title: String
    /// What to say when the server has nothing to report.
    var nothing: String?
    let ask: () async throws -> [ReportSection]
    @State private var sections: [ReportSection]?
    @State private var failed: String?

    var body: some View {
        Group {
            if let sections {
                Form {
                    if sections.isEmpty, let nothing {
                        Text(nothing).foregroundStyle(.secondary)
                    }
                    ReportSections(sections: sections)
                }
            } else {
                Waiting(failed: failed)
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            do {
                sections = try await ask()
            } catch {
                failed = said(error)
            }
        }
    }
}

/// What the upkeep jobs found last, and when the jobs for all nodes ran.
struct UpkeepScreen: View {
    var body: some View {
        ReportScreen(title: SettingsPart.upkeep.title, nothing: L("diag_no_upkeep")) {
            try await bridge.maintenanceReport()
        }
    }
}

/// How the conversion of one file stands.
struct ConversionScreen: View {
    let file: String

    var body: some View {
        ReportScreen(title: L("diag_conversion_title")) {
            try await bridge.transcodeReport(file: file)
        }
    }
}

/// Why a file is or is not in a library: the file of `item`, or else the
/// one at a path that is typed.
struct FileOnServerScreen: View {
    let item: String?
    @EnvironmentObject private var model: AppModel
    @State private var path = ""
    @State private var files: [ServerFile] = []
    @State private var report: PathReport?
    @State private var busy = false
    @State private var failed: String?

    var body: some View {
        Form {
            if item == nil {
                SwiftUI.Section {
                    TextField(L("diag_path"), text: $path)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .onSubmit { lookAtPath() }
                    Button(L("diag_look")) { lookAtPath() }
                        .disabled(path.trimmingCharacters(in: .whitespaces).isEmpty)
                } footer: {
                    Text(L("diag_file_about"))
                }
            }
            if files.count > 1 {
                SwiftUI.Section(L("diag_files")) {
                    ForEach(files, id: \.id) { file in
                        Button(file.path) { look { try await bridge.fileReport(file: file.id) } }
                    }
                }
            }
            if busy {
                SwiftUI.Section { SkeletonTexts(count: 5).listRowInsets(EdgeInsets()) }
            } else if let failed {
                SwiftUI.Section { Text(failed).foregroundStyle(.secondary) }
            } else if let report {
                ReportSections(sections: report.sections)
                actions(report)
            }
        }
        .navigationTitle(item == nil ? SettingsPart.fileOnServer(item: nil).title : L("diag_file_title"))
        .navigationBarTitleDisplayMode(.inline)
        .task(id: item) {
            guard let item else { return }
            busy = true
            do {
                files = try await bridge.serverFiles(item: item)
                busy = false
                if files.isEmpty {
                    failed = L("diag_no_file")
                } else if files.count == 1 {
                    let only = files[0].id
                    look { try await bridge.fileReport(file: only) }
                }
            } catch {
                busy = false
                failed = said(error)
            }
        }
    }

    @ViewBuilder
    private func actions(_ report: PathReport) -> some View {
        if report.file != nil || report.directory != nil {
            SwiftUI.Section {
                if let file = report.file {
                    SettingsLine(symbol: "film.stack", title: L("diag_conversion")) {
                        model.open(.settings(part: .conversion(file: file)))
                    }
                    Button(L("diag_look_again")) {
                        model.act {
                            let done = try await bridge.lookAtFileAgain(file: file)
                            model.say(LP("diag_started_again", Int(done.started)))
                        }
                    }
                }
                if let directory = report.directory {
                    Button(L("diag_check_directory")) {
                        model.act {
                            let started = try await bridge.checkMissingFiles(node: report.node, directory: directory)
                            model.say(L(started ? "diag_checking" : "diag_checking_already"))
                        }
                    }
                }
            }
        }
    }

    private func lookAtPath() {
        let typed = path.trimmingCharacters(in: .whitespaces)
        if !typed.isEmpty {
            look { try await bridge.pathReport(path: typed) }
        }
    }

    private func look(_ ask: @escaping () async throws -> PathReport) {
        busy = true
        failed = nil
        Task {
            do {
                report = try await ask()
            } catch {
                report = nil
                failed = said(error)
            }
            busy = false
        }
    }
}

/// The settings a node really runs with, and where each comes from.
struct NodeSettingsScreen: View {
    @State private var nodes: [ServerNode] = []
    /// The address of the node that is asked; none for the one the app talks to.
    @State private var node = ""
    @State private var wanted = ""
    @State private var sections: [ReportSection]?
    @State private var failed: String?

    var body: some View {
        Form {
            SwiftUI.Section {
                if nodes.count > 1 {
                    Picker(L("diag_node"), selection: $node) {
                        ForEach(nodes, id: \.id) { one in
                            Text(one.name).tag(one.url)
                        }
                    }
                }
                TextField(L("diag_search_settings"), text: $wanted)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            } footer: {
                Text(L("diag_settings_about"))
            }
            if let sections {
                ReportSections(sections: sections, filter: wanted)
            } else if let failed {
                SwiftUI.Section { Text(failed).foregroundStyle(.secondary) }
            } else {
                SwiftUI.Section { SkeletonTexts(count: 5).listRowInsets(EdgeInsets()) }
            }
        }
        .navigationTitle(SettingsPart.nodeSettings.title)
        .navigationBarTitleDisplayMode(.inline)
        .task {
            nodes = (try? await bridge.serverDetails())?.nodes ?? []
        }
        .task(id: node) {
            sections = nil
            failed = nil
            do {
                sections = try await bridge.nodeConfig(node: node.isEmpty ? nil : node)
            } catch is CancellationError {
            } catch {
                failed = said(error)
            }
        }
    }
}
