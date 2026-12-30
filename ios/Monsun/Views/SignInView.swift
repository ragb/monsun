// Choosing a Music Assistant server and signing in to it: with a user name and password, or on
// a web page such as Home Assistant's, in the system's sign-in sheet.

import AuthenticationServices
import SwiftUI

struct SignInView: View {
    @Environment(AppModel.self) private var model
    var expired: Bool

    @State private var address = AppModel.shared.prefs.serverURL ?? ""
    @State private var found: [FoundServer] = []
    @State private var looking = false
    @State private var server: ServerInfo?
    @State private var user = ""
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?
    @State private var browser = BrowserSignIn()
    @State private var browserTask: Task<Void, Never>?

    var body: some View {
        NavigationStack {
            Form {
                if expired {
                    Section {
                        Label("The sign-in has expired. Sign in again.", systemImage: "exclamationmark.triangle")
                    }
                }
                if let server {
                    signInSections(server)
                } else {
                    serverSections
                }
                if let error {
                    Section {
                        Text(error).foregroundStyle(.red)
                    }
                }
            }
            .navigationTitle(server?.name ?? String(localized: "Welcome to Monsun"))
            .toolbar {
                if server != nil {
                    ToolbarItem(placement: .topBarLeading) {
                        Button("Other server") {
                            browserTask?.cancel()
                            server = nil
                            error = nil
                        }
                    }
                }
            }
            .disabled(busy)
            .task { await look() }
        }
    }

    @ViewBuilder
    private var serverSections: some View {
        Section {
            TextField("Address, such as 192.168.1.5:8095", text: $address)
                .textContentType(.URL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.continue)
                .onSubmit { Task { await choose(address) } }
            Button("Continue") { Task { await choose(address) } }
                .disabled(address.trimmingCharacters(in: .whitespaces).isEmpty)
        } header: {
            Text("Music Assistant server")
        } footer: {
            Text("Monsun plays music from Music Assistant, on its players and on this device.")
        }
        Section("On this network") {
            if found.isEmpty {
                if looking {
                    HStack {
                        ProgressView()
                        Text("Looking for servers…")
                    }
                } else {
                    Button("Look again") { Task { await look() } }
                }
            }
            ForEach(found) { server in
                Button {
                    address = server.url
                    Task { await choose(server.url) }
                } label: {
                    LabeledContent(server.name, value: server.url)
                }
            }
        }
    }

    @ViewBuilder
    private func signInSections(_ server: ServerInfo) -> some View {
        if server.password {
            Section("Music Assistant user") {
                TextField("User name", text: $user)
                    .textContentType(.username)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                SecureField("Password", text: $password)
                    .textContentType(.password)
                    .submitLabel(.go)
                    .onSubmit { Task { await signInPassword(server) } }
                Button("Sign In") { Task { await signInPassword(server) } }
                    .disabled(user.isEmpty || password.isEmpty)
            }
        }
        if !server.browserProviders.isEmpty {
            Section {
                ForEach(server.browserProviders, id: \.self) { provider in
                    Button(signInLabel(provider)) { signInInBrowser(server, provider) }
                }
            } footer: {
                Text("Signs in on a web page, then comes back here.")
            }
        }
        if busy {
            Section {
                HStack {
                    ProgressView()
                    Text("Signing in…")
                }
            }
        }
    }

    private func signInLabel(_ provider: String) -> String {
        switch provider {
        case "homeassistant": String(localized: "Sign In with Home Assistant")
        default: String(localized: "Sign In with \(provider)")
        }
    }

    private func look() async {
        looking = true
        found = await Task.detached { findServers(seconds: 3) }.value
        looking = false
    }

    private func choose(_ address: String) async {
        error = nil
        busy = true
        defer { busy = false }
        do {
            server = try await serverInfoAt(address: address)
        } catch {
            self.error = error.message
        }
    }

    private func signInPassword(_ server: ServerInfo) async {
        error = nil
        busy = true
        defer { busy = false }
        do {
            let signedIn = try await signInWithPassword(address: server.url, user: user, password: password)
            model.signedIn(signedIn)
        } catch {
            self.error = error.message
        }
    }

    private func signInInBrowser(_ server: ServerInfo, _ provider: String) {
        error = nil
        busy = true
        browserTask = Task {
            defer { busy = false }
            do {
                let signedIn = try await signInWithBrowser(address: server.url, provider: provider, opener: browser)
                browser.finish()
                model.signedIn(signedIn)
            } catch {
                browser.finish()
                if !Task.isCancelled { self.error = error.message }
            }
        }
        browser.onCancel = { [browserTask] in
            browserTask?.cancel()
            busy = false
        }
    }
}

/// Shows the provider's sign-in page in the system's sign-in sheet. The page ends on an address
/// that monsun-core listens on inside the app, which takes the sign-in from it; the sheet is
/// closed then.
@MainActor
final class BrowserSignIn: NSObject, PageOpener, ASWebAuthenticationPresentationContextProviding, @unchecked Sendable {
    private var session: ASWebAuthenticationSession?
    var onCancel: (@MainActor () -> Void)?

    nonisolated func openPage(url: String) {
        Task { @MainActor in self.show(url) }
    }

    private func show(_ address: String) {
        guard let url = URL(string: address) else { return }
        // The scheme is never called back: the sign-in comes back through the listener.
        let session = ASWebAuthenticationSession(url: url, callback: .customScheme("monsun")) { [weak self] _, error in
            if let error = error as? ASWebAuthenticationSessionError, error.code == .canceledLogin {
                Task { @MainActor in self?.onCancel?() }
            }
        }
        session.presentationContextProvider = self
        session.prefersEphemeralWebBrowserSession = false
        self.session = session
        session.start()
    }

    func finish() {
        session?.cancel()
        session = nil
    }

    nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        MainActor.assumeIsolated {
            UIApplication.shared.connectedScenes
                .compactMap { $0 as? UIWindowScene }
                .flatMap(\.windows)
                .first { $0.isKeyWindow } ?? ASPresentationAnchor()
        }
    }
}
