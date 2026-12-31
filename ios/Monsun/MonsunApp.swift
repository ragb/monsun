// Monsun for iPhone and iPad: a Music Assistant remote, and a Sendspin player of its own.

import AppIntents
import SwiftUI

@main
struct MonsunApp: App {
    @State private var model = AppModel.shared
    @Environment(\.scenePhase) private var scenePhase

    init() {
        MonsunShortcuts.updateAppShortcutParameters()
        // Covers come again and again as the lists scroll.
        URLCache.shared = URLCache(memoryCapacity: 64 << 20, diskCapacity: 512 << 20)
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(model)
        }
    }
}

enum AppTab: Hashable {
    case home, library, players, search
}

struct RootView: View {
    @Environment(AppModel.self) private var model
    @State private var tab = AppTab.home
    @State private var settingsShown = false

    var body: some View {
        @Bindable var model = model
        if model.phase == .signedOut || model.phase == .expired {
            SignInView(expired: model.phase == .expired)
        } else {
            TabView(selection: $tab) {
                Tab("Home", systemImage: "house", value: AppTab.home) {
                    HomeView(settingsShown: $settingsShown)
                }
                Tab("Library", systemImage: "square.stack", value: AppTab.library) {
                    LibraryView(settingsShown: $settingsShown)
                }
                Tab("Players", systemImage: "hifispeaker.2", value: AppTab.players) {
                    PlayersView(settingsShown: $settingsShown)
                }
                Tab(value: AppTab.search, role: .search) {
                    SearchView()
                }
            }
            .tabBarMinimizeBehavior(.onScrollDown)
            .tabViewBottomAccessory {
                MiniPlayer()
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                StatusBanner()
            }
            .sheet(isPresented: $model.nowPlayingShown) {
                NowPlayingScreen()
                    .accessibilityAction(.magicTap) { playPause() }
            }
            .sheet(isPresented: $settingsShown) {
                SettingsView()
                    .accessibilityAction(.magicTap) { playPause() }
            }
            .accessibilityAction(.magicTap) { playPause() }
        }
    }

    /// VoiceOver's magic tap, anywhere in the app: plays or pauses the player being controlled.
    private func playPause() {
        if let player = model.selectedPlayer {
            model.playPause(player)
        }
    }
}

/// The connection's trouble, and the last thing that was done or went wrong.
struct StatusBanner: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let text: String? = switch model.phase {
        case .connecting: String(localized: "Connecting to Music Assistant…")
        case .lost(let reason): String(localized: "Connection lost: \(reason). Trying again…")
        default: model.message
        }
        if let text {
            Text(text)
                .font(.footnote)
                .padding(.horizontal)
                .padding(.vertical, 6)
                .frame(maxWidth: .infinity)
                .background(.thinMaterial)
                .accessibilityAddTraits(.updatesFrequently)
                .transition(.move(edge: .top).combined(with: .opacity))
        }
    }
}

/// The settings button that the main screens have.
struct SettingsButton: ToolbarContent {
    @Binding var shown: Bool

    var body: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button("Settings", systemImage: "gear") { shown = true }
        }
    }
}
