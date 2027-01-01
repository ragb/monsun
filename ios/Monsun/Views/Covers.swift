// Covers and the things built of them: cards, shelves that scroll sideways, and grids.
//
// Small covers are only for the eyes: VoiceOver reads each card or row once, by its name, with
// the same actions as anywhere else. The large ones, at the top of a page and in Now Playing, are
// images VoiceOver can find, name and describe.

import SwiftUI

extension AppModel {
    /// Where the server has the picture `image`, at least `pixels` wide.
    func artworkURL(_ image: String?, pixels: CGFloat) -> URL? {
        guard let image, let server = prefs.serverURL else { return nil }
        return imageUrl(server: server, image: image, pixels: UInt32(pixels)).flatMap(URL.init(string:))
    }
}

/// A cover or photo from the server, or a symbol for the kind while there's none.
struct Artwork: View {
    @Environment(AppModel.self) private var model
    @Environment(\.displayScale) private var scale
    let image: String?
    var symbol = "music.note"
    /// Its side in points, or `nil` to fill the width it's given.
    var size: CGFloat?
    var round = false
    /// What VoiceOver calls it, for a large one that's worth finding. Without it, or while
    /// there's no picture, VoiceOver passes it by.
    var label: Text?

    @State private var shown = false

    var body: some View {
        let pixels = (size ?? 200) * scale
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .frame(width: size, height: size)
            .overlay {
                AsyncImage(url: model.artworkURL(image, pixels: pixels), transaction: Transaction(animation: .easeOut)) { phase in
                    if let picture = phase.image {
                        picture.resizable().scaledToFill()
                            .onAppear { shown = true }
                            .onDisappear { shown = false }
                    } else {
                        placeholder
                    }
                }
            }
            .clipShape(shape)
            .overlay { shape.stroke(.separator.opacity(0.5), lineWidth: 0.5) }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label ?? Text(verbatim: ""))
            .accessibilityAddTraits(.isImage)
            .accessibilityHidden(label == nil || !shown)
    }

    private var shape: AnyShape {
        round ? AnyShape(Circle()) : AnyShape(RoundedRectangle(cornerRadius: (size ?? 160) * 0.06, style: .continuous))
    }

    private var placeholder: some View {
        ZStack {
            Rectangle().fill(.fill.tertiary)
            Image(systemName: symbol)
                .font(.system(size: (size ?? 160) * 0.32, weight: .light))
                .foregroundStyle(.secondary)
        }
    }
}

extension Artwork {
    init(item: MediaItem, size: CGFloat?, labeled: Bool = false) {
        let label = item.kind == .artist ? Text("Photo, \(item.title)") : Text("Cover, \(item.title)")
        self.init(image: item.image, symbol: item.kind.symbol, size: size, round: item.kind == .artist, label: labeled ? label : nil)
    }
}

/// An item as a cover with its name under it, for shelves and grids.
struct CoverCard: View {
    let item: MediaItem
    /// Its width in points, or `nil` to fill a grid's column.
    var width: CGFloat? = 150

    var body: some View {
        let artist = item.kind == .artist
        VStack(alignment: artist ? .center : .leading, spacing: 3) {
            Artwork(item: item, size: width)
                .padding(.bottom, 4)
            Text(item.title)
                .font(.subheadline)
                .lineLimit(1)
            if let detail {
                Text(detail)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .frame(width: width, alignment: artist ? .center : .leading)
        .frame(maxWidth: width == nil ? .infinity : nil, alignment: artist ? .center : .leading)
        .contentShape(Rectangle())
    }

    private var detail: String? {
        switch item.kind {
        case .album, .track: item.artists.isEmpty ? nil : item.artists
        case .artist: nil
        default: item.kind.name
        }
    }
}

/// What tapping an item does: open what has something inside, or play it, with its actions in a
/// context menu and for VoiceOver.
struct ItemButton<Label: View>: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem
    var play: (() -> Void)?
    @ViewBuilder var label: Label

    var body: some View {
        Group {
            if item.opens {
                NavigationLink(value: item) { label }
            } else {
                Button { (play ?? { model.play(item) })() } label: { label }
                    .disabled(!item.playable)
            }
        }
        .buttonStyle(.plain)
        .contextMenu { ItemMenu(item: item) }
        .accessibilityElement(children: .combine)
        .accessibilityActions { ItemActions(item: item) }
    }
}

/// The things to do with an item, in its context menu.
struct ItemMenu: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem

    var body: some View {
        if item.playable {
            Button("Play Now", systemImage: "play") { model.play(item, .replace) }
            Button("Play Next", systemImage: "text.line.first.and.arrowtriangle.forward") { model.play(item, .next) }
            Button("Add to Queue", systemImage: "text.line.last.and.arrowtriangle.forward") { model.play(item, .add) }
            if item.canStartRadio {
                Button("Start Radio", systemImage: "dot.radiowaves.left.and.right") { model.play(item, .replace, radio: true) }
            }
        }
        if item.kind != .folder {
            Button(
                item.favorite ? "Remove from Favorites" : "Add to Favorites",
                systemImage: item.favorite ? "heart.slash" : "heart"
            ) { model.setFavorite(item, !item.favorite) }
        }
    }
}

/// The same for VoiceOver's actions rotor.
struct ItemActions: View {
    @Environment(AppModel.self) private var model
    let item: MediaItem

    var body: some View {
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
        if item.kind != .folder {
            Button(item.favorite ? "Remove from Favorites" : "Add to Favorites") {
                model.setFavorite(item, !item.favorite)
            }
        }
    }
}

/// A shelf's heading, which goes to all of its items when there are more.
struct ShelfHeader: View {
    let title: String
    var all: ListSource?

    var body: some View {
        Group {
            if let all {
                NavigationLink(value: Listing(title: title, source: all)) {
                    HStack(spacing: 4) {
                        Text(title)
                        Image(systemName: "chevron.forward")
                            .font(.title3.weight(.semibold))
                            .foregroundStyle(.secondary)
                    }
                }
                .buttonStyle(.plain)
                .accessibilityHint("Shows all of them")
            } else {
                Text(title)
            }
        }
        .font(.title2.bold())
        .accessibilityAddTraits(.isHeader)
        .padding(.horizontal)
    }
}

/// Items under a heading, as covers that scroll sideways.
struct ShelfRow: View {
    @Environment(AppModel.self) private var model
    let shelf: Shelf

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ShelfHeader(title: shelf.title, all: shelf.all)
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: 14) {
                    ForEach(Array(shelf.items.enumerated()), id: \.offset) { index, item in
                        ItemButton(item: item, play: playFrom(index, item)) {
                            CoverCard(item: item)
                        }
                    }
                }
                .scrollTargetLayout()
                .padding(.horizontal)
            }
            .scrollIndicators(.hidden)
            .scrollTargetBehavior(.viewAligned)
        }
    }

    /// A track goes on with the tracks after it on the shelf.
    private func playFrom(_ index: Int, _ item: MediaItem) -> (() -> Void)? {
        guard item.kind == .track else { return nil }
        let tracks = shelf.items
        return { model.play(tracks, from: index) }
    }
}

/// Several shelves, one under the other: favorites, recommendations, a genre or a search.
struct ShelvesView: View {
    let shelves: [Shelf]

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 28) {
                ForEach(Array(shelves.enumerated()), id: \.offset) { _, shelf in
                    ShelfRow(shelf: shelf)
                }
            }
            .padding(.vertical)
        }
    }
}

/// Items as a grid of covers, as many columns as fit.
struct CoverGrid: View {
    let items: [MediaItem]
    /// Called when an item comes into view, to load more at the end.
    var onShow: (Int) -> Void = { _ in }

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 150, maximum: 220), spacing: 16, alignment: .top)], spacing: 20) {
            ForEach(Array(items.enumerated()), id: \.element.id) { index, item in
                ItemButton(item: item) {
                    CoverCard(item: item, width: nil)
                }
                .onAppear { onShow(index) }
            }
        }
        .padding(.horizontal)
    }
}
