import SwiftUI

/// Adding a server, a step at a time: first what kind it is, then the ways
/// that kind has to sign in.
struct SignInScreen: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        Form {
            switch model.signInStep {
            case .choose: ChooseKind()
            case .plex: PlexSignIn()
            case .ister: IsterSignIn()
            case .jellyfin: JellyfinSignIn()
            #if os(macOS)
            case .local: LocalServerSetUp()
            #endif
            }
            if model.busy {
                ProgressView()
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
            }
            #if os(macOS)
            // What takes a while says so: the first start of a server takes a minute.
            if let working = model.working {
                Text(working)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
            }
            #endif
        }
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
    }

    private var title: String {
        switch model.signInStep {
        case .choose: return L("add_server_title")
        case .plex: return "Plex"
        case .ister: return "Ister"
        case .jellyfin: return "Jellyfin"
        #if os(macOS)
        case .local: return L("local_new_title")
        #endif
        }
    }
}

/// The kinds of server there are to connect to.
private struct ChooseKind: View {
    @EnvironmentObject private var model: AppModel

    var body: some View {
        SwiftUI.Section {
            KindLine(name: "Plex", about: L("kind_plex_about")) { model.signInStep = .plex }
            KindLine(name: "Ister", about: L("kind_ister_about")) { model.signInStep = .ister }
            KindLine(name: "Jellyfin", about: L("kind_jellyfin_about")) { model.signInStep = .jellyfin }
        } header: {
            Text(L("choose_kind")).textCase(nil)
        }
        // Not while the server of this computer starts: that leads on by itself.
        .disabled(model.busy)
        #if os(macOS)
        // Only an app that came with a server can start one.
        if model.hasLocalServer {
            SwiftUI.Section {
                NoServerLine { model.startLocalServer() }
                    .disabled(model.busy)
            }
        }
        #endif
    }
}

#if os(macOS)
/// For who has no server: starting the one that came with the app, on this
/// computer.
private struct NoServerLine: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: "server.rack")
                    .font(.title3)
                    .foregroundStyle(.tint)
                    .frame(width: 44, height: 44)
                    .background(girensYellow.opacity(0.15), in: Circle())
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(L("local_none")).font(.headline).foregroundStyle(Color.primary)
                    Text(L("local_none_about")).font(.subheadline).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                Text(L("local_set_up")).font(.subheadline.weight(.semibold)).foregroundStyle(.tint)
            }
            .padding(.vertical, 6)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
#endif

/// One of the kinds of server to choose between: its name behind its first
/// letter, and what it takes.
private struct KindLine: View {
    let name: String
    let about: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Text(String(name.prefix(1)))
                    .font(.title2.weight(.semibold))
                    .foregroundStyle(.tint)
                    .frame(width: 44, height: 44)
                    .background(girensYellow.opacity(0.15), in: Circle())
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(name).font(.headline).foregroundStyle(Color.primary)
                    Text(about).font(.subheadline).foregroundStyle(.secondary)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.forward")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
            }
            .padding(.vertical, 6)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// The title of a way to sign in, with what it is for under it.
private struct WayLabel: View {
    let title: String
    let about: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.headline).foregroundStyle(Color.primary)
            Text(about).font(.footnote).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The ways to sign in to Plex: through the browser, and the ones used
/// less, folded until they are asked for.
private struct PlexSignIn: View {
    @EnvironmentObject private var model: AppModel

    private enum Field {
        case name, password, code, url, token
    }

    @FocusState private var focus: Field?

    @State private var withPassword = false
    @State private var name = ""
    @State private var password = ""
    @State private var code = ""

    @State private var withToken = false
    @State private var url = ""
    @State private var token = ""

    private var passwordFilled: Bool {
        !name.trimmingCharacters(in: .whitespaces).isEmpty && !password.isEmpty
    }

    private var tokenFilled: Bool {
        !url.trimmingCharacters(in: .whitespaces).isEmpty
            && !token.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func submitPassword() {
        if passwordFilled && !model.busy {
            focus = nil
            model.signInPlexPassword(name: name, password: password, code: code)
        }
    }

    private func submitToken() {
        if tokenFilled && !model.busy {
            focus = nil
            model.connectPlexServer(url: url, token: token)
        }
    }

    var body: some View {
        SwiftUI.Section {
            WayLabel(title: L("sign_in_plex_browser"), about: L("sign_in_plex_browser_about"))
            MainButton(onClick: { model.signInPlex() }, enabled: !model.busy) {
                Text(L("sign_in_title"))
            }
        }
        SwiftUI.Section {
            DisclosureGroup(isExpanded: $withPassword) {
                TextField(L("username"), text: $name)
                    .textContentType(.username)
                    .keyboardType(.emailAddress)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.next)
                    .focused($focus, equals: .name)
                    .onSubmit { focus = .password }
                SecureField(L("password"), text: $password)
                    .textContentType(.password)
                    .submitLabel(.next)
                    .focused($focus, equals: .password)
                    .onSubmit { focus = .code }
                VStack(alignment: .leading, spacing: 4) {
                    TextField(L("verification_code"), text: $code)
                        .textContentType(.oneTimeCode)
                        .keyboardType(.numbersAndPunctuation)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .submitLabel(.go)
                        .focused($focus, equals: .code)
                        .onSubmit(submitPassword)
                    Text(L("verification_code_about")).font(.caption).foregroundStyle(.secondary)
                }
                Button(L("sign_in_title"), action: submitPassword)
                    .frame(maxWidth: .infinity)
                    .disabled(!passwordFilled || model.busy)
            } label: {
                WayLabel(title: L("sign_in_password_title"), about: L("sign_in_password_about"))
            }
        } header: {
            Text(L("sign_in_other_ways")).textCase(nil)
        }
        SwiftUI.Section {
            DisclosureGroup(isExpanded: $withToken) {
                VStack(alignment: .leading, spacing: 4) {
                    TextField(L("plex_server_url"), text: $url)
                        .textContentType(.URL)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .submitLabel(.next)
                        .focused($focus, equals: .url)
                        .onSubmit { focus = .token }
                    Text(L("plex_server_url_about")).font(.caption).foregroundStyle(.secondary)
                }
                SecureField(L("token"), text: $token)
                    .submitLabel(.go)
                    .focused($focus, equals: .token)
                    .onSubmit(submitToken)
                Button(L("connect"), action: submitToken)
                    .frame(maxWidth: .infinity)
                    .disabled(!tokenFilled || model.busy)
            } label: {
                WayLabel(title: L("sign_in_token_title"), about: L("sign_in_token_about"))
            }
        }
    }
}

/// Signing in to an Ister server: its address, and what answers there.
private struct IsterSignIn: View {
    @EnvironmentObject private var model: AppModel

    @State private var address = ""
    /// What answers at the address, looked up a moment after the typing stops.
    @State private var looking = false
    @State private var found: String?
    @State private var missing = false

    private var filled: Bool {
        !address.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func submit() {
        if filled && !model.busy {
            model.signInIster(address)
        }
    }

    private var about: String {
        if looking { return L("ister_looking") }
        if let found { return L("ister_found", found) }
        if missing { return L("ister_not_found") }
        if !filled { return L("ister_address_about") }
        return L("ister_opens_browser")
    }

    var body: some View {
        SwiftUI.Section {
            TextField(L("sign_in_ister_address"), text: $address)
                .textContentType(.URL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.go)
                .onSubmit(submit)
                .task(id: address) { await look() }
        } footer: {
            Text(about).foregroundStyle(missing ? Color.red : Color.secondary)
        }
        SwiftUI.Section {
            MainButton(onClick: submit, enabled: filled && !model.busy) {
                Text(L("sign_in_ister"))
            }
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        }
    }

    private func look() async {
        looking = false
        found = nil
        missing = false
        guard filled else { return }
        try? await Task.sleep(nanoseconds: 600_000_000)
        if Task.isCancelled { return }
        looking = true
        let name = await model.findIster(address)
        if Task.isCancelled { return }
        looking = false
        found = name
        missing = name == nil
    }
}

/// Signing in to a Jellyfin server: its address, a name and a password, or
/// a code that is approved on a device that is signed in already.
private struct JellyfinSignIn: View {
    @EnvironmentObject private var model: AppModel

    @State private var address = ""
    @State private var name = ""
    @State private var password = ""
    /// What answers at the address, looked up a moment after the typing stops.
    @State private var looking = false
    @State private var found: JellyfinFound?
    @State private var missing = false
    @FocusState private var focus: Field?

    private enum Field {
        case address, name, password
    }

    private var hasAddress: Bool {
        !address.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private var filled: Bool {
        hasAddress && !name.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func submit() {
        if filled && !model.busy {
            model.signInJellyfin(address: address, name: name, password: password)
        }
    }

    private var about: String {
        if looking { return L("ister_looking") }
        if let found { return L("jellyfin_found", found.name) }
        if missing { return L("jellyfin_not_found") }
        return L("jellyfin_address_about")
    }

    var body: some View {
        content
            .onAppear {
                if let again = model.jellyfinAgain, address.isEmpty {
                    address = again.0
                    name = again.1
                }
            }
    }

    @ViewBuilder private var content: some View {
        if let code = model.jellyfinCode {
            // A code that waits to be approved takes the place of the form.
            SwiftUI.Section {
                VStack(spacing: 14) {
                    Text(L("jellyfin_code_waiting")).font(.headline)
                    Text(L("jellyfin_code_how"))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                    Text(code.map(String.init).joined(separator: " "))
                        .font(.system(.largeTitle, design: .monospaced).weight(.bold))
                        .textSelection(.enabled)
                    ProgressView()
                    Button(L("cancel"), role: .cancel) { model.cancelJellyfinCode() }
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }
        } else {
            form
        }
    }

    @ViewBuilder private var form: some View {
        if let again = model.jellyfinAgain {
            SwiftUI.Section {
                Text(L("session_ended", again.0)).foregroundStyle(Color.red)
            }
        }
        SwiftUI.Section {
            TextField(L("sign_in_ister_address"), text: $address)
                .textContentType(.URL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.next)
                .focused($focus, equals: .address)
                .onSubmit { focus = .name }
                .task(id: address) { await look() }
        } footer: {
            Text(about).foregroundStyle(missing ? Color.red : Color.secondary)
        }
        SwiftUI.Section {
            TextField(L("jellyfin_username"), text: $name)
                .textContentType(.username)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.next)
                .focused($focus, equals: .name)
                .onSubmit { focus = .password }
            SecureField(L("password"), text: $password)
                .textContentType(.password)
                .submitLabel(.go)
                .focused($focus, equals: .password)
                .onSubmit(submit)
        }
        SwiftUI.Section {
            MainButton(onClick: submit, enabled: filled && !model.busy) {
                Text(L("sign_in_jellyfin"))
            }
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        }
        // Only where the server takes a code.
        if found?.quickConnect == true {
            SwiftUI.Section {
                Button(L("jellyfin_code")) { model.signInJellyfinCode(address) }
                    .frame(maxWidth: .infinity)
                    .disabled(model.busy)
            } footer: {
                Text(L("jellyfin_code_about"))
            }
        }
    }

    private func look() async {
        looking = false
        found = nil
        missing = false
        guard hasAddress else { return }
        try? await Task.sleep(nanoseconds: 600_000_000)
        if Task.isCancelled { return }
        looking = true
        let server = await model.findJellyfin(address)
        if Task.isCancelled { return }
        looking = false
        found = server
        missing = server == nil
    }
}

/// What shows while the user signs in in the browser.
struct WaitingScreen: View {
    @EnvironmentObject private var model: AppModel
    let login: BrowserLogin
    let plex: Bool

    var body: some View {
        VStack(spacing: 16) {
            ProgressView().controlSize(.large)
            Text(L(plex ? "sign_in_plex_waiting" : "sign_in_ister_waiting"))
                .multilineTextAlignment(.center)
            Button(L("open_browser_again")) { model.browse(login.url) }
                .buttonStyle(.bordered)
            Button(L("cancel"), role: .cancel) { model.cancelSignIn() }
        }
        .padding(24)
        .frame(maxWidth: 420)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .navigationTitle(plex ? "Plex" : "Ister")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// The servers of the account that was signed in to, to choose one.
struct ChooseServerScreen: View {
    @EnvironmentObject private var model: AppModel
    let servers: [ServerChoice]

    var body: some View {
        List {
            SwiftUI.Section {
                ForEach(servers, id: \.id) { server in
                    Button {
                        model.connect(server.id)
                    } label: {
                        Label(server.name, systemImage: "server.rack").foregroundStyle(Color.primary)
                    }
                    .disabled(model.busy)
                }
            }
            if model.busy {
                ProgressView()
                    .frame(maxWidth: .infinity)
                    .listRowBackground(Color.clear)
            }
            SwiftUI.Section {
                Button(L("to_servers")) { model.toOverview() }
                    .frame(maxWidth: .infinity)
            }
        }
        .navigationTitle(L("choose_server"))
    }
}
