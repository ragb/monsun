// The app's state: the connection, the players and the player being controlled, with the commands
// the screens and the App Intents use. On the main actor; the Rust side tells it about changes
// from its own threads, through `Listener`.

import AVFoundation
import Foundation
import Observation
import SwiftUI
import UIKit

@MainActor
@Observable
final class AppModel {
    static let shared = AppModel()

    enum Phase: Equatable {
        case signedOut
        case connecting
        case connected
        case lost(String)
        case expired
    }

    private(set) var phase: Phase = .signedOut
    private(set) var serverName = ""
    private(set) var players: [PlayerInfo] = []
    /// When `players` was read, for the time shown to move on from.
    private(set) var playersRead = Date()
    /// Goes up whenever a queue's items change, by queue ID.
    private(set) var queueRevisions: [String: Int] = [:]
    private(set) var localStatus: LocalPlayerStatus = .stopped
    /// Whether the full Now Playing screen is open.
    var nowPlayingShown = false
    private(set) var thisDeviceID: String?

    /// The player that the controls are about, as the user chose it.
    var selectedPlayerID: String? {
        didSet { prefs.selectedPlayer = selectedPlayerID }
    }

    let prefs = Preferences()
    private(set) var session: MonsunSession?

    private init() {
        startLogging()
        startTranslations(language: Self.coreLanguage)
        selectedPlayerID = prefs.selectedPlayer
        serverName = prefs.serverName ?? ""
        if let saved = prefs.signIn {
            connect(url: saved.url, token: saved.token)
        }
    }

    /// The language for monsun-core's own texts, the app's.
    private static var coreLanguage: String {
        let language = Bundle.main.preferredLocalizations.first ?? "en"
        if language.hasPrefix("pt") {
            return language.contains("BR") ? "pt-BR" : "pt-PT"
        }
        return "en"
    }

    // MARK: Signing in and out

    func signedIn(_ signIn: SignedIn) {
        Keychain.save(signIn.token, for: signIn.serverId)
        prefs.serverURL = signIn.url
        prefs.serverID = signIn.serverId
        prefs.serverName = signIn.name
        serverName = signIn.name
        connect(url: signIn.url, token: signIn.token)
    }

    func signOut() {
        if let server = prefs.serverID {
            Keychain.forget(server)
        }
        session?.close()
        session = nil
        KeepAwake.shared.stop()
        players = []
        thisDeviceID = nil
        phase = .signedOut
        NowPlaying.shared.clear()
    }

    private func connect(url: String, token: String) {
        session?.close()
        phase = .connecting
        let listener = Listener { [weak self] event in
            Task { @MainActor in self?.handle(event) }
        }
        do {
            session = try MonsunSession(url: url, token: token, listener: listener)
        } catch {
            phase = .lost(error.message)
            return
        }
        startLocalPlayerIfWanted()
    }

    /// Waits until the players are known, for an intent run with the app in the background.
    func waitUntilReady(timeout: Duration = .seconds(10)) async throws {
        guard session != nil else {
            throw MonsunError.NotConnected(message: String(localized: "Sign in to Music Assistant in Monsun first."))
        }
        let deadline = ContinuousClock.now + timeout
        while players.isEmpty, ContinuousClock.now < deadline {
            try? await Task.sleep(for: .milliseconds(200))
        }
        if players.isEmpty {
            throw MonsunError.NotConnected(message: String(localized: "Not connected to Music Assistant"))
        }
    }

    // MARK: What the Rust side says

    enum Event: Sendable {
        case connection(ConnectionState)
        case players
        case queueItems(String)
        case localPlayer(LocalPlayerStatus)
    }

    private func handle(_ event: Event) {
        switch event {
        case .connection(let state):
            switch state {
            case .connecting:
                if phase != .connected { phase = .connecting }
            case .connected(let server, _):
                phase = .connected
                serverName = server
                prefs.serverName = server
            case .lost(let reason):
                phase = .lost(reason)
            case .signInExpired:
                phase = .expired
                if let server = prefs.serverID { Keychain.forget(server) }
            }
        case .players:
            refreshPlayers()
        case .queueItems(let id):
            queueRevisions[id, default: 0] += 1
        case .localPlayer(let status):
            localStatus = status
            if case .playing = status {
                KeepAwake.shared.setPlaying(true)
            } else {
                KeepAwake.shared.setPlaying(false)
            }
        }
    }

    private func refreshPlayers() {
        guard let session else { return }
        players = session.players()
        playersRead = Date()
        thisDeviceID = session.thisDevicePlayerId()
        if selectedPlayerID == nil || !players.contains(where: { $0.id == selectedPlayerID }) {
            selectedPlayerID = thisDeviceID ?? players.first?.id
        }
        NowPlaying.shared.update(for: selectedPlayer, read: playersRead)
        PlayerEntity.indexForSpotlight(players)
    }

    // MARK: The players

    var selectedPlayer: PlayerInfo? {
        players.first { $0.id == selectedPlayerID } ?? players.first
    }

    func player(_ id: String) -> PlayerInfo? {
        players.first { $0.id == id }
    }

    /// The player a name means, for Siri: an exact name first, then the first that has it.
    func player(named name: String) -> PlayerInfo? {
        let wanted = name.lowercased()
        return players.first { $0.name.lowercased() == wanted }
            ?? players.first { $0.name.lowercased().contains(wanted) }
    }

    // MARK: Commands

    /// Runs `work` against the session, and says what went wrong if it fails.
    func run(
        _ failed: LocalizedStringResource,
        saying done: String? = nil,
        _ work: @escaping @Sendable (MonsunSession) async throws -> Void
    ) {
        guard let session else { return }
        Task {
            do {
                try await work(session)
                if let done { announce(done) }
            } catch {
                announce("\(String(localized: failed)): \(error.message)")
            }
        }
    }

    /// Says something to VoiceOver users, and anyone looking at the message bar.
    func announce(_ text: String) {
        message = text
        AccessibilityNotification.Announcement(text).post()
        Task {
            try? await Task.sleep(for: .seconds(4))
            if message == text { message = nil }
        }
    }

    private(set) var message: String?

    func playPause(_ player: PlayerInfo) {
        let id = player.id
        run("Cannot play or pause") { try await $0.playPause(playerId: id) }
    }

    func next(_ player: PlayerInfo) {
        let id = player.id
        run("Cannot go to the next track") { try await $0.next(playerId: id) }
    }

    func previous(_ player: PlayerInfo) {
        let id = player.id
        run("Cannot go to the previous track") { try await $0.previous(playerId: id) }
    }

    func seek(_ player: PlayerInfo, to seconds: Double) {
        let id = player.id
        run("Cannot move in the track") { try await $0.seek(playerId: id, seconds: seconds) }
    }

    func setVolume(_ player: PlayerInfo, _ volume: Int) {
        let id = player.id
        let level = UInt8(clamping: volume)
        run("Cannot change the volume") { try await $0.setVolume(playerId: id, volume: level) }
    }

    func setMuted(_ player: PlayerInfo, _ muted: Bool) {
        let id = player.id
        run("Cannot mute") { try await $0.setMuted(playerId: id, muted: muted) }
    }

    func setPower(_ player: PlayerInfo, _ on: Bool) {
        let id = player.id
        run("Cannot turn it on or off") { try await $0.setPower(playerId: id, on: on) }
    }

    func join(_ player: PlayerInfo, to leader: PlayerRef) {
        let (id, leaderID) = (player.id, leader.id)
        let done = String(localized: "\(player.name) joined \(leader.name)")
        run("Cannot join it", saying: done) { try await $0.join(playerId: id, leaderId: leaderID) }
    }

    func leaveGroup(_ player: PlayerInfo) {
        let id = player.id
        let done = String(localized: "\(player.name) left the group")
        run("Cannot leave the group", saying: done) { try await $0.leaveGroup(playerId: id) }
    }

    func setInGroup(_ member: GroupMember, of player: PlayerInfo, _ inGroup: Bool) {
        let leader = player.leader?.id ?? player.id
        let id = member.id
        run("Cannot group them") {
            try await $0.changeGroup(leaderId: leader, add: inGroup ? [id] : [], remove: inGroup ? [] : [id])
        }
    }

    func transfer(_ player: PlayerInfo, to target: PlayerRef) {
        let (from, to) = (player.id, target.id)
        let done = String(localized: "The music moved to \(target.name)")
        run("Cannot move the music", saying: done) { try await $0.transfer(fromPlayerId: from, toPlayerId: to) }
        selectedPlayerID = target.id
    }

    func play(_ item: MediaItem, _ option: PlayOption = .usual, radio: Bool = false) {
        guard let player = selectedPlayer else {
            return announce(String(localized: "No player to play it on"))
        }
        let id = player.id
        let done: String? = switch option {
        case .next: String(localized: "\(item.name) plays next")
        case .add: String(localized: "\(item.name) added to the queue")
        default: nil
        }
        run("Cannot play it", saying: done) {
            try await $0.playItem(playerId: id, item: item, option: option, radio: radio)
        }
    }

    /// Plays the track at `index` of an album or playlist, and the rest after it.
    func play(_ tracks: [MediaItem], from index: Int) {
        guard let player = selectedPlayer else {
            return announce(String(localized: "No player to play it on"))
        }
        let id = player.id
        run("Cannot play it") { try await $0.playFrom(playerId: id, tracks: tracks, index: UInt32(index)) }
    }

    func setFavorite(_ item: MediaItem, _ favorite: Bool) {
        let done = favorite
            ? String(localized: "\(item.name) added to favorites")
            : String(localized: "\(item.name) removed from favorites")
        run("Cannot change the favorites", saying: done) {
            try await $0.setFavorite(item: item, favorite: favorite)
        }
    }

    // MARK: This phone as a player

    func startLocalPlayerIfWanted() {
        guard let session else { return }
        guard prefs.localPlayerEnabled else {
            session.stopLocalPlayer()
            KeepAwake.shared.stop()
            return
        }
        KeepAwake.shared.start()
        session.startLocalPlayer(settings: LocalPlayerSettings(
            name: localPlayerName,
            volume: UInt8(clamping: prefs.localPlayerVolume),
            muted: false,
            dataDir: Preferences.playerDirectory.path(percentEncoded: false)
        ))
    }

    var localPlayerName: String {
        if let name = prefs.localPlayerName, !name.isEmpty { return name }
        return UIDevice.current.name
    }

    func setLocalPlayer(enabled: Bool, name: String) {
        prefs.localPlayerEnabled = enabled
        prefs.localPlayerName = name
        if enabled {
            startLocalPlayerIfWanted()
        } else {
            session?.stopLocalPlayer()
            KeepAwake.shared.stop()
            localStatus = .stopped
        }
    }
}

/// Hands what the session says to the app, from whatever thread it says it on.
final class Listener: SessionListener {
    private let send: @Sendable (AppModel.Event) -> Void

    init(_ send: @escaping @Sendable (AppModel.Event) -> Void) {
        self.send = send
    }

    func connectionChanged(state: ConnectionState) { send(.connection(state)) }
    func playersChanged() { send(.players) }
    func queueItemsChanged(queueId: String) { send(.queueItems(queueId)) }
    func localPlayerChanged(status: LocalPlayerStatus) { send(.localPlayer(status)) }
}
