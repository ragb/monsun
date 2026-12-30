// The library: its kinds of things, favorites and recent music, and the lists inside them.

import SwiftUI

struct LibraryView: View {
    @Binding var settingsShown: Bool

    private static let kinds: [MediaKind] = [.playlist, .artist, .album, .track, .radio, .podcast, .audiobook]
    private static let favoriteKinds: [MediaKind] = [.playlist, .artist, .album, .track, .radio]

    var body: some View {
        NavigationStack {
            List {
                Section {
                    NavigationLink(value: Listing(title: String(localized: "Recently Played"), source: .recentlyPlayed)) {
                        Label("Recently Played", systemImage: "clock")
                    }
                    NavigationLink(value: Listing(title: String(localized: "Continue Listening"), source: .inProgress)) {
                        Label("Continue Listening", systemImage: "playpause")
                    }
                }
                Section("Library") {
                    ForEach(Self.kinds, id: \.self) { kind in
                        NavigationLink(value: Listing(title: kind.plural, source: .library(kind: kind, favorites: false))) {
                            Label(kind.plural, systemImage: kind.symbol)
                        }
                    }
                }
                Section("Favorites") {
                    ForEach(Self.favoriteKinds, id: \.self) { kind in
                        NavigationLink(value: Listing(title: kind.favorites, source: .library(kind: kind, favorites: true))) {
                            Label(kind.plural, systemImage: kind.symbol)
                        }
                    }
                }
            }
            .navigationTitle("Library")
            .withListings()
            .toolbar { SettingsButton(shown: $settingsShown) }
        }
    }
}

/// A list to open: where its things come from, and what it's called.
struct Listing: Hashable {
    var title: String
    var source: ListSource
}

extension View {
    /// Opens listings and the things in them, in any navigation stack.
    func withListings() -> some View {
        navigationDestination(for: Listing.self) { listing in
            ItemListView(listing: listing)
        }
        .navigationDestination(for: MediaItem.self) { item in
            ItemListView(listing: Listing(title: item.name, source: .inside(item: item)))
        }
    }
}

struct ItemListView: View {
    @Environment(AppModel.self) private var model
    let listing: Listing

    @State private var items: [MediaItem] = []
    @State private var next: UInt32? = 0
    @State private var loading = false
    @State private var failed: String?

    private static let pageSize: UInt32 = 100

    /// The album or playlist, whose tracks play on through the rest of it.
    private var container: MediaItem? {
        if case .inside(let item) = listing.source, item.kind == .album || item.kind == .playlist {
            return item
        }
        return nil
    }

    private var artist: MediaItem? {
        if case .inside(let item) = listing.source, item.kind == .artist { return item }
        return nil
    }

    var body: some View {
        List {
            if let container {
                Section {
                    HStack {
                        Button("Play", systemImage: "play.fill") { model.play(container, .replace) }
                        Spacer()
                        Button("Shuffle", systemImage: "shuffle") {
                            model.play(items.shuffled(), from: 0)
                        }
                        .disabled(items.isEmpty)
                    }
                    .buttonStyle(.bordered)
                }
                .listRowBackground(Color.clear)
            }
            if let artist {
                NavigationLink(value: Listing(title: String(localized: "All Tracks"), source: .artistTracks(item: artist))) {
                    Label("All Tracks", systemImage: "music.note.list")
                }
            }
            ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                ItemRow(item: item) {
                    if container != nil, item.kind == .track {
                        model.play(items, from: index)
                    } else {
                        model.play(item)
                    }
                }
                .onAppear {
                    if index == items.count - 1 { Task { await loadMore() } }
                }
            }
            if loading {
                HStack {
                    ProgressView()
                    Text("Loading…")
                }
            }
        }
        .overlay {
            if !loading, items.isEmpty {
                if let failed {
                    ContentUnavailableView("Cannot read the list", systemImage: "exclamationmark.triangle", description: Text(failed))
                } else if next == nil {
                    ContentUnavailableView("Nothing here", systemImage: "music.note")
                }
            }
        }
        .navigationTitle(listing.title)
        .task { if items.isEmpty { await loadMore() } }
        .refreshable {
            items = []
            next = 0
            await loadMore()
        }
    }

    private func loadMore() async {
        guard let offset = next, !loading, let session = model.session else { return }
        loading = true
        defer { loading = false }
        do {
            let page = try await session.list(source: listing.source, offset: offset, limit: Self.pageSize)
            items += page.items
            next = page.next
            failed = nil
        } catch {
            failed = error.message
            next = nil
        }
    }
}

/// Something in a list: it opens, if it has things inside, or plays. Its menu has the rest.
struct ItemRow: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem
    var play: () -> Void

    var body: some View {
        Group {
            if item.opens {
                NavigationLink(value: item) { label }
            } else {
                Button(action: play) { label }
                    .tint(.primary)
                    .disabled(!item.playable)
            }
        }
        .contextMenu { menu }
        .swipeActions(edge: .leading) {
            if item.playable {
                Button("Play Next", systemImage: "text.line.first.and.arrowtriangle.forward") { model.play(item, .next) }
                    .tint(.orange)
            }
        }
        .swipeActions(edge: .trailing) {
            if item.playable {
                Button("Add to Queue", systemImage: "text.line.last.and.arrowtriangle.forward") { model.play(item, .add) }
                    .tint(.indigo)
            }
        }
        .accessibilityActions {
            if item.playable {
                if item.opens {
                    Button("Play") { model.play(item, .replace) }
                }
                Button("Play Next") { model.play(item, .next) }
                Button("Add to Queue") { model.play(item, .add) }
                if item.canStartRadio {
                    Button("Start Radio") { model.play(item, .replace, radio: true) }
                }
            }
            Button(item.favorite ? "Remove from Favorites" : "Add to Favorites") {
                model.setFavorite(item, !item.favorite)
            }
        }
    }

    private var label: some View {
        HStack {
            Image(systemName: item.kind.symbol)
                .foregroundStyle(.secondary)
                .frame(width: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading) {
                Text(item.title)
                if !item.subtitle.isEmpty {
                    Text(item.subtitle).font(.subheadline).foregroundStyle(.secondary)
                }
            }
            Spacer()
            if item.favorite {
                Image(systemName: "heart.fill")
                    .foregroundStyle(.pink)
                    .imageScale(.small)
                    .accessibilityLabel("Favorite")
            }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var menu: some View {
        if item.playable {
            Button("Play", systemImage: "play") { model.play(item, .replace) }
            Button("Play Next", systemImage: "text.line.first.and.arrowtriangle.forward") { model.play(item, .next) }
            Button("Add to Queue", systemImage: "text.line.last.and.arrowtriangle.forward") { model.play(item, .add) }
            if item.canStartRadio {
                Button("Start Radio", systemImage: "dot.radiowaves.left.and.right") { model.play(item, .replace, radio: true) }
            }
        }
        Button(
            item.favorite ? "Remove from Favorites" : "Add to Favorites",
            systemImage: item.favorite ? "heart.slash" : "heart"
        ) { model.setFavorite(item, !item.favorite) }
    }
}
