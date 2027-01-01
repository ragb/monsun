// The player being controlled: a mini player over the tabs, the full Now Playing screen with
// its cover, controls and volume, and its queue.

import SwiftUI

/// Over the tab bar on every tab: what plays, with play and next. It opens Now Playing.
struct MiniPlayer: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let player = model.selectedPlayer
        HStack(spacing: 12) {
            Button { model.nowPlayingShown = true } label: {
                HStack(spacing: 10) {
                    Artwork(image: player?.image, size: 34)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(player?.nowPlayingTitle ?? String(localized: "Nothing is playing"))
                            .font(.subheadline.weight(.medium))
                            .lineLimit(1)
                        Text(player?.name ?? String(localized: "No Players"))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Now Playing")
            .accessibilityValue(summary(player))
            .accessibilityAddTraits(.isButton)
            if let player {
                Button(
                    player.state == .playing ? "Pause" : "Play",
                    systemImage: player.state == .playing ? "pause.fill" : "play.fill"
                ) { model.playPause(player) }
                    .font(.title3)
                    .contentTransition(.symbolEffect(.replace))
                Button("Next", systemImage: "forward.fill") { model.next(player) }
                    .font(.title3)
            }
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.plain)
        .padding(.horizontal, 14)
    }

    private func summary(_ player: PlayerInfo?) -> String {
        guard let player else { return String(localized: "No Players") }
        guard let title = player.nowPlayingTitle else {
            return String(localized: "Nothing is playing on \(player.name)")
        }
        let what = player.nowPlayingArtist.map { String(localized: "\(title) by \($0)") } ?? title
        return String(localized: "\(what), on \(player.name)")
    }
}

/// The full screen: the cover, what plays, where it is, the controls and volume.
struct NowPlayingScreen: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Group {
                if let player = model.selectedPlayer {
                    PlayerScreen(player: player)
                } else {
                    ContentUnavailableView(
                        "No Players",
                        systemImage: "hifispeaker.slash",
                        description: Text("Music Assistant has no players that Monsun can control.")
                    )
                }
            }
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Close", systemImage: "chevron.down") { dismiss() }
                }
                ToolbarItem(placement: .principal) {
                    PlayerPicker()
                }
            }
            .navigationBarTitleDisplayMode(.inline)
            .withListings()
        }
        .presentationDragIndicator(.visible)
    }
}

/// The title of Now Playing, which is also where another player is chosen.
struct PlayerPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        Menu {
            Picker("Player", selection: $model.selectedPlayerID) {
                ForEach(model.players) { player in
                    Label(
                        player.isThisDevice ? String(localized: "\(player.name) (this device)") : player.name,
                        systemImage: player.isThisDevice ? "iphone" : "hifispeaker"
                    )
                    .tag(Optional(player.id))
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: model.selectedPlayer?.isThisDevice == true ? "iphone" : "hifispeaker.fill")
                    .imageScale(.small)
                Text(model.selectedPlayer?.name ?? String(localized: "Player"))
                    .font(.headline)
                Image(systemName: "chevron.down")
                    .font(.caption.weight(.bold))
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
        }
        .accessibilityLabel("Player")
        .accessibilityValue(model.selectedPlayer?.name ?? "")
        .accessibilityHint("Chooses the player to control")
    }
}

private struct PlayerScreen: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    /// The cover is the album's, when there is one.
    private var coverLabel: Text? {
        (player.queue?.current?.album ?? player.album ?? player.nowPlayingTitle).map { Text("Cover, \($0)") }
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 24) {
                Artwork(image: player.image, symbol: "music.note", size: nil, label: coverLabel)
                    .frame(maxWidth: 360)
                    .shadow(color: .black.opacity(0.25), radius: 24, y: 12)
                    .scaleEffect(player.state == .playing ? 1 : 0.88)
                    .animation(.spring(duration: 0.4), value: player.state == .playing)
                    .padding(.horizontal, 32)
                    .padding(.top, 8)
                VStack(spacing: 20) {
                    NowPlayingTitle(player: player)
                    if let seconds = player.seconds, seconds > 0 {
                        ProgressRow(player: player, seconds: seconds)
                    }
                    TransportControls(player: player)
                    VolumeRow(player: player)
                    if let leader = player.leader {
                        HStack {
                            Label(String(localized: "joined to \(leader.name)"), systemImage: "link")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                            Spacer()
                            Button("Leave the Group", role: .destructive) { model.leaveGroup(player) }
                                .buttonStyle(.glass)
                        }
                    }
                }
                .padding(.horizontal, 24)
            }
            .padding(.bottom, 24)
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                if player.queue != nil {
                    NavigationLink {
                        QueueView(playerID: player.id)
                    } label: {
                        Label("Queue", systemImage: "list.bullet")
                    }
                }
            }
            ToolbarItem(placement: .topBarTrailing) {
                Menu("More", systemImage: "ellipsis") {
                    PlayerMenuItems(player: player)
                }
            }
        }
    }
}

/// What plays: its title, and its artist and album.
private struct NowPlayingTitle: View {
    let player: PlayerInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let title = player.nowPlayingTitle {
                Text(title)
                    .font(.title2.bold())
                    .lineLimit(2)
                if let artist = player.nowPlayingArtist {
                    Text(artist)
                        .font(.title3)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                if let album = player.queue?.current?.album ?? player.album {
                    Text(album)
                        .font(.subheadline)
                        .foregroundStyle(.tertiary)
                        .lineLimit(1)
                }
            } else {
                Text("Nothing is playing")
                    .font(.title2)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// Where in the track it is, which can be moved.
private struct ProgressRow: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo
    let seconds: Double
    @State private var dragging: Double?

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let now = dragging ?? player.elapsed(at: context.date, since: model.playersRead)
            VStack(spacing: 2) {
                Slider(value: Binding(get: { now }, set: { dragging = $0 }), in: 0...seconds) { editing in
                    if !editing, let dragging {
                        model.seek(player, to: dragging)
                        self.dragging = nil
                    }
                }
                .accessibilityLabel("Position")
                .accessibilityValue(Self.spoken(now, of: seconds))
                HStack {
                    Text(Duration.seconds(now).formatted(.time(pattern: .minuteSecond)))
                    Spacer()
                    Text("-" + Duration.seconds(max(0, seconds - now)).formatted(.time(pattern: .minuteSecond)))
                }
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
            }
        }
    }

    static func spoken(_ now: Double, of total: Double) -> String {
        let style = Duration.UnitsFormatStyle(allowedUnits: [.hours, .minutes, .seconds], width: .wide)
        return String(localized: "\(Duration.seconds(now).formatted(style)) of \(Duration.seconds(total).formatted(style))")
    }
}

private struct TransportControls: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    var body: some View {
        HStack {
            Spacer()
            Button("Previous", systemImage: "backward.fill") { model.previous(player) }
                .font(.system(size: 34))
            Spacer()
            Button(
                player.state == .playing ? "Pause" : "Play",
                systemImage: player.state == .playing ? "pause.fill" : "play.fill"
            ) { model.playPause(player) }
                .font(.system(size: 52))
                .contentTransition(.symbolEffect(.replace))
                .frame(width: 80, height: 80)
            Spacer()
            Button("Next", systemImage: "forward.fill") { model.next(player) }
                .font(.system(size: 34))
            Spacer()
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.plain)
        .foregroundStyle(.primary)
    }
}

struct VolumeRow: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo
    @State private var volume: Double?

    var body: some View {
        if let level = player.volume {
            HStack(spacing: 12) {
                Button(
                    player.muted ? "Unmute" : "Mute",
                    systemImage: player.muted ? "speaker.slash.fill" : "speaker.fill"
                ) { model.setMuted(player, !player.muted) }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
                    .foregroundStyle(.secondary)
                Slider(
                    value: Binding(get: { volume ?? Double(level) }, set: { volume = $0 }),
                    in: 0...100,
                    step: 1
                ) { editing in
                    if !editing, let volume {
                        model.setVolume(player, Int(volume))
                        self.volume = nil
                    }
                }
                .tint(.secondary)
                .accessibilityLabel(player.isGroup ? "Group volume" : "Volume")
                .accessibilityValue("\(Int(volume ?? Double(level)))%")
                .accessibilityAdjustableAction { direction in
                    let now = Int(volume ?? Double(level))
                    let next = direction == .increment ? min(100, now + 5) : max(0, now - 5)
                    volume = nil
                    model.setVolume(player, next)
                }
                Image(systemName: "speaker.wave.3.fill")
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
        }
    }
}

/// The player's queue: what plays, what comes next, and shuffle and repeat.
struct QueueView: View {
    @Environment(AppModel.self) private var model
    let playerID: String

    @State private var entries: [QueueEntry] = []
    @State private var clearAsked = false

    var body: some View {
        if let player = model.player(playerID), let queue = player.queue {
            List {
                Section {
                    QueueModes(queue: queue)
                }
                Section {
                    ForEach(Array(entries.enumerated()), id: \.element.id) { index, entry in
                        QueueRow(entry: entry, current: entry.id == queue.currentItemId)
                            .contentShape(Rectangle())
                            .onTapGesture { playEntry(entry, queue) }
                            .accessibilityAddTraits(.isButton)
                            .accessibilityAction { playEntry(entry, queue) }
                            .accessibilityActions {
                                if index > 0 {
                                    Button("Move Up") { move(entry, by: -1, queue) }
                                }
                                if index < entries.count - 1 {
                                    Button("Move Down") { move(entry, by: 1, queue) }
                                }
                                Button("Remove from Queue") { remove(entry, queue) }
                            }
                            .swipeActions {
                                Button("Remove", systemImage: "trash", role: .destructive) { remove(entry, queue) }
                            }
                            .contextMenu {
                                Button("Play Now", systemImage: "play") { playEntry(entry, queue) }
                                if index > 0 {
                                    Button("Move Up", systemImage: "arrow.up") { move(entry, by: -1, queue) }
                                }
                                if index < entries.count - 1 {
                                    Button("Move Down", systemImage: "arrow.down") { move(entry, by: 1, queue) }
                                }
                                Button("Remove from Queue", systemImage: "trash", role: .destructive) {
                                    remove(entry, queue)
                                }
                            }
                    }
                    .onMove { from, to in
                        guard let first = from.first else { return }
                        let shift = to > first ? to - first - 1 : to - first
                        let entry = entries[first]
                        entries.move(fromOffsets: from, toOffset: to)
                        move(entry, by: shift, queue, reorder: false)
                    }
                    .onDelete { offsets in
                        for entry in offsets.map({ entries[$0] }) { remove(entry, queue) }
                    }
                } footer: {
                    if entries.isEmpty {
                        Text("The queue is empty. Play something from the library or a search.")
                    } else {
                        Text("\(entries.count) items")
                    }
                }
            }
            .navigationTitle("Queue")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    if !entries.isEmpty {
                        Menu("More", systemImage: "ellipsis") {
                            EditButton()
                            Button("Clear the Queue", systemImage: "trash", role: .destructive) { clearAsked = true }
                        }
                    }
                }
            }
            .confirmationDialog("Clear the queue?", isPresented: $clearAsked, titleVisibility: .visible) {
                Button("Clear the Queue", role: .destructive) {
                    let id = queue.id
                    model.run("Cannot clear the queue") { try await $0.clearQueue(queueId: id) }
                }
            }
            .task(id: "\(queue.id)/\(model.queueRevisions[queue.id] ?? 0)/\(queue.count)") { await load(queue) }
            .refreshable { await load(queue) }
        } else {
            ContentUnavailableView("Nothing is playing", systemImage: "list.bullet")
        }
    }

    private func load(_ queue: QueueInfo) async {
        guard let session = model.session else { return }
        if let items = try? await session.queueItems(queueId: queue.id) {
            entries = items
        }
    }

    private func playEntry(_ entry: QueueEntry, _ queue: QueueInfo) {
        let (id, item) = (queue.id, entry.id)
        model.run("Cannot play it") { try await $0.playQueueItem(queueId: id, itemId: item) }
    }

    private func remove(_ entry: QueueEntry, _ queue: QueueInfo) {
        entries.removeAll { $0.id == entry.id }
        let (id, item) = (queue.id, entry.id)
        model.run("Cannot remove it", saying: String(localized: "Removed \(entry.name)")) {
            try await $0.removeQueueItem(queueId: id, itemId: item)
        }
    }

    private func move(_ entry: QueueEntry, by shift: Int, _ queue: QueueInfo, reorder: Bool = true) {
        if reorder, let from = entries.firstIndex(where: { $0.id == entry.id }) {
            let to = min(max(from + shift, 0), entries.count - 1)
            entries.move(fromOffsets: [from], toOffset: to > from ? to + 1 : to)
        }
        let (id, item) = (queue.id, entry.id)
        let done = shift < 0 ? String(localized: "Moved up") : String(localized: "Moved down")
        model.run("Cannot move it", saying: reorder ? done : nil) {
            try await $0.moveQueueItem(queueId: id, itemId: item, shift: Int32(shift))
        }
    }
}

private struct QueueModes: View {
    @Environment(AppModel.self) private var model
    let queue: QueueInfo

    var body: some View {
        HStack {
            Toggle(isOn: Binding(get: { queue.shuffle }, set: { on in
                let id = queue.id
                model.run("Cannot shuffle", saying: on ? String(localized: "Shuffle on") : String(localized: "Shuffle off")) {
                    try await $0.setShuffle(queueId: id, on: on)
                }
            })) {
                Label("Shuffle", systemImage: "shuffle")
            }
            .toggleStyle(.button)
            Spacer()
            Picker(selection: Binding(get: { queue.repeat }, set: { mode in
                let id = queue.id
                model.run("Cannot change repeat") { try await $0.setRepeat(queueId: id, repeat: mode) }
            })) {
                Label("Repeat Off", systemImage: "repeat").tag(RepeatMode.off)
                Label("Repeat One", systemImage: "repeat.1").tag(RepeatMode.one)
                Label("Repeat All", systemImage: "repeat").tag(RepeatMode.all)
            } label: {
                Text("Repeat")
            }
            .pickerStyle(.menu)
        }
        .buttonStyle(.borderless)
    }
}

private struct QueueRow: View {
    let entry: QueueEntry
    let current: Bool

    var body: some View {
        HStack(spacing: 12) {
            Artwork(image: entry.media?.image, symbol: "music.note", size: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.media?.title ?? entry.name)
                    .fontWeight(current ? .semibold : .regular)
                    .lineLimit(1)
                if let media = entry.media, !media.subtitle.isEmpty {
                    Text(media.subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
            }
            Spacer()
            if current {
                Image(systemName: "waveform")
                    .symbolEffect(.variableColor.iterative)
                    .foregroundStyle(.tint)
                    .accessibilityLabel("Now playing")
            }
        }
        .foregroundStyle(entry.available ? .primary : .secondary)
        .accessibilityElement(children: .combine)
    }
}
