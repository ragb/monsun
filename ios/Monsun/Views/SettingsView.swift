// The server and the sign-in, and this device as a player.

import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    @State private var playerOn = AppModel.shared.prefs.localPlayerEnabled
    @State private var playerName = AppModel.shared.localPlayerName
    @State private var signOutAsked = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Toggle("Play on This Device", isOn: $playerOn)
                    if playerOn {
                        TextField("Player name", text: $playerName)
                            .submitLabel(.done)
                            .onSubmit(apply)
                        LabeledContent("Status", value: status)
                    }
                } header: {
                    Text("This Device as a Player")
                } footer: {
                    Text("Music Assistant can play on this device like on any other player, also with the screen locked.")
                }
                .onChange(of: playerOn) { apply() }

                Section("Music Assistant") {
                    LabeledContent("Server", value: model.serverName)
                    if let url = model.prefs.serverURL {
                        LabeledContent("Address", value: url)
                    }
                    Button("Sign Out", role: .destructive) { signOutAsked = true }
                }

                Section {
                    LabeledContent("Version", value: Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "")
                    Link("Siri and Shortcuts", destination: URL(string: "shortcuts://")!)
                } footer: {
                    Text("Ask Siri things like “Pause Kitchen in Monsun” or “Play music in Monsun”. The Shortcuts app has them all.")
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        apply()
                        dismiss()
                    }
                }
            }
            .confirmationDialog("Sign out of \(model.serverName)?", isPresented: $signOutAsked, titleVisibility: .visible) {
                Button("Sign Out", role: .destructive) {
                    dismiss()
                    model.signOut()
                }
            }
        }
    }

    private var status: String {
        switch model.localStatus {
        case .connecting: String(localized: "Connecting…")
        case .ready: String(localized: "Ready")
        case .playing(let format): String(localized: "Playing \(format)")
        case .noSound(let reason): String(localized: "No sound: \(reason)")
        case .failed(let reason): reason
        case .stopped: String(localized: "Off")
        }
    }

    private func apply() {
        let name = playerName.trimmingCharacters(in: .whitespaces)
        let changed = playerOn != model.prefs.localPlayerEnabled || name != model.localPlayerName
        if changed {
            model.setLocalPlayer(enabled: playerOn, name: name)
        }
    }
}
