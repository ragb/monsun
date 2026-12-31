// Keeps the app running in the background while this device is a player.
//
// iOS suspends an app in the background a few seconds after its audio stops. The Sendspin player
// closes its output between streams, so the app would be suspended, its connection would drop,
// and Music Assistant could no longer start music here. Like other receivers, it plays silence
// while it waits. While idle the silence mixes with other apps' audio, so it doesn't stop them;
// once music comes, the app takes the audio over like any music app.

import AVFoundation

@MainActor
final class KeepAwake {
    static let shared = KeepAwake()

    private let engine = AVAudioEngine()
    private var running = false
    private var playing = false
    private var observers: [NSObjectProtocol] = []

    private init() {
        let silence = AVAudioSourceNode(renderBlock: silentRender())
        engine.attach(silence)
        engine.connect(silence, to: engine.mainMixerNode, format: nil)
        engine.mainMixerNode.outputVolume = 0

        let center = NotificationCenter.default
        let restart: @Sendable (Notification) -> Void = { _ in
            Task { @MainActor in KeepAwake.shared.restartIfWanted() }
        }
        observers = [
            center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main, using: restart),
            center.addObserver(forName: AVAudioSession.mediaServicesWereResetNotification, object: nil, queue: .main, using: restart),
            center.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main, using: restart),
        ]
    }

    /// Starts waiting for music, in the background too.
    func start() {
        running = true
        configureSession()
        restartIfWanted()
    }

    func stop() {
        running = false
        engine.stop()
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    /// Music is playing here, or stopped: whether to take the audio over from other apps.
    func setPlaying(_ now: Bool) {
        guard now != playing else { return }
        playing = now
        if running {
            configureSession()
            restartIfWanted()
        }
    }

    private func configureSession() {
        let audio = AVAudioSession.sharedInstance()
        do {
            if playing {
                try audio.setCategory(.playback, mode: .default, policy: .longFormAudio)
            } else {
                try audio.setCategory(.playback, mode: .default, options: .mixWithOthers)
            }
            try audio.setActive(true)
        } catch {
            AppModel.shared.announce(error.message)
        }
    }

    private func restartIfWanted() {
        guard running, !engine.isRunning else { return }
        try? AVAudioSession.sharedInstance().setActive(true)
        try? engine.start()
    }
}

/// Made outside the main actor: the audio thread calls it, and a block made on the main actor
/// would stop the app for running elsewhere.
nonisolated private func silentRender() -> AVAudioSourceNodeRenderBlock {
    { silent, _, _, buffers in
        silent.pointee = true
        for buffer in UnsafeMutableAudioBufferListPointer(buffers) {
            if let data = buffer.mData { memset(data, 0, Int(buffer.mDataByteSize)) }
        }
        return noErr
    }
}
