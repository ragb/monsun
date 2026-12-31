// Monsun's actions for Siri, Shortcuts, Spotlight and the Action button: playing music on a
// player, the playback commands, the volume, and grouping and moving music between players.
//
// They run in the app, in the background when it's not open, so each waits until it's connected.

import AppIntents
import CoreSpotlight
import Foundation

// MARK: The players

struct PlayerEntity: AppEntity, IndexedEntity {
    static let typeDisplayRepresentation = TypeDisplayRepresentation(name: "Player")
    static let defaultQuery = PlayerQuery()

    let id: String
    let name: String

    var displayRepresentation: DisplayRepresentation {
        DisplayRepresentation(title: "\(name)")
    }

    init(_ player: PlayerInfo) {
        id = player.id
        name = player.name
    }

    /// Puts the players in Spotlight, so that they can be found and their actions run from there.
    @MainActor
    static func indexForSpotlight(_ players: [PlayerInfo]) {
        let entities = players.map(PlayerEntity.init)
        Task.detached {
            try? await CSSearchableIndex.default().indexAppEntities(entities)
        }
    }
}

struct PlayerQuery: EntityStringQuery {
    @MainActor
    func entities(for identifiers: [PlayerEntity.ID]) async throws -> [PlayerEntity] {
        try await AppModel.shared.waitUntilReady()
        return identifiers.compactMap { AppModel.shared.player($0) }.map(PlayerEntity.init)
    }

    @MainActor
    func entities(matching string: String) async throws -> [PlayerEntity] {
        try await AppModel.shared.waitUntilReady()
        let wanted = string.lowercased()
        return AppModel.shared.players
            .filter { $0.name.lowercased().contains(wanted) }
            .map(PlayerEntity.init)
    }

    @MainActor
    func suggestedEntities() async throws -> [PlayerEntity] {
        try await AppModel.shared.waitUntilReady()
        return AppModel.shared.players.map(PlayerEntity.init)
    }
}

extension PlayerEntity {
    /// The player as it is now, or the one being controlled if none was given.
    @MainActor
    static func resolve(_ entity: PlayerEntity?) async throws -> PlayerInfo {
        let model = AppModel.shared
        try await model.waitUntilReady()
        if let entity {
            guard let player = model.player(entity.id) ?? model.player(named: entity.name) else {
                throw MonsunError.Failed(message: String(localized: "\(entity.name) is not there now."))
            }
            return player
        }
        guard let player = model.selectedPlayer else {
            throw MonsunError.Failed(message: String(localized: "No player to play it on"))
        }
        return player
    }
}

@MainActor
private func session() throws -> MonsunSession {
    guard let session = AppModel.shared.session else {
        throw MonsunError.NotConnected(message: String(localized: "Sign in to Music Assistant in Monsun first."))
    }
    return session
}

// MARK: Playing music

struct PlayMusicIntent: AppIntent {
    static let title: LocalizedStringResource = "Play Music"
    static let description = IntentDescription("Finds an artist, album, playlist, track or radio station and plays it on a player.")

    @Parameter(title: "Music", requestValueDialog: "What do you want to play?")
    var query: String

    @Parameter(title: "Player", description: "The player being controlled, if none is chosen.")
    var player: PlayerEntity?

    @Parameter(title: "Radio", description: "Plays music like it, without end.", default: false)
    var radio: Bool

    static var parameterSummary: some ParameterSummary {
        Summary("Play \(\.$query) on \(\.$player)") {
            \.$radio
        }
    }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let target = try await PlayerEntity.resolve(player)
        guard let item = try await session().bestMatch(text: query) else {
            return .result(dialog: "I couldn't find \(query) in Music Assistant.")
        }
        try await session().playItem(playerId: target.id, item: item, option: .replace, radio: radio)
        return .result(dialog: "Playing \(item.name) on \(target.name).")
    }
}

// MARK: Playback

struct ResumeIntent: AppIntent {
    static let title: LocalizedStringResource = "Resume"
    static let description = IntentDescription("Plays what a player was playing.")

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("Resume \(\.$player)") }

    @MainActor
    func perform() async throws -> some IntentResult {
        let target = try await PlayerEntity.resolve(player)
        try await session().play(playerId: target.id)
        return .result()
    }
}

struct PauseIntent: AppIntent {
    static let title: LocalizedStringResource = "Pause"
    static let description = IntentDescription("Pauses a player.")

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("Pause \(\.$player)") }

    @MainActor
    func perform() async throws -> some IntentResult {
        let target = try await PlayerEntity.resolve(player)
        try await session().pause(playerId: target.id)
        return .result()
    }
}

struct NextTrackIntent: AppIntent {
    static let title: LocalizedStringResource = "Next Track"
    static let description = IntentDescription("Skips to the next track on a player.")

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("Next track on \(\.$player)") }

    @MainActor
    func perform() async throws -> some IntentResult {
        let target = try await PlayerEntity.resolve(player)
        try await session().next(playerId: target.id)
        return .result()
    }
}

struct PreviousTrackIntent: AppIntent {
    static let title: LocalizedStringResource = "Previous Track"
    static let description = IntentDescription("Goes back to the previous track on a player.")

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("Previous track on \(\.$player)") }

    @MainActor
    func perform() async throws -> some IntentResult {
        let target = try await PlayerEntity.resolve(player)
        try await session().previous(playerId: target.id)
        return .result()
    }
}

struct SetVolumeIntent: AppIntent {
    static let title: LocalizedStringResource = "Set Volume"
    static let description = IntentDescription("Sets a player's volume, or its group's.")

    @Parameter(title: "Volume", inclusiveRange: (0, 100))
    var volume: Int

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("Set the volume of \(\.$player) to \(\.$volume)") }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let target = try await PlayerEntity.resolve(player)
        try await session().setVolume(playerId: target.id, volume: UInt8(clamping: volume))
        return .result(dialog: "\(target.name) at \(volume)%.")
    }
}

struct WhatsPlayingIntent: AppIntent {
    static let title: LocalizedStringResource = "What's Playing"
    static let description = IntentDescription("Says what a player is playing.")

    @Parameter(title: "Player")
    var player: PlayerEntity?

    static var parameterSummary: some ParameterSummary { Summary("What's playing on \(\.$player)") }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog & ReturnsValue<String> {
        let target = try await PlayerEntity.resolve(player)
        guard let title = target.nowPlayingTitle, target.state != .idle else {
            return .result(value: "", dialog: "Nothing is playing on \(target.name).")
        }
        let what = target.nowPlayingArtist.map { String(localized: "\(title) by \($0)") } ?? title
        let dialog: IntentDialog = target.state == .playing
            ? "\(target.name) is playing \(what)."
            : "\(target.name) is paused on \(what)."
        return .result(value: what, dialog: dialog)
    }
}

// MARK: Players together

struct JoinPlayerIntent: AppIntent {
    static let title: LocalizedStringResource = "Join Player"
    static let description = IntentDescription("Makes a player play the same music as another, in sync.")

    @Parameter(title: "Player")
    var player: PlayerEntity

    @Parameter(title: "Join", requestValueDialog: "Which player should it play along with?")
    var leader: PlayerEntity

    static var parameterSummary: some ParameterSummary { Summary("Join \(\.$player) to \(\.$leader)") }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let joining = try await PlayerEntity.resolve(player)
        let target = try await PlayerEntity.resolve(leader)
        try await session().join(playerId: joining.id, leaderId: target.id)
        return .result(dialog: "\(joining.name) joined \(target.name).")
    }
}

struct LeaveGroupIntent: AppIntent {
    static let title: LocalizedStringResource = "Leave Group"
    static let description = IntentDescription("Takes a player out of its group, or breaks up the group it leads.")

    @Parameter(title: "Player")
    var player: PlayerEntity

    static var parameterSummary: some ParameterSummary { Summary("Take \(\.$player) out of its group") }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let target = try await PlayerEntity.resolve(player)
        try await session().leaveGroup(playerId: target.id)
        return .result(dialog: "\(target.name) left the group.")
    }
}

struct MoveMusicIntent: AppIntent {
    static let title: LocalizedStringResource = "Move Music"
    static let description = IntentDescription("Moves what a player plays, with its queue, to another player.")

    @Parameter(title: "From")
    var from: PlayerEntity?

    @Parameter(title: "To", requestValueDialog: "Which player should the music move to?")
    var to: PlayerEntity

    static var parameterSummary: some ParameterSummary { Summary("Move the music from \(\.$from) to \(\.$to)") }

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        let source = try await PlayerEntity.resolve(from)
        let target = try await PlayerEntity.resolve(to)
        try await session().transfer(fromPlayerId: source.id, toPlayerId: target.id)
        AppModel.shared.selectedPlayerID = target.id
        return .result(dialog: "The music moved to \(target.name).")
    }
}

// MARK: What Siri knows

struct MonsunShortcuts: AppShortcutsProvider {
    static let shortcutTileColor = ShortcutTileColor.teal

    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: PlayMusicIntent(),
            phrases: [
                "Play music in \(.applicationName)",
                "Play something in \(.applicationName)",
                "Play music on \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Play Music",
            systemImageName: "play.circle"
        )
        AppShortcut(
            intent: PauseIntent(),
            phrases: [
                "Pause \(.applicationName)",
                "Pause \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Pause",
            systemImageName: "pause.circle"
        )
        AppShortcut(
            intent: ResumeIntent(),
            phrases: [
                "Resume \(.applicationName)",
                "Resume \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Resume",
            systemImageName: "play"
        )
        AppShortcut(
            intent: NextTrackIntent(),
            phrases: [
                "Next track in \(.applicationName)",
                "Skip \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Next Track",
            systemImageName: "forward"
        )
        AppShortcut(
            intent: WhatsPlayingIntent(),
            phrases: [
                "What's playing in \(.applicationName)",
                "What's playing on \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "What's Playing",
            systemImageName: "music.note"
        )
        AppShortcut(
            intent: JoinPlayerIntent(),
            phrases: [
                "Join \(\.$player) in \(.applicationName)",
                "Group \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Join Player",
            systemImageName: "link"
        )
        AppShortcut(
            intent: MoveMusicIntent(),
            phrases: [
                "Move the music to \(\.$to) in \(.applicationName)",
                "Move \(.applicationName) to \(\.$to)",
            ],
            shortTitle: "Move Music",
            systemImageName: "arrow.right.circle"
        )
        AppShortcut(
            intent: SetVolumeIntent(),
            phrases: [
                "Set the volume in \(.applicationName)",
                "Set the volume of \(\.$player) in \(.applicationName)",
            ],
            shortTitle: "Set Volume",
            systemImageName: "speaker.wave.2"
        )
    }
}
