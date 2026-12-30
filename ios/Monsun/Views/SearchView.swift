// Searching Music Assistant: artists, albums, tracks, playlists and more, as the user types.

import SwiftUI

struct SearchView: View {
    @Environment(AppModel.self) private var model
    @State private var text = ""
    @State private var results: [MediaItem] = []
    @State private var searching = false
    @State private var failed: String?

    private static let order: [MediaKind] = [.artist, .album, .track, .playlist, .radio, .podcast, .audiobook, .genre]

    var body: some View {
        NavigationStack {
            List {
                ForEach(Self.order, id: \.self) { kind in
                    let found = results.filter { $0.kind == kind }
                    if !found.isEmpty {
                        Section(kind.plural) {
                            ForEach(found) { item in
                                ItemRow(item: item) { model.play(item) }
                            }
                        }
                    }
                }
            }
            .overlay {
                if text.isEmpty {
                    ContentUnavailableView(
                        "Search Music Assistant",
                        systemImage: "magnifyingglass",
                        description: Text("Artists, albums, tracks, playlists, radio and podcasts.")
                    )
                } else if let failed {
                    ContentUnavailableView("Cannot search", systemImage: "exclamationmark.triangle", description: Text(failed))
                } else if !searching, results.isEmpty {
                    ContentUnavailableView.search(text: text)
                }
            }
            .navigationTitle("Search")
            .searchable(text: $text, prompt: "Artists, albums, tracks…")
            .withListings()
            .task(id: text) { await search() }
        }
    }

    private func search() async {
        let wanted = text.trimmingCharacters(in: .whitespaces)
        guard !wanted.isEmpty, let session = model.session else {
            results = []
            return
        }
        // Waits for the typing to stop.
        try? await Task.sleep(for: .milliseconds(400))
        guard !Task.isCancelled else { return }
        searching = true
        defer { searching = false }
        do {
            let page = try await session.list(source: .search(text: wanted, kind: nil), offset: 0, limit: 50)
            guard !Task.isCancelled else { return }
            results = page.items
            failed = nil
            AccessibilityNotification.Announcement(String(localized: "\(results.count) results")).post()
        } catch {
            if !Task.isCancelled { failed = error.message }
        }
    }
}
