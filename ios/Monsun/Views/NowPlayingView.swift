// The player being controlled: what it plays, its controls and volume, and its queue.

import SwiftUI

struct NowPlayingView: View {
    @Environment(AppModel.self) private var model
    @Binding var settingsShown: Bool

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
                SettingsButton(shown: $settingsShown)
                ToolbarItem(placement: .principal) {
                    PlayerPicker()
                }
            }
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}

/// The title of the screen, which is also where another player is chosen.
struct PlayerPicker: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        Menu {
            Picker("Player", selection: $model.selectedPlayerID) {
                ForEach(model.players) { player in
                    Text(player.isThisDevice ? String(localized: "\(player.name) (this device)") : player.name)
                        .tag(Optional(player.id))
                }
            }
        } label: {
            HStack(spacing: 4) {
                Text(model.selectedPlayer?.name ?? String(localized: "Player"))
                    .font(.headline)
                Image(systemName: "chevron.down.circle.fill")
                    .symbolRenderingMode(.hierarchical)
                    .imageScale(.small)
            }
        }
        .accessibilityLabel("Player")
        .accessibilityValue(model.selectedPlayer?.name ?? "")
        .accessibilityHint("Chooses the player to control")
    }
}

private struct PlayerScreen: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    @State private var entries: [QueueEntry] = []
    @State private var clearAsked = false

    private var queueKey: String {
        guard let queue = player.queue else { return "" }
        return "\(queue.id)/\(model.queueRevisions[queue.id] ?? 0)/\(queue.count)"
    }

    var body: some View {
        List {
            Section {
                NowPlayingHeader(player: player)
                TransportControls(player: player)
                VolumeRow(player: player)
            }
            if let leader = player.leader {
                Section {
                    LabeledContent("Joined to", value: leader.name)
                    Button("Leave the Group", role: .destructive) { model.leaveGroup(player) }
                }
            }
            if let queue = player.queue {
                Section {
                    QueueModes(queue: queue)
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
                } header: {
                    Text("Queue")
                } footer: {
                    if entries.isEmpty {
                        Text("The queue is empty. Play something from the library or a search.")
                    } else {
                        Text("\(entries.count) items")
                    }
                }
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Menu("More", systemImage: "ellipsis.circle") {
                    PlayerMenuItems(player: player)
                    if let queue = player.queue, !entries.isEmpty {
                        Divider()
                        EditButton()
                        Button("Clear the Queue", systemImage: "trash", role: .destructive) { clearAsked = true }
                            .disabled(queue.count == 0)
                    }
                }
            }
        }
        .confirmationDialog("Clear the queue?", isPresented: $clearAsked, titleVisibility: .visible) {
            Button("Clear the Queue", role: .destructive) {
                guard let queue = player.queue else { return }
                let id = queue.id
                model.run("Cannot clear the queue") { try await $0.clearQueue(queueId: id) }
            }
        }
        .task(id: queueKey) { await loadQueue() }
        .refreshable { await loadQueue() }
    }

    private func loadQueue() async {
        guard let queue = player.queue, let session = model.session else {
            entries = []
            return
        }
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

private struct NowPlayingHeader: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let title = player.nowPlayingTitle {
                Text(title)
                    .font(.title2.bold())
                if let artist = player.nowPlayingArtist {
                    Text(artist).font(.title3).foregroundStyle(.secondary)
                }
                if let album = player.queue?.current?.album ?? player.album {
                    Text(album).foregroundStyle(.secondary)
                }
            } else {
                Text("Nothing is playing")
                    .font(.title2)
                    .foregroundStyle(.secondary)
            }
            if let seconds = player.seconds, seconds > 0 {
                ProgressRow(player: player, seconds: seconds)
            }
        }
        .padding(.vertical, 4)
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
            Spacer()
            Button(
                player.state == .playing ? "Pause" : "Play",
                systemImage: player.state == .playing ? "pause.circle.fill" : "play.circle.fill"
            ) { model.playPause(player) }
                .font(.system(size: 56))
            Spacer()
            Button("Next", systemImage: "forward.fill") { model.next(player) }
            Spacer()
        }
        .labelStyle(.iconOnly)
        .font(.title)
        .buttonStyle(.borderless)
        .padding(.vertical, 4)
    }
}

struct VolumeRow: View {
    @Environment(AppModel.self) private var model
    let player: PlayerInfo
    @State private var volume: Double?

    var body: some View {
        if let level = player.volume {
            HStack {
                Button(
                    player.muted ? "Unmute" : "Mute",
                    systemImage: player.muted ? "speaker.slash.fill" : "speaker.fill"
                ) { model.setMuted(player, !player.muted) }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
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
        HStack {
            VStack(alignment: .leading) {
                Text(entry.media?.title ?? entry.name)
                    .fontWeight(current ? .semibold : .regular)
                if let media = entry.media, !media.subtitle.isEmpty {
                    Text(media.subtitle).font(.subheadline).foregroundStyle(.secondary)
                }
            }
            Spacer()
            if current {
                Image(systemName: "speaker.wave.2.fill")
                    .foregroundStyle(.tint)
                    .accessibilityLabel("Now playing")
            }
        }
        .foregroundStyle(entry.available ? .primary : .secondary)
        .accessibilityElement(children: .combine)
    }
}
