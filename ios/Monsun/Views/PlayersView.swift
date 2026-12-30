// All the players: which one is controlled, and for each its volume, power, group and where its
// music can move.

import SwiftUI

struct PlayersView: View {
    @Environment(AppModel.self) private var model
    @Binding var tab: AppTab
    @Binding var settingsShown: Bool

    var body: some View {
        NavigationStack {
            List {
                ForEach(model.players) { player in
                    NavigationLink(value: player.id) {
                        PlayerRow(player: player, selected: player.id == model.selectedPlayer?.id)
                    }
                    .swipeActions(edge: .leading) {
                        Button("Control", systemImage: "checkmark.circle") { control(player) }
                            .tint(.accentColor)
                    }
                    .swipeActions(edge: .trailing) {
                        Button(
                            player.state == .playing ? "Pause" : "Play",
                            systemImage: player.state == .playing ? "pause" : "play"
                        ) { model.playPause(player) }
                    }
                    .contextMenu {
                        Button("Control This Player", systemImage: "checkmark.circle") { control(player) }
                        PlayerMenuItems(player: player)
                    }
                    .accessibilityActions {
                        if player.id != model.selectedPlayer?.id {
                            Button("Control This Player") { control(player) }
                        }
                        Button(player.state == .playing ? "Pause" : "Play") { model.playPause(player) }
                    }
                }
            }
            .overlay {
                if model.players.isEmpty, model.phase == .connected {
                    ContentUnavailableView("No Players", systemImage: "hifispeaker.slash")
                }
            }
            .navigationTitle("Players")
            .navigationDestination(for: String.self) { id in
                PlayerDetailView(playerID: id, tab: $tab)
            }
            .toolbar { SettingsButton(shown: $settingsShown) }
        }
    }

    private func control(_ player: PlayerInfo) {
        model.selectedPlayerID = player.id
        model.announce(String(localized: "Controlling \(player.name)"))
    }
}

private struct PlayerRow: View {
    let player: PlayerInfo
    let selected: Bool

    var body: some View {
        HStack {
            Image(systemName: player.isThisDevice ? "iphone" : player.isGroup ? "hifispeaker.2.fill" : "hifispeaker.fill")
                .foregroundStyle(player.powered == false ? .secondary : .primary)
                .frame(width: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading) {
                HStack {
                    Text(player.name).font(.headline)
                    if player.isThisDevice {
                        Text("This device")
                            .font(.caption)
                            .padding(.horizontal, 6)
                            .background(.quaternary, in: .capsule)
                    }
                }
                Text(description).font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer()
            if selected {
                Image(systemName: "checkmark")
                    .foregroundStyle(.tint)
                    .accessibilityHidden(true)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(selected ? String(localized: "Controlled now") : "")
    }

    private var description: String {
        if player.powered == false { return String(localized: "Off") }
        var parts: [String] = []
        switch player.state {
        case .playing: parts.append(String(localized: "Playing"))
        case .paused: parts.append(String(localized: "Paused"))
        case .idle: parts.append(String(localized: "Stopped"))
        }
        if player.state != .idle, let title = player.nowPlayingTitle {
            if let artist = player.nowPlayingArtist {
                parts.append(String(localized: "\(title) by \(artist)"))
            } else {
                parts.append(title)
            }
        }
        if let leader = player.leader {
            parts.append(String(localized: "joined to \(leader.name)"))
        } else if !player.members.isEmpty {
            parts.append(String(localized: "with \(player.members.formatted(.list(type: .and)))"))
        }
        return parts.joined(separator: " · ")
    }
}

/// What can be done with a player, in its menus.
struct PlayerMenuItems: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    var body: some View {
        let session = model.session
        let joinable = session?.joinable(playerId: player.id) ?? []
        let movable = session?.movableTo(playerId: player.id) ?? []
        if player.canLeave {
            Button("Leave the Group", systemImage: "rectangle.portrait.and.arrow.right") { model.leaveGroup(player) }
        }
        if !joinable.isEmpty {
            Menu("Join Another Player", systemImage: "link") {
                ForEach(joinable) { target in
                    Button(target.name) { model.join(player, to: target) }
                }
            }
        }
        if player.queue != nil, !movable.isEmpty {
            Menu("Move the Music To", systemImage: "arrow.right.circle") {
                ForEach(movable) { target in
                    Button(target.name) { model.transfer(player, to: target) }
                }
            }
        }
        if let on = player.powered {
            Button(on ? "Turn Off" : "Turn On", systemImage: "power") { model.setPower(player, !on) }
        }
    }
}

struct PlayerDetailView: View {
    @Environment(AppModel.self) private var model
    let playerID: String
    @Binding var tab: AppTab

    var body: some View {
        if let player = model.player(playerID) {
            Form {
                Section {
                    if let title = player.nowPlayingTitle {
                        LabeledContent("Playing", value: player.nowPlayingArtist.map { String(localized: "\(title) by \($0)") } ?? title)
                    }
                    HStack {
                        Button(
                            player.state == .playing ? "Pause" : "Play",
                            systemImage: player.state == .playing ? "pause.fill" : "play.fill"
                        ) { model.playPause(player) }
                        Spacer()
                        Button("Next", systemImage: "forward.fill") { model.next(player) }
                    }
                    .buttonStyle(.borderless)
                    if player.id == model.selectedPlayer?.id {
                        Label("Controlled now", systemImage: "checkmark.circle.fill")
                            .foregroundStyle(.secondary)
                    } else {
                        Button("Control This Player", systemImage: "checkmark.circle") {
                            model.selectedPlayerID = player.id
                            tab = .nowPlaying
                        }
                    }
                }
                Section("Volume") {
                    VolumeRow(player: player)
                    if let on = player.powered {
                        Toggle("On", isOn: Binding(get: { on }, set: { model.setPower(player, $0) }))
                    }
                }
                GroupSection(player: player)
                if player.queue != nil {
                    MoveSection(player: player)
                }
            }
            .navigationTitle(player.name)
        } else {
            ContentUnavailableView("The player is gone", systemImage: "hifispeaker.slash")
        }
    }
}

/// The players that play together with this one.
private struct GroupSection: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    var body: some View {
        let members = model.session?.groupMembers(playerId: player.id) ?? []
        let joinable = model.session?.joinable(playerId: player.id) ?? []
        Section {
            if let leader = player.leader {
                LabeledContent("Joined to", value: leader.name)
            }
            ForEach(members) { member in
                Toggle(member.name, isOn: Binding(
                    get: { member.member },
                    set: { model.setInGroup(member, of: player, $0) }
                ))
                .disabled(member.fixed)
            }
            if player.leader == nil, !joinable.isEmpty {
                Menu("Join Another Player") {
                    ForEach(joinable) { target in
                        Button(target.brief) { model.join(player, to: target) }
                    }
                }
            }
            if player.canLeave {
                Button(player.leader == nil ? "Ungroup" : "Leave the Group", role: .destructive) {
                    model.leaveGroup(player)
                }
            }
        } header: {
            Text("Play Together")
        } footer: {
            if members.isEmpty, joinable.isEmpty {
                Text("No other player can play together with this one.")
            } else {
                Text("Players turned on here play the same music, in sync.")
            }
        }
    }
}

private struct MoveSection: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    var body: some View {
        let targets = model.session?.movableTo(playerId: player.id) ?? []
        if !targets.isEmpty {
            Section {
                ForEach(targets) { target in
                    Button(target.name) { model.transfer(player, to: target) }
                }
            } header: {
                Text("Move the Music To")
            } footer: {
                Text("The queue goes with it, and plays on there from where it is.")
            }
        }
    }
}
