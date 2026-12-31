// Searching Music Assistant and its providers, as the user types: what it finds, by kind.

import SwiftUI

struct SearchView: View {
    @Environment(AppModel.self) private var model
    @State private var text = ""
    @State private var shelves: [Shelf] = []
    @State private var searching = false
    @State private var failed: String?

    /// How many of each kind show before "See All".
    private static let shown = 5

    var body: some View {
        NavigationStack {
            List {
                if searching, !shelves.isEmpty {
                    HStack {
                        ProgressView()
                        Text("Searching…")
                    }
                }
                ForEach(Array(shelves.enumerated()), id: \.offset) { _, shelf in
                    Section {
                        ForEach(Array(shelf.items.prefix(Self.shown).enumerated()), id: \.offset) { index, item in
                            ItemRow(item: item) {
                                if item.kind == .track {
                                    model.play(shelf.items, from: index)
                                } else {
                                    model.play(item)
                                }
                            }
                        }
                        if shelf.items.count > Self.shown || shelf.all != nil {
                            NavigationLink(value: Listing(title: shelf.title, source: shelf.all ?? .given(items: shelf.items))) {
                                Text("See All")
                                    .foregroundStyle(.tint)
                            }
                            .accessibilityLabel(String(localized: "See All \(shelf.title)"))
                        }
                    } header: {
                        Text(shelf.title)
                            .font(.title3.bold())
                            .foregroundStyle(.primary)
                            .textCase(nil)
                    }
                }
            }
            .listStyle(.plain)
            .overlay {
                if text.isEmpty {
                    ContentUnavailableView(
                        "Search Music Assistant",
                        systemImage: "magnifyingglass",
                        description: Text("Artists, albums, tracks, playlists, radio and podcasts.")
                    )
                } else if let failed {
                    ContentUnavailableView("Cannot search", systemImage: "exclamationmark.triangle", description: Text(failed))
                } else if searching, shelves.isEmpty {
                    ProgressView("Searching…")
                } else if !searching, shelves.isEmpty {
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
            shelves = []
            searching = false
            return
        }
        // Shown from the first key, through the wait for the typing to stop.
        searching = true
        failed = nil
        try? await Task.sleep(for: .milliseconds(400))
        guard !Task.isCancelled else { return }
        defer { if !Task.isCancelled { searching = false } }
        do {
            let page = try await session.list(source: .search(text: wanted, kind: nil), offset: 0, limit: 50)
            guard !Task.isCancelled else { return }
            shelves = page.shelves
            failed = nil
            let count = shelves.reduce(0) { $0 + $1.items.count }
            AccessibilityNotification.Announcement(String(localized: "\(count) results")).post()
        } catch {
            if !Task.isCancelled { failed = error.message }
        }
    }
}
