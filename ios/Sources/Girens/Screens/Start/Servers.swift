import SwiftUI

extension Account {
    /// What a server is called in a list: its address, or the account.
    var shownName: String {
        guard kind != .plex, var address = serverUrl else { return name }
        if let scheme = address.range(of: "://") {
            address = String(address[scheme.upperBound...])
        }
        while address.hasSuffix("/") {
            address.removeLast()
        }
        return address.isEmpty ? name : address
    }

    /// What kind of server it is, in words.
    fileprivate var kindName: String {
        switch kind {
        case .plex: return L("kind_plex")
        case .server: return L("kind_server")
        case .ister: return L("kind_ister")
        case .jellyfin: return L("kind_jellyfin")
        }
    }
}

/// The servers that are signed in on this device: whether each answers,
/// and where one is opened, added or removed.
struct ServersScreen: View {
    @EnvironmentObject private var model: AppModel

    @State private var removing: Account?
    /// Whether anything is kept on this device: that plays without a server.
    @State private var copies = false

    /// What `copies` is asked again for.
    private struct Asked: Hashable {
        var accounts: [Account]
        var version: Int
    }

    private var addText: String {
        var text = L("add_server")
        while text.hasSuffix("…") || text.hasSuffix(".") {
            text.removeLast()
        }
        return text
    }

    var body: some View {
        // The one in use first and apart, so that it is plain which that is.
        let used = model.accounts.first(where: \.active)
        let others = model.accounts.filter { !$0.active }
        List {
            if copies {
                SwiftUI.Section {
                    Button {
                        model.toOffline()
                    } label: {
                        Label(L("available_offline"), systemImage: "arrow.down.circle")
                            .foregroundStyle(Color.primary)
                    }
                }
            }
            if let used {
                SwiftUI.Section {
                    line(used, connected: model.connectedName)
                } header: {
                    Text(L("in_use")).textCase(nil)
                }
            }
            if !others.isEmpty {
                SwiftUI.Section {
                    ForEach(others, id: \.id) { account in
                        line(account, connected: nil)
                    }
                } header: {
                    if used != nil {
                        Text(L("other_servers")).textCase(nil)
                    }
                }
            }
            SwiftUI.Section {
                Button {
                    model.addServer()
                } label: {
                    Label(addText, systemImage: "plus")
                }
            } footer: {
                if model.accounts.isEmpty {
                    Text(L("no_servers_yet"))
                }
            }
        }
        .navigationTitle(L("servers"))
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    model.addServer()
                } label: {
                    Label(addText, systemImage: "plus")
                }
            }
        }
        .task(id: Asked(accounts: model.accounts, version: model.downloadsVersion)) {
            let items = (try? await bridge.offlineItems()) ?? []
            copies = !items.isEmpty || !bridge.keptBooks().isEmpty
        }
        .alert(
            L("remove_server_title", removing?.shownName ?? ""),
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            presenting: removing
        ) { account in
            Button(L("remove"), role: .destructive) { model.removeAccount(account) }
            Button(L("cancel"), role: .cancel) {}
        } message: { _ in
            Text(L("remove_server_text"))
        }
    }

    private func line(_ account: Account, connected: String?) -> some View {
        ServerLine(
            account: account,
            reachable: model.reachable[account.id],
            connected: connected,
            onOpen: { model.openAccount(account) },
            onRemove: { removing = account }
        )
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            Button(L("remove"), role: .destructive) { removing = account }
        }
    }
}

/// A server of the overview: what it is called, what kind it is and whether
/// it answers. The one in use has `connected`, the name of what it is
/// connected to, and stands out by its colour and a check mark.
private struct ServerLine: View {
    let account: Account
    let reachable: Bool?
    let connected: String?
    let onOpen: () -> Void
    let onRemove: () -> Void

    private var title: String {
        if let connected, !connected.trimmingCharacters(in: .whitespaces).isEmpty {
            return connected
        }
        return account.shownName
    }

    private var about: String {
        var parts = [account.kindName]
        let shown = account.shownName
        if shown != title {
            parts.append(shown)
        }
        let name = account.name
        if !name.trimmingCharacters(in: .whitespaces).isEmpty, name != title, name != shown {
            parts.append(name)
        }
        return parts.joined(separator: " · ")
    }

    var body: some View {
        let used = account.active
        HStack(spacing: 12) {
            Button(action: onOpen) {
                HStack(spacing: 14) {
                    Image(systemName: account.kind == .plex ? "person.fill" : "server.rack")
                        .foregroundStyle(used ? Color.white : Color.secondary)
                        .frame(width: 40, height: 40)
                        .background(used ? girensYellow : Color(.tertiarySystemFill), in: Circle())
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(title)
                            .font(.headline)
                            .fontWeight(used ? .bold : .regular)
                            .lineLimit(1)
                        Text(about).font(.footnote).foregroundStyle(.secondary).lineLimit(1)
                        if let reachable {
                            HStack(spacing: 6) {
                                Circle()
                                    .fill(reachable ? Color.green : Color.red)
                                    .frame(width: 8, height: 8)
                                Text(L(reachable ? "reachable" : "unreachable"))
                                    .font(.footnote)
                                    .foregroundStyle(reachable ? Color.secondary : Color.red)
                            }
                            .padding(.top, 2)
                        }
                    }
                    Spacer(minLength: 0)
                    if used {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundStyle(.tint)
                            .accessibilityLabel(L("in_use"))
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Menu {
                Button(action: onOpen) {
                    Label(L("open_server"), systemImage: "arrow.forward.circle")
                }
                Button(role: .destructive, action: onRemove) {
                    Label(L("remove"), systemImage: "trash")
                }
            } label: {
                Image(systemName: "ellipsis.circle")
                    .frame(width: 32, height: 40)
                    .contentShape(Rectangle())
                    .accessibilityLabel(L("more"))
            }
            .buttonStyle(.borderless)
        }
        .padding(.vertical, 4)
    }
}
