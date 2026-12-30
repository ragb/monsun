// What the generated bindings need to fit in with Swift: errors in words, and IDs for lists.

import Foundation

extension PlayerInfo: Identifiable {}
extension PlayerRef: Identifiable {}
extension GroupMember: Identifiable {}
extension QueueEntry: Identifiable {}
extension MediaItem: Identifiable {
    public var id: String { uri.isEmpty ? "\(provider)/\(itemId)/\(name)" : uri }
}
extension FoundServer: Identifiable {
    public var id: String { url }
}

extension Error {
    /// What went wrong, in words to show.
    var message: String {
        guard let error = self as? MonsunError else { return localizedDescription }
        switch error {
        case .NotConnected(let message), .SignInExpired(let message), .Failed(let message):
            return message
        }
    }
}

extension MediaItem {
    /// "Artist · Album · 3:45": what tells it apart in a list.
    var subtitle: String {
        var parts: [String] = []
        switch kind {
        case .track, .album:
            if !artists.isEmpty { parts.append(artists) }
            if kind == .track, let album { parts.append(album) }
            if kind == .album, let year { parts.append(String(year)) }
        default:
            parts.append(kind.name)
        }
        if kind == .track || kind == .podcastEpisode || kind == .audiobook, let seconds {
            parts.append(Duration.seconds(seconds).formatted(.time(pattern: .minuteSecond)))
        }
        return parts.joined(separator: " · ")
    }

    var title: String { version.isEmpty ? name : "\(name) (\(version))" }

    /// Whether radio, music like it, can be started from it.
    var canStartRadio: Bool {
        [.track, .artist, .album, .playlist].contains(kind)
    }
}

extension MediaKind {
    var name: String {
        switch self {
        case .artist: String(localized: "Artist")
        case .album: String(localized: "Album")
        case .track: String(localized: "Track")
        case .playlist: String(localized: "Playlist")
        case .radio: String(localized: "Radio station")
        case .audiobook: String(localized: "Audiobook")
        case .podcast: String(localized: "Podcast")
        case .podcastEpisode: String(localized: "Episode")
        case .genre: String(localized: "Genre")
        case .folder: String(localized: "Folder")
        case .other: String(localized: "Other")
        }
    }

    var plural: String {
        switch self {
        case .artist: String(localized: "Artists")
        case .album: String(localized: "Albums")
        case .track: String(localized: "Tracks")
        case .playlist: String(localized: "Playlists")
        case .radio: String(localized: "Radio")
        case .audiobook: String(localized: "Audiobooks")
        case .podcast: String(localized: "Podcasts")
        case .podcastEpisode: String(localized: "Episodes")
        case .genre: String(localized: "Genres")
        case .folder: String(localized: "Folders")
        case .other: String(localized: "Other")
        }
    }

    /// The title of its favorites.
    var favorites: String {
        switch self {
        case .artist: String(localized: "Favorite Artists")
        case .album: String(localized: "Favorite Albums")
        case .track: String(localized: "Favorite Tracks")
        case .playlist: String(localized: "Favorite Playlists")
        case .radio: String(localized: "Favorite Radio Stations")
        default: plural
        }
    }

    var symbol: String {
        switch self {
        case .artist: "music.mic"
        case .album: "square.stack"
        case .track: "music.note"
        case .playlist: "music.note.list"
        case .radio: "dot.radiowaves.left.and.right"
        case .audiobook: "book"
        case .podcast, .podcastEpisode: "mic"
        case .genre: "guitars"
        case .folder: "folder"
        case .other: "questionmark.square"
        }
    }
}

extension PlayerInfo {
    /// Where the time is now, `since` the players were read.
    func elapsed(at date: Date, since read: Date) -> Double {
        let moved = state == .playing ? date.timeIntervalSince(read) : 0
        let now = elapsed + max(0, moved)
        if let seconds { return min(now, seconds) }
        return now
    }

    var nowPlayingTitle: String? { queue?.current?.title ?? title }
    var nowPlayingArtist: String? {
        if let current = queue?.current, !current.artists.isEmpty { return current.artists }
        return artist
    }
}
