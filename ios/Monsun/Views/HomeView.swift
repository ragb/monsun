// The start screen: what to go on listening to, then what the server recommends, as shelves.

import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model
    @Binding var settingsShown: Bool

    @State private var shelves: [Shelf] = []
    @State private var loading = false
    @State private var failed: String?

    var body: some View {
        NavigationStack {
            ShelvesView(shelves: shelves)
                .overlay {
                    if shelves.isEmpty {
                        if loading {
                            ProgressView("Loading…")
                        } else if let failed {
                            ContentUnavailableView("Cannot read the list", systemImage: "exclamationmark.triangle", description: Text(failed))
                        } else if model.phase == .connected {
                            ContentUnavailableView(
                                "Nothing here",
                                systemImage: "music.note.house",
                                description: Text("What you play, and what Music Assistant recommends, shows here.")
                            )
                        }
                    }
                }
                .navigationTitle("Home")
                .withListings()
                .toolbar { SettingsButton(shown: $settingsShown) }
                .task(id: model.phase == .connected) {
                    if model.phase == .connected { await load() }
                }
                .refreshable { await load() }
        }
    }

    private func load() async {
        guard let session = model.session else { return }
        loading = true
        defer { loading = false }
        do {
            shelves = try await session.home()
            failed = nil
        } catch {
            failed = error.message
        }
    }
}
