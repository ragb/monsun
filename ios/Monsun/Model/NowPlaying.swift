// The lock screen, Control Center and headphone buttons: what the player being controlled plays,
// and its commands.

import Foundation
import MediaPlayer

@MainActor
final class NowPlaying {
    static let shared = NowPlaying()

    private var commandsSet = false

    private init() {}

    func update(for player: PlayerInfo?, read: Date) {
        setUpCommands()
        guard let player, let title = player.nowPlayingTitle else {
            clear()
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: title,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: player.elapsed(at: read, since: read),
            MPNowPlayingInfoPropertyPlaybackRate: player.state == .playing ? 1.0 : 0.0,
        ]
        if let artist = player.nowPlayingArtist { info[MPMediaItemPropertyArtist] = artist }
        if let album = player.queue?.current?.album ?? player.album {
            info[MPMediaItemPropertyAlbumTitle] = album
        }
        if let seconds = player.seconds { info[MPMediaItemPropertyPlaybackDuration] = seconds }
        let center = MPNowPlayingInfoCenter.default()
        center.nowPlayingInfo = info
        center.playbackState = switch player.state {
        case .playing: .playing
        case .paused: .paused
        case .idle: .stopped
        }
    }

    func clear() {
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        MPNowPlayingInfoCenter.default().playbackState = .stopped
    }

    private func setUpCommands() {
        guard !commandsSet else { return }
        commandsSet = true
        let commands = MPRemoteCommandCenter.shared()
        func on(_ command: MPRemoteCommand, _ act: @escaping @MainActor (AppModel, PlayerInfo) -> Void) {
            command.isEnabled = true
            command.addTarget { _ in
                MainActor.assumeIsolated {
                    let model = AppModel.shared
                    guard let player = model.selectedPlayer else { return .noActionableNowPlayingItem }
                    act(model, player)
                    return .success
                }
            }
        }
        on(commands.togglePlayPauseCommand) { $0.playPause($1) }
        on(commands.playCommand) { model, player in
            if player.state != .playing { model.playPause(player) }
        }
        on(commands.pauseCommand) { model, player in
            if player.state == .playing { model.playPause(player) }
        }
        on(commands.nextTrackCommand) { $0.next($1) }
        on(commands.previousTrackCommand) { $0.previous($1) }
        commands.changePlaybackPositionCommand.isEnabled = true
        commands.changePlaybackPositionCommand.addTarget { event in
            MainActor.assumeIsolated {
                let model = AppModel.shared
                guard let event = event as? MPChangePlaybackPositionCommandEvent,
                      let player = model.selectedPlayer
                else { return .commandFailed }
                model.seek(player, to: event.positionTime)
                return .success
            }
        }
    }
}
