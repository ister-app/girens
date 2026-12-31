import SwiftUI

/// What somebody may do in an album, by the name the server knows it by.
private let albumRoles: [(id: String, name: String)] = [
    ("VIEWER", "mng_role_viewer"),
    ("CONTRIBUTOR", "mng_role_contributor"),
    ("MANAGER", "mng_role_manager"),
]

/// Who is in an album of photos and what each may do there, for who the
/// album belongs to and its managers.
struct AlbumMembersSheet: View {
    @EnvironmentObject private var model: AppModel
    @Environment(\.dismiss) private var dismiss
    let album: PhotoAlbum

    @State private var version = 0
    @State private var known: AlbumMembers?
    /// What went wrong; shown in the form, as the sheet is over what else
    /// would tell it.
    @State private var failed: String?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            Form {
                if let known {
                    members(known)
                } else if failed == nil {
                    SwiftUI.Section { SkeletonTexts(count: 3).listRowInsets(EdgeInsets()) }
                }
                if let failed {
                    SwiftUI.Section { Text(failed).foregroundStyle(.red) }
                }
            }
            .formStyle(.grouped)
            .navigationTitle(L("mng_members"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("close")) { dismiss() }
                }
            }
        }
        .task(id: version) {
            do {
                known = try await bridge.photoAlbumMembers(album: album.id)
            } catch is CancellationError {
            } catch {
                failed = said(error)
            }
            busy = false
        }
    }

    @ViewBuilder
    private func members(_ known: AlbumMembers) -> some View {
        SwiftUI.Section {
            if known.members.isEmpty {
                Text(L("mng_no_members")).foregroundStyle(.secondary)
            }
            ForEach(known.members, id: \.id) { member in
                Picker(member.name, selection: Binding(
                    get: { member.role ?? "" },
                    set: { set(member, role: $0.isEmpty ? nil : $0) }
                )) {
                    ForEach(albumRoles, id: \.id) { role in
                        Text(L(role.name)).tag(role.id)
                    }
                    // What the server calls it, when the app has no name for it.
                    if let role = member.role, !albumRoles.contains(where: { $0.id == role }) {
                        Text(role).tag(role)
                    }
                    Text(L("mng_member_remove")).tag("")
                }
                .disabled(busy)
            }
        } header: {
            Text(album.name)
        } footer: {
            Text(L("mng_members_about"))
        }
        if !known.others.isEmpty {
            SwiftUI.Section(L("mng_member_add")) {
                ForEach(known.others, id: \.id) { other in
                    Menu {
                        ForEach(albumRoles, id: \.id) { role in
                            Button(L(role.name)) { set(other, role: role.id) }
                        }
                    } label: {
                        Label(other.name, systemImage: "plus.circle")
                    }
                    .disabled(busy)
                }
            }
        }
    }

    private func set(_ member: AlbumMember, role: String?) {
        if busy {
            return
        }
        busy = true
        failed = nil
        Task {
            do {
                try await bridge.setPhotoAlbumMember(album: album.id, user: member.id, role: role)
            } catch {
                failed = said(error)
            }
            version += 1
        }
    }
}
