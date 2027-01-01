// The library: its kinds of things, favorites, the providers' own folders, and what was played
// last; and the screens for the lists inside them.

import SwiftUI

struct LibraryView: View {
    @Environment(AppModel.self) private var model
    @Binding var settingsShown: Bool
    @State private var recent: [MediaItem] = []

    private static let kinds: [MediaKind] = [.playlist, .artist, .album, .track, .radio, .podcast, .audiobook, .genre]

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(Self.kinds, id: \.self) { kind in
                        link(kind.plural, kind.symbol, .library(kind: kind, favorites: false))
                    }
                    link(String(localized: "Favorites"), "heart", .favorites)
                    link(String(localized: "Browse Music Providers"), "square.grid.2x2", .browse(path: nil))
                }
                if !recent.isEmpty {
                    Section {
                        LazyVGrid(columns: [GridItem(.flexible(), spacing: 16, alignment: .top), GridItem(.flexible(), alignment: .top)], spacing: 20) {
                            ForEach(recent) { item in
                                ItemButton(item: item) { CoverCard(item: item, width: nil) }
                            }
                        }
                        .listRowInsets(EdgeInsets(top: 8, leading: 16, bottom: 8, trailing: 16))
                        .listRowBackground(Color.clear)
                        .listRowSeparator(.hidden)
                    } header: {
                        Text("Recently Played")
                            .font(.title2.bold())
                            .foregroundStyle(.primary)
                            .textCase(nil)
                    }
                }
            }
            .navigationTitle("Library")
            .withListings()
            .toolbar { SettingsButton(shown: $settingsShown) }
            .task(id: model.phase == .connected) {
                guard model.phase == .connected, let session = model.session else { return }
                if let page = try? await session.list(source: .recentlyPlayed, offset: 0, limit: 12) {
                    recent = Array(page.items.prefix(12))
                }
            }
        }
    }

    private func link(_ title: String, _ symbol: String, _ source: ListSource) -> some View {
        NavigationLink(value: Listing(title: title, source: source)) {
            Label {
                Text(title).font(.title3)
            } icon: {
                Image(systemName: symbol).foregroundStyle(.tint)
            }
            .padding(.vertical, 2)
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
            // A provider's folder opens into its own folders and music.
            let source: ListSource = item.kind == .folder ? .browse(path: item.path) : .inside(item: item)
            ItemListView(listing: Listing(title: item.name, source: source))
        }
    }
}

/// Any list: it loads page by page, and shows what it has the way that suits it.
struct ItemListView: View {
    @Environment(AppModel.self) private var model
    let listing: Listing

    @State private var items: [MediaItem] = []
    @State private var shelves: [Shelf] = []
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

    /// Whether its things are best seen as covers.
    private var asCovers: Bool {
        switch listing.source {
        case .library(let kind, _): [.album, .artist, .playlist, .radio, .podcast, .audiobook, .genre].contains(kind)
        case .similarArtists: true
        case .search(_, let kind?): [.album, .artist, .playlist, .radio, .podcast, .audiobook].contains(kind)
        default: false
        }
    }

    var body: some View {
        Group {
            if !shelves.isEmpty {
                ShelvesView(shelves: shelves)
            } else if let artist {
                ArtistPage(artist: artist, albums: items, onShow: showing)
            } else if asCovers {
                ScrollView { CoverGrid(items: items, onShow: showing).padding(.vertical) }
            } else {
                rows
            }
        }
        .overlay {
            if items.isEmpty, shelves.isEmpty, artist == nil {
                if loading {
                    ProgressView("Loading…")
                } else if let failed {
                    ContentUnavailableView("Cannot read the list", systemImage: "exclamationmark.triangle", description: Text(failed))
                } else if next == nil {
                    ContentUnavailableView("Nothing here", systemImage: "music.note")
                }
            }
        }
        .navigationTitle(container == nil ? listing.title : "")
        .navigationBarTitleDisplayMode(container == nil && artist == nil ? .large : .inline)
        .task { if items.isEmpty, shelves.isEmpty { await loadMore() } }
        .refreshable {
            items = []
            shelves = []
            next = 0
            await loadMore()
        }
    }

    private var rows: some View {
        List {
            if let container {
                ContainerHeader(item: container, tracks: items)
                    .listRowSeparator(.hidden)
                    .listRowBackground(Color.clear)
            }
            ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                ItemRow(item: item, artwork: container?.kind != .album) {
                    if container != nil || item.kind == .track {
                        model.play(items, from: index)
                    } else {
                        model.play(item)
                    }
                }
                .onAppear { showing(index) }
            }
            if loading, !items.isEmpty {
                HStack {
                    ProgressView()
                    Text("Loading…")
                }
            }
        }
        .listStyle(.plain)
    }

    private func showing(_ index: Int) {
        if index == items.count - 1 { Task { await loadMore() } }
    }

    private func loadMore() async {
        guard let offset = next, !loading, let session = model.session else { return }
        loading = true
        defer { loading = false }
        do {
            let page = try await session.list(source: listing.source, offset: offset, limit: Self.pageSize)
            items += page.items
            shelves += page.shelves
            next = page.next
            failed = nil
        } catch {
            failed = error.message
            next = nil
        }
    }
}

/// The top of an album or playlist: its cover, name and artist, and the ways to play it all.
private struct ContainerHeader: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem
    let tracks: [MediaItem]

    var body: some View {
        VStack(spacing: 14) {
            Artwork(item: item, size: 240, labeled: true)
                .shadow(color: .black.opacity(0.2), radius: 16, y: 8)
            VStack(spacing: 4) {
                Text(item.title)
                    .font(.title2.bold())
                    .multilineTextAlignment(.center)
                    .accessibilityAddTraits(.isHeader)
                if !item.artists.isEmpty {
                    Text(item.artists)
                        .font(.title3)
                        .foregroundStyle(.tint)
                }
                if let detail {
                    Text(detail)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
            }
            HStack(spacing: 12) {
                Button { model.play(item, .replace) } label: {
                    Label("Play", systemImage: "play.fill").frame(maxWidth: .infinity)
                }
                .buttonStyle(.glassProminent)
                Button { model.play(tracks.shuffled(), from: 0) } label: {
                    Label("Shuffle", systemImage: "shuffle").frame(maxWidth: .infinity)
                }
                .buttonStyle(.glass)
                .disabled(tracks.isEmpty)
            }
            .controlSize(.large)
            .font(.headline)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
        .contextMenu { ItemMenu(item: item) }
    }

    private var detail: String? {
        var parts: [String] = [item.kind.name]
        if let year = item.year { parts.append(String(year)) }
        if !tracks.isEmpty { parts.append(String(localized: "\(tracks.count) tracks")) }
        return parts.joined(separator: " · ")
    }
}

/// An artist: their photo, ways to play them, their tracks and similar artists, and their
/// albums as covers.
private struct ArtistPage: View {
    @Environment(AppModel.self) private var model
    let artist: MediaItem
    let albums: [MediaItem]
    var onShow: (Int) -> Void

    var body: some View {
        ScrollView {
            VStack(spacing: 20) {
                VStack(spacing: 12) {
                    Artwork(item: artist, size: 200, labeled: true)
                        .shadow(color: .black.opacity(0.2), radius: 16, y: 8)
                    Text(artist.title)
                        .font(.largeTitle.bold())
                        .multilineTextAlignment(.center)
                        .accessibilityAddTraits(.isHeader)
                    HStack(spacing: 12) {
                        Button { model.play(artist, .replace) } label: {
                            Label("Play", systemImage: "play.fill").frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.glassProminent)
                        Button { model.play(artist, .replace, radio: true) } label: {
                            Label("Start Radio", systemImage: "dot.radiowaves.left.and.right").frame(maxWidth: .infinity)
                        }
                        .buttonStyle(.glass)
                    }
                    .controlSize(.large)
                    .font(.headline)
                    .padding(.horizontal)
                }
                VStack(spacing: 0) {
                    pageLink("Top Tracks", "star", .topTracks(item: artist))
                    Divider().padding(.leading, 52)
                    pageLink("All Tracks", "music.note.list", .artistTracks(item: artist))
                    Divider().padding(.leading, 52)
                    pageLink("Similar Artists", "person.2", .similarArtists(item: artist))
                }
                .background(.fill.quinary, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                .padding(.horizontal)
                if !albums.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        ShelfHeader(title: String(localized: "Albums"))
                        CoverGrid(items: albums, onShow: onShow)
                    }
                }
            }
            .padding(.vertical)
        }
        .contextMenu { ItemMenu(item: artist) }
    }

    private func pageLink(_ title: LocalizedStringResource, _ symbol: String, _ source: ListSource) -> some View {
        NavigationLink(value: Listing(title: String(localized: title), source: source)) {
            HStack(spacing: 16) {
                Image(systemName: symbol)
                    .foregroundStyle(.tint)
                    .frame(width: 24)
                    .accessibilityHidden(true)
                Text(title)
                Spacer()
                Image(systemName: "chevron.forward")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal)
            .padding(.vertical, 12)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// An item as a row: its cover, name and what tells it apart, opening or playing it.
struct ItemRow: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem
    var artwork = true
    var play: () -> Void

    var body: some View {
        ItemButton(item: item, play: play) {
            HStack(spacing: 12) {
                if artwork {
                    Artwork(item: item, size: 48)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(item.title)
                        .lineLimit(2)
                    if !item.subtitle.isEmpty {
                        Text(item.subtitle)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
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
            .contentShape(Rectangle())
        }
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
    }
}
