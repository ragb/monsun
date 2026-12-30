// The library: its kinds of things, favorites and recent music, and the lists inside them.

import SwiftUI

struct LibraryView: View {
    @Environment(AppModel.self) private var model
    @Binding var settingsShown: Bool
    /// The lists that have something in them, once the server has said; until then, all.
    @State private var filled: Set<ListSource>?

    private static let recent: [Listing] = [
        Listing(title: String(localized: "Recently Played"), source: .recentlyPlayed),
        Listing(title: String(localized: "Continue Listening"), source: .inProgress),
    ]
    private static let kinds: [MediaKind] = [.playlist, .artist, .album, .track, .radio, .podcast, .audiobook]
    private static let favoriteKinds: [MediaKind] = [.playlist, .artist, .album, .track, .radio]
    private static let library = kinds.map { Listing(title: $0.plural, source: .library(kind: $0, favorites: false)) }
    private static let favorites = favoriteKinds.map { Listing(title: $0.favorites, source: .library(kind: $0, favorites: true)) }

    var body: some View {
        NavigationStack {
            List {
                section(nil, Self.recent)
                section("Library", Self.library)
                section("Favorites", Self.favorites)
            }
            .navigationTitle("Library")
            .withListings()
            .toolbar { SettingsButton(shown: $settingsShown) }
            .task(id: model.phase == .connected) { if model.phase == .connected { await findFilled() } }
            .refreshable { await findFilled() }
        }
    }

    @ViewBuilder
    private func section(_ title: LocalizedStringKey?, _ listings: [Listing]) -> some View {
        let shown = listings.filter { filled?.contains($0.source) ?? true }
        if !shown.isEmpty {
            Section {
                ForEach(shown, id: \.self) { listing in
                    NavigationLink(value: listing) {
                        Label(listing.title, systemImage: symbol(listing.source))
                    }
                }
            } header: {
                if let title { Text(title) }
            }
        }
    }

    private func symbol(_ source: ListSource) -> String {
        switch source {
        case .recentlyPlayed: "clock"
        case .inProgress: "playpause"
        case .library(let kind, _): kind.symbol
        default: "music.note.list"
        }
    }

    /// Asks for the first item of every list, all at once, and keeps those that have one.
    private func findFilled() async {
        guard let session = model.session else { return }
        let sources = (Self.recent + Self.library + Self.favorites).map(\.source)
        var found = Set<ListSource>()
        var failed = false
        await withTaskGroup(of: (ListSource, Bool?).self) { group in
            for source in sources {
                group.addTask {
                    let page = try? await session.list(source: source, offset: 0, limit: 1)
                    return (source, page.map { !$0.items.isEmpty })
                }
            }
            for await (source, hasItems) in group {
                switch hasItems {
                case true?: found.insert(source)
                case false?: break
                case nil: failed = true
                }
            }
        }
        // If the server couldn't say, show everything rather than hide lists by mistake.
        filled = failed ? nil : found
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
            if loading, !items.isEmpty {
                HStack {
                    ProgressView()
                    Text("Loading…")
                }
            }
        }
        .overlay {
            if loading, items.isEmpty {
                ProgressView("Loading…")
            } else if !loading, items.isEmpty {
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
